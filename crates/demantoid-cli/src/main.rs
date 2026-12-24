use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use demantoid_ast::{Diagnostic, FnBody, Item, ItemKind};
use demantoid_codegen_llvm::pipeline::{self, PgoMode, PipelineOptions};
use demantoid_codegen_llvm::{
    compile_to_native_full, resolve_rust_runtime_lib, CodegenOptions, EmitTargets, LtoMode,
    OptLevel, OptStats, TargetOs, TargetSpec,
};
use demantoid_parser::parse_str;
use demantoid_typeck::load_and_check_with_cfg;
use demantoid_verify::{audit_program, verify_program, VerifyOptions};

static CLI_TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

struct CliTempFile(PathBuf);

impl Drop for CliTempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn make_unique_temp_bin(prefix: &str) -> PathBuf {
    let seq = CLI_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let ext = if cfg!(windows) { ".exe" } else { "" };
    std::env::temp_dir().join(format!(
        "{prefix}_{}_{}_{}{ext}",
        std::process::id(),
        seq,
        ts
    ))
}

fn nonzero_exit_code(code: Option<i32>) -> ExitCode {
    let raw = code.unwrap_or(1);
    let byte = (raw & 0xFF) as u8;
    ExitCode::from(if byte == 0 { 1 } else { byte })
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_usage();
        return ExitCode::SUCCESS;
    }
    if matches!(args[0].as_str(), "-V" | "--version") {
        println!("dm {} (Demantoid compiler)", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    let std_root = find_project_subdir("std");
    let resolve_rt = || resolve_rust_runtime_lib(std_root.as_deref().and_then(|p| p.parent()));

    match args[0].as_str() {
        "parse" => cmd_parse(&args[1..]),
        "check" => cmd_check(&args[1..], std_root.as_deref()),
        "verify" => cmd_verify(&args[1..], std_root.as_deref()),
        "audit" => cmd_audit(&args[1..], std_root.as_deref()),
        "build" => {
            let rt_path = resolve_rt();
            cmd_build(&args[1..], std_root.as_deref(), rt_path.as_deref())
        }
        "run" => {
            let rt_path = resolve_rt();
            cmd_run(&args[1..], std_root.as_deref(), rt_path.as_deref())
        }
        "bench" => {
            let rt_path = resolve_rt();
            cmd_bench(&args[1..], std_root.as_deref(), rt_path.as_deref())
        }
        "fmt" => cmd_fmt(&args[1..]),
        "init" => cmd_init(&args[1..]),
        "test" => {
            let rt_path = resolve_rt();
            cmd_test(&args[1..], std_root.as_deref(), rt_path.as_deref())
        }
        "lsp" => cmd_lsp(std_root),
        other => {
            eprintln!("error: unknown subcommand `{other}`");
            print_usage();
            ExitCode::FAILURE
        }
    }
}

fn is_valid_project_subdir(name: &str, candidate: &Path) -> bool {
    if !candidate.is_dir() {
        return false;
    }
    if name == "std" {
        candidate.join("prelude.dm").is_file()
    } else {
        true
    }
}

fn find_project_subdir(name: &str) -> Option<PathBuf> {
    if name == "std" {
        if let Ok(env_root) = env::var("DM_STD_ROOT") {
            let p = PathBuf::from(env_root);
            if is_valid_project_subdir(name, &p) {
                return Some(p);
            }
        }
    }
    if let Ok(cwd) = env::current_dir() {
        let mut cur = cwd.as_path();
        loop {
            let candidate = cur.join(name);
            if is_valid_project_subdir(name, &candidate) {
                return Some(candidate);
            }
            match cur.parent() {
                Some(p) => cur = p,
                None => break,
            }
        }
    }
    if let Ok(exe) = env::current_exe() {
        let mut cur = exe.parent();
        while let Some(dir) = cur {
            let candidate = dir.join(name);
            if is_valid_project_subdir(name, &candidate) {
                return Some(candidate);
            }
            cur = dir.parent();
        }
    }
    None
}

fn render_errors(path: &str, diags: &[Diagnostic]) {
    let default_src = fs::read_to_string(path).unwrap_or_default();
    for d in diags {
        let (eff_path_owned, eff_src_owned);
        let (eff_path, eff_src): (&str, &str) = if let Some(ref f) = d.file {
            eff_path_owned = f.to_string_lossy().into_owned();
            eff_src_owned = fs::read_to_string(f).unwrap_or_default();
            (&eff_path_owned, &eff_src_owned)
        } else {
            (path, &default_src)
        };
        if eff_src.is_empty() || (d.span.start == 0 && d.span.end == 0) {
            if let Some(ref f) = d.file {
                eprintln!("error in {}: {}", f.display(), d.message);
            } else {
                eprintln!("error: {}", d.message);
            }
        } else {
            eprintln!("{}", d.render(eff_path, eff_src));
        }
    }
}

fn cmd_parse(args: &[String]) -> ExitCode {
    if args.is_empty() {
        eprintln!("error: `dm parse` requires at least one `.dm` file");
        return ExitCode::FAILURE;
    }
    let mut failed = false;
    for path in args {
        match fs::read_to_string(path) {
            Ok(src) => match parse_str(&src) {
                Ok(program) => {
                    let s = program.summarize();
                    let mod_name = s.module.as_deref().unwrap_or("<anonymous>");
                    let no_alloc = if s.no_alloc { " [no_alloc]" } else { "" };
                    println!(
                        "OK  {path}\n    module={mod_name}{no_alloc} | structs={} view_structs={} enums={} traits={} impls={} | fns={} (verified={} total={} trusted={}) contracts={}",
                        s.structs, s.view_structs, s.enums, s.traits, s.impls,
                        s.fns, s.verified_fns, s.total_fns, s.trusted_fns, s.contracts
                    );
                }
                Err(diags) => {
                    failed = true;
                    render_errors(path, &diags);
                }
            },
            Err(err) => {
                failed = true;
                eprintln!("error: cannot read `{path}`: {err}");
            }
        }
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

fn cmd_check(args: &[String], std_root: Option<&Path>) -> ExitCode {
    let mut files: Vec<String> = Vec::new();
    let mut target_spec = TargetSpec::host();
    let mut os_override: Option<TargetOs> = None;
    let mut cfg_test = false;

    let mut i = 0;
    while i < args.len() {
        match try_parse_target_arg(args, &mut i, &mut target_spec, &mut os_override) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        let cur = args[i].as_str();
        if cur == "--test" {
            cfg_test = true;
            i += 1;
            continue;
        }
        if cur.starts_with('-') {
            eprintln!("error: unknown option `{cur}`");
            return ExitCode::FAILURE;
        }
        files.push(cur.to_string());
        i += 1;
    }

    if files.is_empty() {
        eprintln!("error: `dm check` requires at least one `.dm` file");
        return ExitCode::FAILURE;
    }

    let resolved_target = resolve_target_spec(target_spec, os_override);
    let cfg = resolved_target.cfg_context(false).with_test(cfg_test);

    let mut failed = false;
    for path in &files {
        match load_and_check_with_cfg(Path::new(path), std_root, &cfg) {
            Ok(checked) => {
                let mod_name = checked.program.module.as_deref().unwrap_or("<anonymous>");
                let na = if checked.no_alloc { " [no_alloc]" } else { "" };
                println!(
                    "OK  {path} (module={mod_name}{na}, imports={}, structs={}, traits={}, fns={})",
                    checked.imported_programs.len(),
                    checked.structs.len(),
                    checked.traits.len(),
                    checked.functions.len()
                );
            }
            Err(diags) => {
                failed = true;
                render_errors(path, &diags);
            }
        }
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

fn cmd_verify(args: &[String], std_root: Option<&Path>) -> ExitCode {
    let mut file: Option<String> = None;
    let mut emit_cert_dir: Option<PathBuf> = None;
    let mut lock_specs: Option<PathBuf> = None;
    let mut check_lock: Option<PathBuf> = None;
    let mut target_spec = TargetSpec::host();
    let mut os_override: Option<TargetOs> = None;
    let mut cfg_test = false;

    let mut i = 0;
    while i < args.len() {
        match try_parse_target_arg(args, &mut i, &mut target_spec, &mut os_override) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        if args[i] == "--test" {
            cfg_test = true;
            i += 1;
            continue;
        }
        match parse_flag_value(args, &mut i, "--emit-cert") {
            Ok(Some(val)) => {
                emit_cert_dir = Some(PathBuf::from(val));
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        match parse_flag_value(args, &mut i, "--lock-specs") {
            Ok(Some(val)) => {
                lock_specs = Some(PathBuf::from(val));
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        match parse_flag_value(args, &mut i, "--check-lock") {
            Ok(Some(val)) => {
                check_lock = Some(PathBuf::from(val));
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        match args[i].as_str() {
            other if !other.starts_with('-') => {
                if file.is_some() {
                    eprintln!("error: `dm verify` accepts only one `.dm` file (unexpected `{other}`)");
                    return ExitCode::FAILURE;
                }
                file = Some(other.to_string());
                i += 1;
            }
            other => {
                eprintln!("error: unknown option `{other}`");
                return ExitCode::FAILURE;
            }
        }
    }

    let Some(path) = file else {
        eprintln!("error: `dm verify` requires a `.dm` file");
        return ExitCode::FAILURE;
    };

    let resolved_target = resolve_target_spec(target_spec, os_override);
    let cfg = resolved_target.cfg_context(false).with_test(cfg_test);

    let checked = match load_and_check_with_cfg(Path::new(&path), std_root, &cfg) {
        Ok(c) => c,
        Err(diags) => {
            render_errors(&path, &diags);
            return ExitCode::FAILURE;
        }
    };

    // Check specs.lock upfront before running the native verifier so tampering is caught immediately!
    if let Some(ref lock_path) = check_lock {
        let actual_hash = audit_program(&checked).specs_hash;
        let expected = match fs::read_to_string(lock_path) {
            Ok(s) => s.trim().to_string(),
            Err(e) => {
                eprintln!("error: cannot read lock file `{}`: {e}", lock_path.display());
                return ExitCode::FAILURE;
            }
        };
        if expected != actual_hash {
            eprintln!(
                "error: specs.lock mismatch! Contracts or trusted boundaries changed.\n  expected: {expected}\n  actual:   {actual_hash}"
            );
            return ExitCode::FAILURE;
        }
        println!("LOCK OK ({actual_hash})");
    }

    let opts = VerifyOptions {
        emit_cert_dir,
        run_verifier: true,
    };

    match verify_program(&checked, &opts) {
        Ok(outcome) => {
            if let Some(lock_path) = lock_specs {
                if let Err(e) = fs::write(&lock_path, format!("{}\n", outcome.audit.specs_hash)) {
                    eprintln!("error: failed to write `{}`: {e}", lock_path.display());
                    return ExitCode::FAILURE;
                }
                println!("LOCKED specs.lock -> {} ({})", lock_path.display(), outcome.audit.specs_hash);
            }
            println!(
                "VERIFIED {} (module={}, theorems={}/{}, verifier={}, tcb_entries={})",
                path,
                outcome.module,
                outcome.theorems_proved,
                outcome.theorems_generated,
                if outcome.verified { "PASS" } else { "NONE" },
                outcome.audit.entries.len()
            );
            ExitCode::SUCCESS
        }
        Err(diags) => {
            render_errors(&path, &diags);
            ExitCode::FAILURE
        }
    }
}

fn cmd_audit(args: &[String], std_root: Option<&Path>) -> ExitCode {
    let mut file: Option<String> = None;
    let mut json = false;
    let mut target_spec = TargetSpec::host();
    let mut os_override: Option<TargetOs> = None;
    let mut cfg_test = false;

    let mut i = 0;
    while i < args.len() {
        match try_parse_target_arg(args, &mut i, &mut target_spec, &mut os_override) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        let a = args[i].as_str();
        if a == "--json" {
            json = true;
            i += 1;
        } else if a == "--test" {
            cfg_test = true;
            i += 1;
        } else if a.starts_with('-') {
            eprintln!("error: unknown option `{a}`");
            return ExitCode::FAILURE;
        } else {
            if file.is_some() {
                eprintln!("error: `dm audit` accepts only one `.dm` file (unexpected `{a}`)");
                return ExitCode::FAILURE;
            }
            file = Some(a.to_string());
            i += 1;
        }
    }
    let Some(path) = file else {
        eprintln!("error: `dm audit` requires a `.dm` file");
        return ExitCode::FAILURE;
    };
    let resolved_target = resolve_target_spec(target_spec, os_override);
    let cfg = resolved_target.cfg_context(false).with_test(cfg_test);
    let checked = match load_and_check_with_cfg(Path::new(&path), std_root, &cfg) {
        Ok(c) => c,
        Err(diags) => {
            render_errors(&path, &diags);
            return ExitCode::FAILURE;
        }
    };
    let report = audit_program(&checked);
    if json {
        print!("{}", report.to_json());
    } else {
        println!("TCB Audit Report for {} (module={})", path, report.module);
        println!("  verified functions: {}", report.verified_fns);
        println!("  total functions:    {}", report.total_fns);
        println!("  specs.lock hash:    {}", report.specs_hash);
        println!("  trusted/extern TCB: {} entries", report.entries.len());
        for e in &report.entries {
            println!("    - [{}] {}: {}", e.kind, e.name, e.reason);
        }
    }
    ExitCode::SUCCESS
}

fn try_parse_target_arg(
    args: &[String],
    i: &mut usize,
    target_spec: &mut TargetSpec,
    os_override: &mut Option<TargetOs>,
) -> Result<bool, String> {
    if let Some(val) = parse_flag_value(args, i, "--target")? {
        let Some(spec) = TargetSpec::parse(val) else {
            return Err(format!(
                "unsupported target `{val}` (examples: x86_64, arm64, riscv64, wasm32, linux, macos, windows, wasm32-wasi, x86_64-pc-windows-gnu, aarch64-apple-darwin)"
            ));
        };
        *target_spec = spec;
        return Ok(true);
    }
    if let Some(val) = parse_flag_value(args, i, "--os")? {
        let Some(os) = TargetOs::from_str(val) else {
            return Err(format!(
                "unsupported target OS `{val}` (use linux, macos, windows, freebsd, wasi)"
            ));
        };
        *os_override = Some(os);
        return Ok(true);
    }
    Ok(false)
}

fn resolve_target_spec(spec: TargetSpec, os_override: Option<TargetOs>) -> TargetSpec {
    match os_override {
        Some(os) => spec.with_os(os),
        None => spec,
    }
}

fn parse_flag_value<'a>(
    args: &'a [String],
    i: &mut usize,
    flag: &str,
) -> Result<Option<&'a str>, String> {
    let cur = args[*i].as_str();
    if cur == flag {
        if *i + 1 >= args.len() {
            return Err(format!("option `{flag}` requires a value"));
        }
        let val = args[*i + 1].as_str();
        *i += 2;
        return Ok(Some(val));
    }
    if let Some(rest) = cur.strip_prefix(flag).and_then(|s| s.strip_prefix('=')) {
        *i += 1;
        return Ok(Some(rest));
    }
    Ok(None)
}

#[derive(Debug, Default)]
struct OptOverrides {
    opt_level: Option<OptLevel>,
    cpu: Option<String>,
    features: Vec<String>,
    lto: Option<LtoMode>,
    fast_math: Option<bool>,
    auto_parallel: Option<bool>,
    parallel_threshold: Option<i64>,
    runtime_contracts: Option<bool>,
    emit_opt_report: bool,
    emit_llvm: Option<PathBuf>,
    emit_llvm_unopt: Option<PathBuf>,
    emit_bc: Option<PathBuf>,
    emit_asm: Option<PathBuf>,
    pgo_gen: bool,
    pgo_use: Option<PathBuf>,
    emit_relocs: bool,
    rt_lto: bool,
}

impl OptOverrides {
    fn try_parse_arg(
        &mut self,
        args: &[String],
        i: &mut usize,
        allow_emit_paths: bool,
    ) -> Result<bool, String> {
        let cur = args[*i].as_str();
        match cur {
            "-O0" | "-O1" | "-O2" | "-O3" | "-Os" | "-Oz" | "-Ofast" => {
                self.opt_level = OptLevel::from_str(cur);
                *i += 1;
                return Ok(true);
            }
            "--fast-math" => {
                self.fast_math = Some(true);
                *i += 1;
                return Ok(true);
            }
            "--auto-parallel" => {
                self.auto_parallel = Some(true);
                *i += 1;
                return Ok(true);
            }
            "--no-auto-parallel" => {
                self.auto_parallel = Some(false);
                *i += 1;
                return Ok(true);
            }
            "--runtime-contracts" => {
                self.runtime_contracts = Some(true);
                *i += 1;
                return Ok(true);
            }
            "--no-runtime-contracts" => {
                self.runtime_contracts = Some(false);
                *i += 1;
                return Ok(true);
            }
            "--opt-report" => {
                self.emit_opt_report = true;
                *i += 1;
                return Ok(true);
            }
            "--pgo-gen" => {
                if self.pgo_use.is_some() {
                    return Err("cannot combine `--pgo-gen` and `--pgo-use`".to_string());
                }
                self.pgo_gen = true;
                *i += 1;
                return Ok(true);
            }
            "--emit-relocs" => {
                self.emit_relocs = true;
                *i += 1;
                return Ok(true);
            }
            "--rt-lto" => {
                self.rt_lto = true;
                *i += 1;
                return Ok(true);
            }
            _ => {}
        }

        if cur.starts_with("-O") && cur.len() > 2 {
            return Err(format!(
                "unsupported optimization level `{cur}` (use -O0, -O1, -O2, -O3, -Os, -Oz, -Ofast)"
            ));
        }

        if let Some(val) = parse_flag_value(args, i, "--opt-level")? {
            let Some(lvl) = OptLevel::from_str(val) else {
                return Err(format!(
                    "unsupported optimization level `{val}` (use O0, O1, O2, O3, Os, Oz, Ofast)"
                ));
            };
            self.opt_level = Some(lvl);
            return Ok(true);
        }

        if let Some(val) = parse_flag_value(args, i, "--cpu")? {
            self.cpu = Some(val.to_string());
            return Ok(true);
        }

        if let Some(val) = parse_flag_value(args, i, "--features")? {
            for feat in val.split(',') {
                let trimmed = feat.trim();
                if !trimmed.is_empty() {
                    self.features.push(trimmed.to_string());
                }
            }
            return Ok(true);
        }

        if let Some(val) = parse_flag_value(args, i, "--lto")? {
            let Some(mode) = LtoMode::from_str(val) else {
                return Err(format!(
                    "unsupported LTO mode `{val}` (use none, thin, full)"
                ));
            };
            self.lto = Some(mode);
            return Ok(true);
        }

        if let Some(val) = parse_flag_value(args, i, "--par-threshold")? {
            let parsed = val.parse::<i64>().map_err(|_| {
                format!("invalid `--par-threshold` value `{val}` (expected non-negative integer)")
            })?;
            if parsed < 0 {
                return Err(format!(
                    "invalid `--par-threshold` value `{val}` (expected non-negative integer)"
                ));
            }
            self.parallel_threshold = Some(parsed);
            return Ok(true);
        }

        if let Some(val) = parse_flag_value(args, i, "--pgo-use")? {
            if self.pgo_gen {
                return Err("cannot combine `--pgo-gen` and `--pgo-use`".to_string());
            }
            if val.trim().is_empty() {
                return Err("option `--pgo-use` requires a profile path".to_string());
            }
            self.pgo_use = Some(PathBuf::from(val));
            return Ok(true);
        }

        if allow_emit_paths {
            if let Some(val) = parse_flag_value(args, i, "--emit-llvm")? {
                self.emit_llvm = Some(PathBuf::from(val));
                return Ok(true);
            }
            if let Some(val) = parse_flag_value(args, i, "--emit-llvm-unopt")? {
                self.emit_llvm_unopt = Some(PathBuf::from(val));
                return Ok(true);
            }
            if let Some(val) = parse_flag_value(args, i, "--emit-bc")? {
                self.emit_bc = Some(PathBuf::from(val));
                return Ok(true);
            }
            if let Some(val) = parse_flag_value(args, i, "--emit-asm")? {
                self.emit_asm = Some(PathBuf::from(val));
                return Ok(true);
            }
        }

        Ok(false)
    }

    fn to_codegen_options(
        &self,
        default_level: OptLevel,
        target: TargetSpec,
        verified_gate: bool,
        link_libs: Vec<String>,
        link_dirs: Vec<String>,
        c_sources: Vec<PathBuf>,
    ) -> CodegenOptions {
        let level = self.opt_level.unwrap_or(default_level);
        let mut opts = CodegenOptions::for_target(level, target);
        // When `--verified` proved the module and opt level is -O2/-O3/-Ofast/-Os/-Oz,
        // automatically elide redundant runtime contract checks & unlock full `@llvm.assume` /
        // `range` / `willreturn` / `nofree` / `nsw`/`nuw` optimizations unless `--runtime-contracts`
        // was explicitly requested.
        opts.runtime_contracts = self
            .runtime_contracts
            .unwrap_or(!(verified_gate && level.llvm_numeric() >= 2));
        if let Some(ref cpu) = self.cpu {
            opts.cpu = Some(cpu.clone());
        }
        if !self.features.is_empty() {
            opts.features.extend(self.features.iter().cloned());
        }
        if let Some(lto) = self.lto {
            opts.lto = lto;
        }
        if let Some(fm) = self.fast_math {
            opts.fast_math = fm;
        }
        if let Some(ap) = self.auto_parallel {
            opts.auto_parallel = ap;
        }
        if let Some(th) = self.parallel_threshold {
            opts.parallel_threshold = th;
        }
        opts.emit_opt_report = self.emit_opt_report;
        opts.link_libs = link_libs;
        opts.link_dirs = link_dirs;
        opts.c_sources = c_sources;
        opts
    }

    fn emit_targets<'a>(&'a self, output_path: &'a Path) -> EmitTargets<'a> {
        EmitTargets {
            output_path,
            emit_llvm: self.emit_llvm.as_deref(),
            emit_llvm_unopt: self.emit_llvm_unopt.as_deref(),
            emit_bc: self.emit_bc.as_deref(),
            emit_asm: self.emit_asm.as_deref(),
        }
    }

    fn to_pipeline_options(&self) -> PipelineOptions {
        let env_opts = PipelineOptions::from_env();
        let pgo_mode = if self.pgo_gen {
            PgoMode::Generate
        } else if let Some(ref path) = self.pgo_use {
            PgoMode::Use(path.clone())
        } else {
            PgoMode::None
        };
        PipelineOptions {
            pgo_mode,
            emit_relocs: self.emit_relocs,
            rt_bitcode_lto: self.rt_lto || env_opts.rt_bitcode_lto,
        }
    }
}

fn cmd_build(args: &[String], std_root: Option<&Path>, rt_path: Option<&Path>) -> ExitCode {
    let mut file: Option<String> = None;
    let mut output: Option<PathBuf> = None;
    let mut target_spec = TargetSpec::host();
    let mut os_override: Option<TargetOs> = None;
    let mut cfg_test = false;
    let mut verified_gate = false;
    let mut opt_overrides = OptOverrides::default();
    let mut link_libs: Vec<String> = Vec::new();
    let mut link_dirs: Vec<String> = Vec::new();
    let mut c_sources: Vec<PathBuf> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match opt_overrides.try_parse_arg(args, &mut i, true) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }

        match try_parse_target_arg(args, &mut i, &mut target_spec, &mut os_override) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }

        match args[i].as_str() {
            "-o" if i + 1 < args.len() => {
                output = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "-o" => {
                eprintln!("error: option `-o` requires a value");
                return ExitCode::FAILURE;
            }
            "-l" if i + 1 < args.len() => {
                link_libs.push(args[i + 1].clone());
                i += 2;
            }
            "-l" => {
                eprintln!("error: option `-l` requires a value");
                return ExitCode::FAILURE;
            }
            "-L" if i + 1 < args.len() => {
                link_dirs.push(args[i + 1].clone());
                i += 2;
            }
            "-L" => {
                eprintln!("error: option `-L` requires a value");
                return ExitCode::FAILURE;
            }
            "--c-src" if i + 1 < args.len() => {
                c_sources.push(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--c-src" => {
                eprintln!("error: option `--c-src` requires a value");
                return ExitCode::FAILURE;
            }
            "--verified" => {
                verified_gate = true;
                i += 1;
            }
            "--test" => {
                cfg_test = true;
                i += 1;
            }
            other if other.starts_with("-l") && other.len() > 2 => {
                link_libs.push(other[2..].to_string());
                i += 1;
            }
            other if other.starts_with("-L") && other.len() > 2 => {
                link_dirs.push(other[2..].to_string());
                i += 1;
            }
            other if !other.starts_with('-') => {
                if file.is_some() {
                    eprintln!("error: `dm build` accepts only one `.dm` file (unexpected `{other}`)");
                    return ExitCode::FAILURE;
                }
                file = Some(other.to_string());
                i += 1;
            }
            other => {
                eprintln!("error: unknown option `{other}`");
                return ExitCode::FAILURE;
            }
        }
    }

    let Some(path) = file else {
        eprintln!("error: `dm build` requires a `.dm` file");
        return ExitCode::FAILURE;
    };
    let Some(rt) = rt_path else {
        eprintln!("error: cannot locate or build Rust runtime `libdemantoid_rt.a`");
        return ExitCode::FAILURE;
    };

    let target = resolve_target_spec(target_spec, os_override);
    let cfg = target.cfg_context(false).with_test(cfg_test);

    let checked = match load_and_check_with_cfg(Path::new(&path), std_root, &cfg) {
        Ok(c) => c,
        Err(diags) => {
            render_errors(&path, &diags);
            return ExitCode::FAILURE;
        }
    };

    // Iron Rule: if `--verified`, the native verifier MUST prove all obligations before emitting a binary!
    if verified_gate {
        match verify_program(&checked, &VerifyOptions::default()) {
            Ok(outcome) => {
                println!(
                    "VERIFIED {path} ({}/{} theorems proved by native Demantoid verifier)",
                    outcome.theorems_proved, outcome.theorems_generated
                );
            }
            Err(diags) => {
                render_errors(&path, &diags);
                eprintln!("BUILD ABORTED (--verified gate rejected unproved obligations)");
                return ExitCode::FAILURE;
            }
        }
    }

    let out_path = output.unwrap_or_else(|| {
        if let Some(ref asm) = opt_overrides.emit_asm {
            return asm.clone();
        }
        let stem = Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("a.out");
        if target.supports_native_host_link() {
            if target.os == TargetOs::Windows {
                PathBuf::from(format!("{stem}.exe"))
            } else {
                PathBuf::from(stem)
            }
        } else {
            PathBuf::from(format!("{stem}.o"))
        }
    });

    let opts = opt_overrides.to_codegen_options(
        OptLevel::O2,
        target,
        verified_gate,
        link_libs,
        link_dirs,
        c_sources,
    );
    let emit = opt_overrides.emit_targets(&out_path);
    let pipeline_opts = opt_overrides.to_pipeline_options();

    match pipeline::with_pipeline_options(pipeline_opts, || {
        compile_to_native_full(&checked, &opts, rt, &emit)
    }) {
        Ok(stats) => {
            println!(
                "BUILT {} -> {} (target={}, opt={}, lto={})",
                path,
                out_path.display(),
                target.triple(),
                opts.opt_level.as_flag(),
                opts.lto.as_str(),
            );
            if opts.emit_opt_report {
                print!("{}", stats.format_report(&opts.to_opt_config()));
            }
            ExitCode::SUCCESS
        }
        Err(diags) => {
            render_errors(&path, &diags);
            ExitCode::FAILURE
        }
    }
}

fn cmd_run(args: &[String], std_root: Option<&Path>, rt_path: Option<&Path>) -> ExitCode {
    let mut file: Option<String> = None;
    let mut verified_gate = false;
    let mut cfg_test = false;
    let mut opt_overrides = OptOverrides::default();
    let mut link_libs: Vec<String> = Vec::new();
    let mut link_dirs: Vec<String> = Vec::new();
    let mut c_sources: Vec<PathBuf> = Vec::new();
    let mut pass_args: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        if args[i] == "--" {
            pass_args.extend(args[i + 1..].iter().cloned());
            break;
        }

        match opt_overrides.try_parse_arg(args, &mut i, true) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }

        match args[i].as_str() {
            "--verified" => {
                verified_gate = true;
                i += 1;
            }
            "--test" => {
                cfg_test = true;
                i += 1;
            }
            "-l" if i + 1 < args.len() => {
                link_libs.push(args[i + 1].clone());
                i += 2;
            }
            "-l" => {
                eprintln!("error: option `-l` requires a value");
                return ExitCode::FAILURE;
            }
            "-L" if i + 1 < args.len() => {
                link_dirs.push(args[i + 1].clone());
                i += 2;
            }
            "-L" => {
                eprintln!("error: option `-L` requires a value");
                return ExitCode::FAILURE;
            }
            "--c-src" if i + 1 < args.len() => {
                c_sources.push(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--c-src" => {
                eprintln!("error: option `--c-src` requires a value");
                return ExitCode::FAILURE;
            }
            other if other.starts_with("-l") && other.len() > 2 => {
                link_libs.push(other[2..].to_string());
                i += 1;
            }
            other if other.starts_with("-L") && other.len() > 2 => {
                link_dirs.push(other[2..].to_string());
                i += 1;
            }
            other if !other.starts_with('-') => {
                if file.is_some() {
                    eprintln!("error: `dm run` accepts only one `.dm` file (unexpected `{other}`; pass program arguments after `--`)");
                    return ExitCode::FAILURE;
                }
                file = Some(other.to_string());
                i += 1;
            }
            other => {
                eprintln!("error: unknown option `{other}`");
                return ExitCode::FAILURE;
            }
        }
    }
    let Some(path) = file else {
        eprintln!("error: `dm run` requires a `.dm` file");
        return ExitCode::FAILURE;
    };
    let Some(rt) = rt_path else {
        eprintln!("error: cannot locate or build Rust runtime `libdemantoid_rt.a`");
        return ExitCode::FAILURE;
    };

    let host_target = TargetSpec::host();
    let checked = match load_and_check_with_cfg(
        Path::new(&path),
        std_root,
        &host_target.cfg_context(false).with_test(cfg_test),
    ) {
        Ok(c) => c,
        Err(diags) => {
            render_errors(&path, &diags);
            return ExitCode::FAILURE;
        }
    };

    if verified_gate {
        if let Err(diags) = verify_program(&checked, &VerifyOptions::default()) {
            render_errors(&path, &diags);
            return ExitCode::FAILURE;
        }
    }

    let tmp_guard = CliTempFile(make_unique_temp_bin("dm_run"));
    let tmp_bin = tmp_guard.0.clone();
    let opts = opt_overrides.to_codegen_options(
        OptLevel::O1,
        host_target,
        verified_gate,
        link_libs,
        link_dirs,
        c_sources,
    );
    let emit = opt_overrides.emit_targets(&tmp_bin);
    let pipeline_opts = opt_overrides.to_pipeline_options();

    let stats = match pipeline::with_pipeline_options(pipeline_opts, || {
        compile_to_native_full(&checked, &opts, rt, &emit)
    }) {
        Ok(s) => s,
        Err(diags) => {
            render_errors(&path, &diags);
            return ExitCode::FAILURE;
        }
    };
    if opts.emit_opt_report {
        print!("{}", stats.format_report(&opts.to_opt_config()));
    }

    let status = Command::new(&tmp_bin).args(&pass_args).status();
    drop(tmp_guard);
    match status {
        Ok(st) if st.success() => ExitCode::SUCCESS,
        Ok(st) => nonzero_exit_code(st.code()),
        Err(e) => {
            eprintln!("error: failed to run compiled binary: {e}");
            ExitCode::FAILURE
        }
    }
}

// ============================================================================
// `dm bench <file.dm>` — Multi-Tier Parallel Compiler & Runtime Benchmark
// ============================================================================

struct BenchCompiled {
    level: OptLevel,
    lto: LtoMode,
    cpu: String,
    bin_path: PathBuf,
    compile_ms: f64,
    binary_bytes: u64,
    stats: OptStats,
}

struct BenchRow {
    level: OptLevel,
    lto: LtoMode,
    cpu: String,
    compile_ms: f64,
    run_ms: f64,
    binary_bytes: u64,
    stats: OptStats,
}

fn cmd_bench(args: &[String], std_root: Option<&Path>, rt_path: Option<&Path>) -> ExitCode {
    let mut file: Option<String> = None;
    let mut verified_gate = false;
    let mut runtime_contracts_override: Option<bool> = None;
    let mut emit_opt_report = false;
    let mut cpu_override: Option<String> = None;
    let mut features: Vec<String> = Vec::new();
    let mut runs: usize = 1;
    let mut levels: Vec<OptLevel> = vec![
        OptLevel::O0,
        OptLevel::O1,
        OptLevel::O2,
        OptLevel::O3,
        OptLevel::Ofast,
    ];
    let mut link_libs: Vec<String> = Vec::new();
    let mut link_dirs: Vec<String> = Vec::new();
    let mut c_sources: Vec<PathBuf> = Vec::new();
    let mut pass_args: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        if args[i] == "--" {
            pass_args.extend(args[i + 1..].iter().cloned());
            break;
        }

        match parse_flag_value(args, &mut i, "--cpu") {
            Ok(Some(val)) => {
                cpu_override = Some(val.to_string());
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }

        match parse_flag_value(args, &mut i, "--features") {
            Ok(Some(val)) => {
                for feat in val.split(',') {
                    let trimmed = feat.trim();
                    if !trimmed.is_empty() {
                        features.push(trimmed.to_string());
                    }
                }
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }

        match parse_flag_value(args, &mut i, "--runs") {
            Ok(Some(val)) => {
                let Ok(k) = val.parse::<usize>() else {
                    eprintln!("error: invalid `--runs` value `{val}` (expected positive integer)");
                    return ExitCode::FAILURE;
                };
                if k == 0 {
                    eprintln!("error: `--runs` must be at least 1");
                    return ExitCode::FAILURE;
                }
                runs = k;
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }

        match parse_flag_value(args, &mut i, "--levels") {
            Ok(Some(val)) => {
                let mut parsed_levels = Vec::new();
                for item in val.split(',') {
                    let trimmed = item.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let Some(lvl) = OptLevel::from_str(trimmed) else {
                        eprintln!(
                            "error: unsupported optimization level `{trimmed}` in `--levels` (use O0, O1, O2, O3, Os, Oz, Ofast)"
                        );
                        return ExitCode::FAILURE;
                    };
                    parsed_levels.push(lvl);
                }
                if parsed_levels.is_empty() {
                    eprintln!("error: `--levels` must specify at least one optimization level");
                    return ExitCode::FAILURE;
                }
                levels = parsed_levels;
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }

        match args[i].as_str() {
            "--verified" => {
                verified_gate = true;
                i += 1;
            }
            "--runtime-contracts" => {
                runtime_contracts_override = Some(true);
                i += 1;
            }
            "--no-runtime-contracts" => {
                runtime_contracts_override = Some(false);
                i += 1;
            }
            "--opt-report" => {
                emit_opt_report = true;
                i += 1;
            }
            "-l" if i + 1 < args.len() => {
                link_libs.push(args[i + 1].clone());
                i += 2;
            }
            "-l" => {
                eprintln!("error: option `-l` requires a value");
                return ExitCode::FAILURE;
            }
            "-L" if i + 1 < args.len() => {
                link_dirs.push(args[i + 1].clone());
                i += 2;
            }
            "-L" => {
                eprintln!("error: option `-L` requires a value");
                return ExitCode::FAILURE;
            }
            "--c-src" if i + 1 < args.len() => {
                c_sources.push(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--c-src" => {
                eprintln!("error: option `--c-src` requires a value");
                return ExitCode::FAILURE;
            }
            other if other.starts_with("-l") && other.len() > 2 => {
                link_libs.push(other[2..].to_string());
                i += 1;
            }
            other if other.starts_with("-L") && other.len() > 2 => {
                link_dirs.push(other[2..].to_string());
                i += 1;
            }
            other if !other.starts_with('-') => {
                if file.is_some() {
                    eprintln!("error: `dm bench` accepts only one `.dm` file (unexpected `{other}`)");
                    return ExitCode::FAILURE;
                }
                file = Some(other.to_string());
                i += 1;
            }
            other => {
                eprintln!("error: unknown option `{other}`");
                return ExitCode::FAILURE;
            }
        }
    }

    let Some(path) = file else {
        eprintln!("error: `dm bench` requires a `.dm` file");
        return ExitCode::FAILURE;
    };
    let Some(rt) = rt_path else {
        eprintln!("error: cannot locate or build Rust runtime `libdemantoid_rt.a`");
        return ExitCode::FAILURE;
    };

    let target = TargetSpec::host();
    let checked = match load_and_check_with_cfg(
        Path::new(&path),
        std_root,
        &target.cfg_context(false),
    ) {
        Ok(c) => c,
        Err(diags) => {
            render_errors(&path, &diags);
            return ExitCode::FAILURE;
        }
    };

    if verified_gate {
        match verify_program(&checked, &VerifyOptions::default()) {
            Ok(outcome) => {
                println!(
                    "VERIFIED {path} ({}/{} theorems proved by native Demantoid verifier)",
                    outcome.theorems_proved, outcome.theorems_generated
                );
            }
            Err(diags) => {
                render_errors(&path, &diags);
                eprintln!("BENCH ABORTED (--verified gate rejected unproved obligations)");
                return ExitCode::FAILURE;
            }
        }
    }

    // Compile all requested optimization levels in parallel using std::thread::scope.
    type BenchCompileResult = Result<BenchCompiled, (OptLevel, PathBuf, Vec<Diagnostic>)>;
    let compile_results: Vec<BenchCompileResult> =
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(levels.len());
            for (idx, &level) in levels.iter().enumerate() {
                let checked_ref = &checked;
                let cpu_ref = cpu_override.as_deref();
                let features_ref = &features;
                let libs_ref = &link_libs;
                let dirs_ref = &link_dirs;
                let csrc_ref = &c_sources;

                handles.push(scope.spawn(move || {
                    let bin_path = make_unique_temp_bin(&format!("dm_bench_{idx}"));
                    let mut opts = CodegenOptions::for_target(level, target);
                    opts.runtime_contracts = runtime_contracts_override
                        .unwrap_or(!(verified_gate && level.llvm_numeric() >= 2));
                    opts.emit_opt_report = true;
                    if let Some(cpu) = cpu_ref {
                        opts.cpu = Some(cpu.to_string());
                    }
                    if !features_ref.is_empty() {
                        opts.features.extend(features_ref.iter().cloned());
                    }
                    opts.link_libs = libs_ref.clone();
                    opts.link_dirs = dirs_ref.clone();
                    opts.c_sources = csrc_ref.clone();

                    let resolved_cpu = target.arch.resolved_cpu(opts.cpu.as_deref(), level);
                    let lto = opts.lto;
                    let emit = EmitTargets {
                        output_path: &bin_path,
                        emit_llvm: None,
                        emit_llvm_unopt: None,
                        emit_bc: None,
                        emit_asm: None,
                    };

                    let t0 = Instant::now();
                    match compile_to_native_full(checked_ref, &opts, rt, &emit) {
                        Ok(stats) => {
                            let compile_ms = t0.elapsed().as_secs_f64() * 1000.0;
                            let binary_bytes =
                                fs::metadata(&bin_path).map(|m| m.len()).unwrap_or(0);
                            Ok(BenchCompiled {
                                level,
                                lto,
                                cpu: resolved_cpu,
                                bin_path,
                                compile_ms,
                                binary_bytes,
                                stats,
                            })
                        }
                        Err(diags) => Err((level, bin_path, diags)),
                    }
                }));
            }

            handles
                .into_iter()
                .map(|h| h.join().expect("benchmark compiler thread panicked"))
                .collect()
        });

    let mut compiled: Vec<BenchCompiled> = Vec::with_capacity(compile_results.len());
    let mut build_failed = false;
    for res in compile_results {
        match res {
            Ok(item) => compiled.push(item),
            Err((level, bin_path, diags)) => {
                let _ = fs::remove_file(&bin_path);
                eprintln!("error: compilation failed at {}", level.as_flag());
                render_errors(&path, &diags);
                build_failed = true;
            }
        }
    }
    if build_failed {
        for item in &compiled {
            let _ = fs::remove_file(&item.bin_path);
        }
        return ExitCode::FAILURE;
    }

    // Execute each compiled binary sequentially for accurate wall-clock measurements.
    let mut rows: Vec<BenchRow> = Vec::with_capacity(compiled.len());
    let mut run_failed = false;
    for item in &compiled {
        let mut total_run_ms = 0.0f64;
        for run_idx in 0..runs {
            let r0 = Instant::now();
            match Command::new(&item.bin_path).args(&pass_args).output() {
                Ok(out) if out.status.success() => {
                    total_run_ms += r0.elapsed().as_secs_f64() * 1000.0;
                }
                Ok(out) => {
                    eprintln!(
                        "error: benchmark binary for {} exited with status {} (run {}/{})",
                        item.level.as_flag(),
                        out.status.code().unwrap_or(1),
                        run_idx + 1,
                        runs
                    );
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    if !stdout.trim().is_empty() {
                        eprintln!("--- stdout ---\n{}", stdout.trim_end());
                    }
                    if !stderr.trim().is_empty() {
                        eprintln!("--- stderr ---\n{}", stderr.trim_end());
                    }
                    run_failed = true;
                    break;
                }
                Err(e) => {
                    eprintln!(
                        "error: failed to execute benchmark binary for {}: {e}",
                        item.level.as_flag()
                    );
                    run_failed = true;
                    break;
                }
            }
        }
        let _ = fs::remove_file(&item.bin_path);
        if run_failed {
            break;
        }
        rows.push(BenchRow {
            level: item.level,
            lto: item.lto,
            cpu: item.cpu.clone(),
            compile_ms: item.compile_ms,
            run_ms: total_run_ms / (runs as f64),
            binary_bytes: item.binary_bytes,
            stats: item.stats.clone(),
        });
    }

    if run_failed {
        for item in &compiled {
            let _ = fs::remove_file(&item.bin_path);
        }
        return ExitCode::FAILURE;
    }

    // Determine speedup baseline (prefer O0, else first level).
    let (baseline_ms, speedup_header) =
        if let Some(o0) = rows.iter().find(|r| r.level == OptLevel::O0) {
            (o0.run_ms, "Speedup vs O0".to_string())
        } else {
            let first = &rows[0];
            (
                first.run_ms,
                format!("Speedup vs {}", first.level.as_flag().trim_start_matches('-')),
            )
        };

    println!(
        "Benchmark: {} (target={}, runs={}, verified={})",
        path,
        target.triple(),
        runs,
        if verified_gate { "yes" } else { "no" }
    );

    let formatted: Vec<[String; 9]> = rows
        .iter()
        .map(|r| {
            let speedup = if r.run_ms > 0.0 && baseline_ms > 0.0 {
                format!("{:.2}x", baseline_ms / r.run_ms)
            } else {
                "1.00x".to_string()
            };
            let opt_ms = format!("{}/{}ms", r.stats.ast_opt_ms, r.stats.llvm_opt_ms);
            let ir_lines = format!("{} -> {}", r.stats.ir_lines_before, r.stats.ir_lines_after);
            [
                r.level.as_flag().to_string(),
                r.lto.as_str().to_string(),
                r.cpu.clone(),
                format!("{:.1}", r.compile_ms),
                opt_ms,
                format!("{:.2}", r.run_ms),
                speedup,
                format!("{:.1}", r.binary_bytes as f64 / 1024.0),
                ir_lines,
            ]
        })
        .collect();

    let headers: [&str; 9] = [
        "Level",
        "LTO",
        "CPU",
        "Compile(ms)",
        "Opt(ast/llvm)",
        "Run(ms)",
        &speedup_header,
        "Binary(KB)",
        "IR Lines",
    ];
    let right_align = [false, false, false, true, true, true, true, true, true];
    let mut widths: [usize; 9] = headers.map(|h| h.len());
    for row in &formatted {
        for (c, cell) in row.iter().enumerate() {
            if cell.len() > widths[c] {
                widths[c] = cell.len();
            }
        }
    }

    let make_border = |widths: &[usize; 9]| -> String {
        let mut s = String::from("+");
        for w in widths {
            s.push_str(&"-".repeat(*w + 2));
            s.push('+');
        }
        s
    };

    let border = make_border(&widths);
    println!("{border}");
    print!("|");
    for (c, h) in headers.iter().enumerate() {
        print!(" {:<width$} |", h, width = widths[c]);
    }
    println!();
    println!("{border}");
    for row in &formatted {
        print!("|");
        for (c, cell) in row.iter().enumerate() {
            if right_align[c] {
                print!(" {:>width$} |", cell, width = widths[c]);
            } else {
                print!(" {:<width$} |", cell, width = widths[c]);
            }
        }
        println!();
    }
    println!("{border}");

    if emit_opt_report {
        if let Some(best) = rows
            .iter()
            .max_by_key(|r| (r.level.llvm_numeric(), usize::from(r.level == OptLevel::Ofast)))
        {
            let mut rep_opts = CodegenOptions::for_target(best.level, target);
            rep_opts.runtime_contracts = runtime_contracts_override
                .unwrap_or(!(verified_gate && best.level.llvm_numeric() >= 2));
            rep_opts.cpu = cpu_override.clone();
            rep_opts.features = features.clone();
            rep_opts.emit_opt_report = true;
            println!();
            print!("{}", best.stats.format_report(&rep_opts.to_opt_config()));
        }
    }

    ExitCode::SUCCESS
}

fn cmd_lsp(std_root: Option<PathBuf>) -> ExitCode {
    match demantoid_lsp::run_stdio_server(std_root) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("error: LSP server failed: {e}");
            ExitCode::FAILURE
        }
    }
}

// ============================================================================
// `dm fmt` — Canonical 2-Space Ruby-Style Formatter for `.dm`
// ============================================================================

fn cmd_fmt(args: &[String]) -> ExitCode {
    let mut check_only = false;
    let mut files: Vec<String> = Vec::new();
    for a in args {
        match a.as_str() {
            "--check" => check_only = true,
            other if other.starts_with('-') => {
                eprintln!("error: unknown option `{other}`");
                return ExitCode::FAILURE;
            }
            other => files.push(other.to_string()),
        }
    }
    if files.is_empty() {
        eprintln!("error: `dm fmt` requires at least one `.dm` file");
        return ExitCode::FAILURE;
    }

    let mut needs_fmt = false;
    let mut had_err = false;
    for path in &files {
        let src = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: cannot read `{path}`: {e}");
                had_err = true;
                continue;
            }
        };
        let formatted = format_demantoid(&src);
        if formatted != src {
            if check_only {
                println!("DIFF {path}");
                needs_fmt = true;
            } else if let Err(e) = fs::write(path, &formatted) {
                eprintln!("error: cannot write `{path}`: {e}");
                had_err = true;
            } else {
                println!("FMT  {path}");
            }
        } else if check_only {
            println!("OK   {path}");
        }
    }

    if had_err || (check_only && needs_fmt) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FmtBlock {
    Normal,
    Trait,
    ExternSpec,
    Match,
    WhenBody,
}

#[derive(Debug, Default)]
struct AstFmtHints {
    block_module_lines: HashSet<usize>,
    trait_block_fn_lines: HashSet<usize>,
}

fn collect_ast_fmt_hints(src: &str) -> AstFmtHints {
    let mut hints = AstFmtHints::default();
    let Ok(program) = parse_str(src) else {
        return hints;
    };
    let mut line_starts = vec![0usize];
    for (i, b) in src.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    let offset_to_line = |off: usize| -> usize {
        match line_starts.binary_search(&off) {
            Ok(idx) => idx,
            Err(idx) => idx.saturating_sub(1),
        }
    };

    fn walk_items(
        items: &[Item],
        offset_to_line: &dyn Fn(usize) -> usize,
        hints: &mut AstFmtHints,
    ) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => {
                    hints.block_module_lines.insert(offset_to_line(item.span.start));
                    walk_items(&m.items, offset_to_line, hints);
                }
                ItemKind::Trait(tr) => {
                    for m in &tr.methods {
                        if matches!(m.body, Some(FnBody::Block(_))) {
                            hints.trait_block_fn_lines.insert(offset_to_line(m.span.start));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    walk_items(&program.items, &offset_to_line, &mut hints);
    hints
}

#[derive(Debug)]
struct ScannedLine {
    words: Vec<String>,
    has_standalone_eq: bool,
    eq_followed_by: Option<String>,
    open_delims: usize,
    close_delims: usize,
    starts_with_close_delim: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FmtStringState {
    Normal,
    DoubleQuote { interp_depth: usize },
    RawString { hashes: usize },
}

/// Scan code tokens on a single line while preserving string/char literals and `#` comments verbatim,
/// tracking multi-line string literal state across lines.
fn scan_code_line(trimmed: &str, str_state: &mut FmtStringState) -> ScannedLine {
    let bytes = trimmed.as_bytes();
    let mut i = 0usize;
    let mut words: Vec<String> = Vec::new();
    let mut has_standalone_eq = false;
    let mut just_saw_standalone_eq = false;
    let mut eq_followed_by: Option<String> = None;
    let mut open_delims = 0usize;
    let mut close_delims = 0usize;
    let mut starts_with_close_delim = false;
    let mut saw_any_code = false;

    while i < bytes.len() {
        // Continue an active multi-line raw string from a previous line
        if let FmtStringState::RawString { hashes } = *str_state {
            saw_any_code = true;
            if bytes[i] == b'"' {
                let mut matched = true;
                for h in 0..hashes {
                    if bytes.get(i + 1 + h) != Some(&b'#') {
                        matched = false;
                        break;
                    }
                }
                if matched {
                    i += 1 + hashes;
                    *str_state = FmtStringState::Normal;
                    continue;
                }
            }
            i += 1;
            continue;
        }
        // Continue an active multi-line double-quoted string from a previous line
        if let FmtStringState::DoubleQuote { mut interp_depth } = *str_state {
            saw_any_code = true;
            if interp_depth == 0 {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if bytes[i] == b'#' && bytes.get(i + 1) == Some(&b'{') {
                    interp_depth = 1;
                    *str_state = FmtStringState::DoubleQuote { interp_depth };
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    *str_state = FmtStringState::Normal;
                    continue;
                }
                i += 1;
                continue;
            } else {
                if bytes[i] == b'{' {
                    interp_depth += 1;
                    *str_state = FmtStringState::DoubleQuote { interp_depth };
                } else if bytes[i] == b'}' {
                    interp_depth -= 1;
                    *str_state = FmtStringState::DoubleQuote { interp_depth };
                } else if bytes[i] == b'"' {
                    i += 1;
                    while i < bytes.len() {
                        if bytes[i] == b'\\' {
                            i = (i + 2).min(bytes.len());
                        } else if bytes[i] == b'"' {
                            i += 1;
                            break;
                        } else {
                            i += 1;
                        }
                    }
                    continue;
                }
                i += 1;
                continue;
            }
        }

        let b = bytes[i];
        // Line comment `# ...` (but NOT `#[...]` attribute)
        if b == b'#' {
            if bytes.get(i + 1) == Some(&b'[') {
                // Attribute `#[...]`: skip to matching `]` while respecting string literals
                i += 2;
                let mut depth = 1usize;
                while i < bytes.len() && depth > 0 {
                    if bytes[i] == b'"' {
                        i += 1;
                        while i < bytes.len() {
                            if bytes[i] == b'\\' {
                                i = (i + 2).min(bytes.len());
                            } else if bytes[i] == b'"' {
                                i += 1;
                                break;
                            } else {
                                i += 1;
                            }
                        }
                        continue;
                    }
                    if bytes[i] == b'[' {
                        depth += 1;
                    } else if bytes[i] == b']' {
                        depth -= 1;
                    }
                    i += 1;
                }
                saw_any_code = true;
                continue;
            }
            break;
        }
        // Raw string literal `r"..."` or `r#"..."#`
        if b == b'r' {
            let mut hashes = 0usize;
            while bytes.get(i + 1 + hashes) == Some(&b'#') {
                hashes += 1;
            }
            if bytes.get(i + 1 + hashes) == Some(&b'"') {
                saw_any_code = true;
                just_saw_standalone_eq = false;
                i += 1 + hashes + 1;
                let mut closed = false;
                while i < bytes.len() {
                    if bytes[i] == b'"' {
                        let mut matched = true;
                        for h in 0..hashes {
                            if bytes.get(i + 1 + h) != Some(&b'#') {
                                matched = false;
                                break;
                            }
                        }
                        if matched {
                            i += 1 + hashes;
                            closed = true;
                            break;
                        }
                    }
                    i += 1;
                }
                if !closed {
                    *str_state = FmtStringState::RawString { hashes };
                }
                continue;
            }
        }
        // Double-quoted string literal (with escapes and nested `#{...}` interpolation)
        if b == b'"' {
            saw_any_code = true;
            just_saw_standalone_eq = false;
            i += 1;
            let mut interp_depth = 0usize;
            let mut closed = false;
            while i < bytes.len() {
                if interp_depth == 0 {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                        continue;
                    }
                    if bytes[i] == b'#' && bytes.get(i + 1) == Some(&b'{') {
                        interp_depth = 1;
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        i += 1;
                        closed = true;
                        break;
                    }
                    i += 1;
                } else {
                    if bytes[i] == b'{' {
                        interp_depth += 1;
                    } else if bytes[i] == b'}' {
                        interp_depth -= 1;
                    } else if bytes[i] == b'"' {
                        // Inner string literal inside interpolation
                        i += 1;
                        while i < bytes.len() {
                            if bytes[i] == b'\\' {
                                i = (i + 2).min(bytes.len());
                            } else if bytes[i] == b'"' {
                                i += 1;
                                break;
                            } else {
                                i += 1;
                            }
                        }
                        continue;
                    }
                    i += 1;
                }
            }
            if !closed {
                *str_state = FmtStringState::DoubleQuote { interp_depth };
            }
            continue;
        }
        // Char literal `'...'`
        if b == b'\'' {
            saw_any_code = true;
            just_saw_standalone_eq = false;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                } else if bytes[i] == b'\'' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Delimiters
        if matches!(b, b'(' | b'[' | b'{') {
            saw_any_code = true;
            just_saw_standalone_eq = false;
            open_delims += 1;
            i += 1;
            continue;
        }
        if matches!(b, b')' | b']' | b'}') {
            if !saw_any_code {
                starts_with_close_delim = true;
            }
            saw_any_code = true;
            just_saw_standalone_eq = false;
            if open_delims > 0 {
                open_delims -= 1;
            } else {
                close_delims += 1;
            }
            i += 1;
            continue;
        }
        // Operators involving `=`
        if b == b'=' {
            saw_any_code = true;
            let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
            let next = bytes.get(i + 1).copied();
            let compound =
                matches!(prev, Some(b'!' | b'<' | b'>' | b'+' | b'-' | b'*' | b'/' | b'=' | b'?'))
                    || matches!(next, Some(b'=' | b'>'));
            if !compound && open_delims == 0 {
                has_standalone_eq = true;
                just_saw_standalone_eq = true;
            } else {
                just_saw_standalone_eq = false;
            }
            i += 1;
            continue;
        }
        // Identifiers / keywords (keep `?` and `!` suffixes)
        if b.is_ascii_alphabetic() || b == b'_' {
            saw_any_code = true;
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b'?' | b'!'))
            {
                i += 1;
            }
            let word = trimmed[start..i].to_string();
            if just_saw_standalone_eq && eq_followed_by.is_none() {
                eq_followed_by = Some(word.clone());
            }
            just_saw_standalone_eq = false;
            words.push(word);
            continue;
        }
        saw_any_code = true;
        just_saw_standalone_eq = false;
        i += 1;
    }

    ScannedLine {
        words,
        has_standalone_eq,
        eq_followed_by,
        open_delims,
        close_delims,
        starts_with_close_delim,
    }
}

pub fn format_demantoid(src: &str) -> String {
    let normalized = src.replace("\r\n", "\n");
    let hints = collect_ast_fmt_hints(&normalized);
    let mut stack: Vec<FmtBlock> = Vec::new();
    let mut delim_depth: usize = 0;
    let mut saw_first_code_line = false;
    let mut str_state = FmtStringState::Normal;
    let mut out_lines: Vec<String> = Vec::new();

    for (line_idx, raw_line) in normalized.split('\n').enumerate() {
        // Lines continuing a multi-line string literal MUST be preserved verbatim (never trimmed/indented)
        if str_state != FmtStringState::Normal {
            let scan = scan_code_line(raw_line, &mut str_state);
            out_lines.push(raw_line.to_string());
            if str_state == FmtStringState::Normal {
                delim_depth = delim_depth.saturating_sub(scan.close_delims) + scan.open_delims;
            }
            continue;
        }

        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            out_lines.push(String::new());
            continue;
        }

        // Pure comment line: keep text verbatim at current indentation level.
        if trimmed.starts_with('#') && !trimmed.starts_with("#[") {
            let indent = (stack.len() + delim_depth) * 2;
            out_lines.push(format!("{}{}", " ".repeat(indent), trimmed));
            continue;
        }

        let scan = scan_code_line(trimmed, &mut str_state);
        let first = scan.words.first().map(|s| s.as_str()).unwrap_or("");
        let is_first_code = !saw_first_code_line;
        saw_first_code_line = true;

        // 1. Pre-line dedents (`end`, `elsif`, `else`, `when`, leading closing delimiter)
        let mut line_delim_adjust = 0usize;
        if scan.starts_with_close_delim && scan.close_delims > 0 {
            line_delim_adjust = scan.close_delims.min(delim_depth);
        }

        let mut temp_dedent = false;
        match first {
            "end" => {
                if matches!(stack.last(), Some(FmtBlock::WhenBody)) {
                    stack.pop();
                }
                stack.pop();
            }
            "elsif" | "else" => {
                if matches!(stack.last(), Some(FmtBlock::WhenBody)) {
                    stack.pop();
                }
                temp_dedent = !stack.is_empty();
            }
            "when" => {
                if matches!(stack.last(), Some(FmtBlock::WhenBody)) {
                    stack.pop();
                }
            }
            _ => {}
        }

        let effective_block_depth = if temp_dedent {
            stack.len().saturating_sub(1)
        } else {
            stack.len()
        };
        let effective_delim_depth = delim_depth.saturating_sub(line_delim_adjust);
        let indent = (effective_block_depth + effective_delim_depth) * 2;
        out_lines.push(format!("{}{}", " ".repeat(indent), trimmed));

        // 2. Update delimiter nesting after emitting the line
        delim_depth = delim_depth.saturating_sub(scan.close_delims) + scan.open_delims;

        // 3. Post-line block opens (skip if balanced by an inline `end` on the same line)
        let inline_ends = scan
            .words
            .iter()
            .skip(if first == "end" { 1 } else { 0 })
            .filter(|w| w.as_str() == "end")
            .count();

        let opened = detect_opened_block(
            &scan,
            line_idx,
            is_first_code,
            stack.last().copied(),
            &hints,
        );
        if let Some(blk) = opened {
            if inline_ends == 0 {
                stack.push(blk);
            }
        }
    }

    // Trim trailing empty lines and ensure a single trailing newline for non-empty files.
    while out_lines.last().is_some_and(|l| l.is_empty()) {
        out_lines.pop();
    }
    if out_lines.is_empty() {
        return String::new();
    }
    let mut result = out_lines.join("\n");
    result.push('\n');
    result
}

fn detect_opened_block(
    scan: &ScannedLine,
    line_idx: usize,
    is_first_code: bool,
    current_block: Option<FmtBlock>,
    hints: &AstFmtHints,
) -> Option<FmtBlock> {
    let words = &scan.words;
    if words.is_empty() {
        return None;
    }

    // Skip leading modifiers (`pub`, `verified`, `total`, `pure`, `spec`, `view`, `trusted`)
    let mut idx = 0usize;
    while idx < words.len() {
        match words[idx].as_str() {
            "pub" | "verified" | "total" | "pure" | "spec" | "view" | "trusted" => idx += 1,
            _ => break,
        }
    }
    let head = words.get(idx).map(|s| s.as_str()).unwrap_or("");

    match head {
        "module" => {
            if hints.block_module_lines.contains(&line_idx) {
                return Some(FmtBlock::Normal);
            }
            if is_first_code {
                return None; // File-level `module Foo` declaration (no `end`)
            }
            return Some(FmtBlock::Normal);
        }
        "struct" | "extend" => return Some(FmtBlock::Normal),
        "enum" => {
            // `enum Shape = Circle(Float64) | Empty` is a one-line enum declaration
            if scan.has_standalone_eq {
                return None;
            }
            return Some(FmtBlock::Normal);
        }
        "extern_spec" => return Some(FmtBlock::ExternSpec),
        "trait" => {
            // `trait Printable = Display + Debug` is a one-line trait alias
            if scan.has_standalone_eq {
                return None;
            }
            return Some(FmtBlock::Trait);
        }
        "impl" => {
            // `impl Trait for Type via @field` is a one-line delegation
            if words.iter().any(|w| w == "via") {
                return None;
            }
            return Some(FmtBlock::Normal);
        }
        "def" => {
            // One-line expression body: `def foo(x: Int64) -> Int64 = x + 1`
            if scan.has_standalone_eq {
                return None;
            }
            if matches!(current_block, Some(FmtBlock::ExternSpec)) {
                return None;
            }
            if matches!(current_block, Some(FmtBlock::Trait)) {
                return if hints.trait_block_fn_lines.contains(&line_idx) {
                    Some(FmtBlock::Normal)
                } else {
                    None
                };
            }
            return Some(FmtBlock::Normal);
        }
        "while" | "for" => return Some(FmtBlock::Normal),
        "match" | "case" => return Some(FmtBlock::Match),
        "when" => {
            // `when Some(v) then expr` is single-line; `when Err(e)` opens a multi-line arm body
            if words.iter().any(|w| w == "then") {
                return None;
            }
            return Some(FmtBlock::WhenBody);
        }
        "if" => return Some(FmtBlock::Normal),
        _ => {}
    }

    // Check for RHS `= if ...` or `= match ...` / `= case ...` (ignoring postfix `x = 1 if ok`)
    if scan.has_standalone_eq {
        if matches!(scan.eq_followed_by.as_deref(), Some("match" | "case")) {
            return Some(FmtBlock::Match);
        }
        if scan.eq_followed_by.as_deref() == Some("if") && !words.iter().any(|w| w == "then") {
            return Some(FmtBlock::Normal);
        }
    }

    // Check for trailing `do` block (`region do |r|`, `3.times do |i|`, `defer do`, `trusted(...) do`, etc.)
    if words.iter().any(|w| w == "do") {
        return Some(FmtBlock::Normal);
    }

    None
}

// ============================================================================
// `dm init <dir>` — Project Scaffolder
// ============================================================================

fn escape_dm_and_toml_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn cmd_init(args: &[String]) -> ExitCode {
    let mut dir_arg: Option<&str> = None;
    let mut force = false;
    for a in args {
        if a == "--force" {
            force = true;
            continue;
        }
        if a.starts_with('-') {
            eprintln!("error: unknown option `{a}`");
            return ExitCode::FAILURE;
        }
        if dir_arg.is_some() {
            eprintln!("error: `dm init` accepts only a single target directory");
            return ExitCode::FAILURE;
        }
        dir_arg = Some(a.as_str());
    }
    let Some(dir_arg) = dir_arg else {
        eprintln!("error: `dm init` requires a target directory");
        return ExitCode::FAILURE;
    };
    let root = PathBuf::from(dir_arg);
    let pkg_name = root
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && *s != ".")
        .unwrap_or("demantoid_app");
    let pkg_escaped = escape_dm_and_toml_str(pkg_name);
    let mod_name = to_pascal_case(pkg_name);

    let dirs = [
        root.clone(),
        root.join("src"),
        root.join("tests"),
        root.join("specs"),
    ];
    for d in &dirs {
        if let Err(e) = fs::create_dir_all(d) {
            eprintln!("error: cannot create directory `{}`: {e}", d.display());
            return ExitCode::FAILURE;
        }
    }

    let toml_content = format!(
        "[package]\nname = \"{pkg_escaped}\"\nversion = \"0.1.0\"\nedition = \"2026\"\n\n[verify]\nverify_gate = true\nspecs_lock = \"specs/specs.lock\"\n"
    );
    let main_dm = format!(
        "# {mod_name} — Demantoid Application\nmodule {mod_name}\nimport std.math\n\nverified total def clamp_score(x: Int64) -> res: Int64\n  ensures res >= 0 && res <= 100\n\n  clamp_i64(x, 0, 100)\nend\n\ndef main -> Int64\n  score = clamp_score(120)\n  puts \"Hello from {pkg_escaped}! score=#{{score}}\"\n  0\nend\n"
    );
    let test_dm = format!(
        "# Specs for {mod_name}\nmodule {mod_name}Test\nimport std.math\nimport std.test\n\ndescribe \"{mod_name}\" do\n  it \"clamps and compares integers cleanly\" do\n    expect(abs_i64(-42)).to_eq(42)\n    expect(clamp_i64(150, 0, 100)).to_eq(100)\n    expect(min_i64(7, 3)).to_eq(3)\n    expect(max_i64(7, 3)).to_eq(7)\n  end\nend\n"
    );

    let files = [
        (root.join("demantoid.toml"), toml_content),
        (root.join("src/main.dm"), main_dm),
        (root.join("tests/main_test.dm"), test_dm),
        (root.join("specs/.keep"), String::new()),
    ];

    if !force {
        for (path, _) in &files {
            if path.exists() {
                eprintln!(
                    "error: `{}` already exists (pass `--force` to overwrite)",
                    path.display()
                );
                return ExitCode::FAILURE;
            }
        }
    }

    for (path, content) in &files {
        if let Err(e) = fs::write(path, content) {
            eprintln!("error: cannot write `{}`: {e}", path.display());
            return ExitCode::FAILURE;
        }
        println!("CREATED {}", path.display());
    }

    println!("Initialized Demantoid project `{pkg_name}` in {}", root.display());
    ExitCode::SUCCESS
}

fn to_pascal_case(s: &str) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap_next {
                out.push(ch.to_ascii_uppercase());
                cap_next = false;
            } else {
                out.push(ch);
            }
        } else {
            cap_next = true;
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'M');
    }
    out
}

// ============================================================================
// `dm test [path]` — Native Test Runner
// ============================================================================

fn cmd_test(args: &[String], std_root: Option<&Path>, rt_path: Option<&Path>) -> ExitCode {
    let Some(rt) = rt_path else {
        eprintln!("error: cannot locate or build Rust runtime `libdemantoid_rt.a`");
        return ExitCode::FAILURE;
    };

    let mut target: Option<PathBuf> = None;
    let mut filter: Option<String> = None;
    let mut opt_overrides = OptOverrides::default();

    let mut i = 0;
    while i < args.len() {
        match opt_overrides.try_parse_arg(args, &mut i, false) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        match parse_flag_value(args, &mut i, "--filter") {
            Ok(Some(val)) => {
                filter = Some(val.to_string());
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        let cur = args[i].as_str();
        if !cur.starts_with('-') {
            if target.is_some() {
                eprintln!("error: `dm test` accepts only one target path (unexpected `{cur}`)");
                return ExitCode::FAILURE;
            }
            target = Some(PathBuf::from(cur));
            i += 1;
        } else {
            eprintln!("error: unknown option `{cur}`");
            return ExitCode::FAILURE;
        }
    }

    let target = target.unwrap_or_else(|| PathBuf::from("."));

    let mut test_files = Vec::new();
    discover_test_files(&target, &mut test_files);
    test_files.sort();
    test_files.dedup();
    // Forward `--filter` via `DM_TEST_FILTER` so test functions inside every `*_test.dm`
    // can match even when the filename itself doesn't contain the filter substring.
    if let Some(ref flt) = filter {
        if target.is_dir() {
            let matching_paths: Vec<PathBuf> = test_files
                .iter()
                .filter(|p| p.to_string_lossy().contains(flt.as_str()))
                .cloned()
                .collect();
            if !matching_paths.is_empty() {
                test_files = matching_paths;
            }
        }
    }

    if test_files.is_empty() {
        eprintln!(
            "error: no `*_test.dm` or `*_spec.dm` files found under `{}`{}",
            target.display(),
            filter
                .as_deref()
                .map(|f| format!(" matching filter `{f}`"))
                .unwrap_or_default()
        );
        return ExitCode::FAILURE;
    }

    println!("running {} test file(s)", test_files.len());
    let mut passed = 0usize;
    let mut failed = 0usize;
    let host_target = TargetSpec::host();
    let cfg = host_target.cfg_context(false).with_test(true);
    let opts = opt_overrides.to_codegen_options(
        OptLevel::O1,
        host_target,
        false,
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );

    for (idx, path) in test_files.iter().enumerate() {
        let start = Instant::now();
        let path_str = path.to_string_lossy().to_string();

        let checked = match load_and_check_with_cfg(path, std_root, &cfg) {
            Ok(c) => c,
            Err(diags) => {
                println!("test {} ... FAILED (typecheck)", path.display());
                render_errors(&path_str, &diags);
                failed += 1;
                continue;
            }
        };

        let tmp_guard = CliTempFile(make_unique_temp_bin(&format!("dm_test_{idx}")));
        let tmp_bin = tmp_guard.0.clone();
        let emit = EmitTargets {
            output_path: &tmp_bin,
            emit_llvm: None,
            emit_llvm_unopt: None,
            emit_bc: None,
            emit_asm: None,
        };

        match compile_to_native_full(&checked, &opts, rt, &emit) {
            Ok(stats) => {
                if opts.emit_opt_report {
                    print!("{}", stats.format_report(&opts.to_opt_config()));
                }
            }
            Err(diags) => {
                println!("test {} ... FAILED (codegen)", path.display());
                render_errors(&path_str, &diags);
                failed += 1;
                continue;
            }
        }

        let mut run_cmd = Command::new(&tmp_bin);
        if let Some(ref flt) = filter {
            run_cmd.env("DM_TEST_FILTER", flt);
        }
        let output = run_cmd.output();
        drop(tmp_guard);
        let elapsed_ms = start.elapsed().as_millis();

        match output {
            Ok(out) if out.status.success() => {
                println!("test {} ... ok ({elapsed_ms}ms)", path.display());
                passed += 1;
            }
            Ok(out) => {
                println!(
                    "test {} ... FAILED (exit {}, {elapsed_ms}ms)",
                    path.display(),
                    out.status.code().unwrap_or(1)
                );
                let stdout = String::from_utf8_lossy(&out.stdout);
                let stderr = String::from_utf8_lossy(&out.stderr);
                if !stdout.trim().is_empty() {
                    println!("--- stdout ---\n{}", stdout.trim_end());
                }
                if !stderr.trim().is_empty() {
                    eprintln!("--- stderr ---\n{}", stderr.trim_end());
                }
                failed += 1;
            }
            Err(e) => {
                println!("test {} ... FAILED ({e})", path.display());
                failed += 1;
            }
        }
    }

    println!();
    if failed == 0 {
        println!("test result: ok. {passed} passed; 0 failed");
        ExitCode::SUCCESS
    } else {
        println!("test result: FAILED. {passed} passed; {failed} failed");
        ExitCode::FAILURE
    }
}

fn discover_test_files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_file() {
        if path.extension().and_then(|e| e.to_str()) == Some("dm") {
            out.push(path.to_path_buf());
        }
        return;
    }
    if !path.is_dir() {
        return;
    }
    let tests_subdir = path.join("tests");
    let spec_subdir = path.join("spec");
    let has_test_dir = tests_subdir.is_dir() || spec_subdir.is_dir();
    if tests_subdir.is_dir() {
        walk_test_dir(&tests_subdir, out);
    }
    if spec_subdir.is_dir() {
        walk_test_dir(&spec_subdir, out);
    }
    // Also check direct `*_test.dm` / `*_spec.dm` files in `path` (or recursively if no `tests/` or `spec/` subdir)
    if has_test_dir {
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && is_test_dm_file(&p) {
                    out.push(p);
                }
            }
        }
    } else {
        walk_test_dir(path, out);
    }
}

fn walk_test_dir(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if p.is_dir() {
            if matches!(name_str.as_ref(), "target" | ".git" | "node_modules") {
                continue;
            }
            walk_test_dir(&p, out);
        } else if is_test_dm_file(&p) {
            out.push(p);
        }
    }
}

fn is_test_dm_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|n| n.ends_with("_test.dm") || n.ends_with("_spec.dm"))
}

fn print_usage() {
    println!(
        "Demantoid compiler (dm) v{} — Ruby ergonomics · MVS zero-GC · LLVM · Native Formal Verifier",
        env!("CARGO_PKG_VERSION")
    );
    println!();
    println!("Usage:");
    println!("  dm parse  <file.dm>...                      Lex & parse and report AST summary");
    println!("  dm check  <file.dm>... [--target <triple|arch|os>] [--os <linux|macos|windows|freebsd|wasi>] [--test]");
    println!("                                              Typecheck + MVS/View/Trait/no_alloc + #[cfg] checks");
    println!("  dm verify <file.dm> [--target <triple|arch|os>] [--os <os>] [--test] [--emit-cert <dir>]");
    println!("                      [--lock-specs <f>] [--check-lock <f>]");
    println!("                                              Prove verified/total contracts via native Demantoid verifier");
    println!("  dm build  <file.dm> [-o <out>] [--target <triple|arch|os>] [--os <linux|macos|windows|freebsd|wasi>] [--test] [--bench[=<name>]]");
    println!("                      [-O0|-O1|-O2|-O3|-Os|-Oz|-Ofast] [--opt-level <lvl>] [--verified]");
    println!("                      [--cpu <cpu>] [--features <+f1,+f2,...>] [--lto none|thin|full]");
    println!("                      [--fast-math] [--auto-parallel | --no-auto-parallel]");
    println!("                      [--par-threshold <n>] [--runtime-contracts | --no-runtime-contracts] [--opt-report]");
    println!("                      [--emit-llvm <f.ll>] [--emit-llvm-unopt <f.ll>]");
    println!("                      [--emit-bc <f.bc>] [--emit-asm <f.s>]");
    println!("                      [--pgo-gen | --pgo-use <profile>] [--emit-relocs] [--rt-lto]");
    println!("                      [-l <lib>] [-L <dir>] [--c-src <file.c>]");
    println!("                                              Compile to native binary/object via LLVM 23 (default -O2)");
    println!("  dm run    <file.dm> [-O0|-O1|-O2|-O3|-Os|-Oz|-Ofast] [--opt-level <lvl>] [--verified]");
    println!("                      [--cpu <cpu>] [--features <+f1,+f2,...>] [--lto none|thin|full]");
    println!("                      [--fast-math] [--auto-parallel | --no-auto-parallel]");
    println!("                      [--par-threshold <n>] [--runtime-contracts | --no-runtime-contracts] [--opt-report]");
    println!("                      [--emit-llvm <f.ll>] [--emit-llvm-unopt <f.ll>]");
    println!("                      [--emit-bc <f.bc>] [--emit-asm <f.s>]");
    println!("                      [-l <lib>] [-L <dir>] [--c-src <file.c>] [-- <args>...]");
    println!("                                              Compile & execute natively (default -O1)");
    println!("  dm bench  <file.dm> [--levels <O0,O1,O2,O3,Ofast>] [--runs <k>] [--cpu <cpu>]");
    println!("                      [--verified] [--runtime-contracts | --no-runtime-contracts] [--opt-report]");
    println!("                      [-l <lib>] [-L <dir>] [--c-src <file.c>] [-- <args>...]");
    println!("                                              Parallel multi-tier compile & sequential runtime benchmark");
    println!("  dm audit  <file.dm> [--target <triple|arch|os>] [--os <os>] [--json]");
    println!("                                              Audit TCB (trusted / extern_spec / hash)");
    println!("  dm fmt    <file.dm>... [--check]            Format `.dm` files (canonical 2-space style)");
    println!("  dm init   <dir>                             Scaffold a new Demantoid project");
    println!("  dm test   [path] [--filter <substr>] [-O0..-O3|-Os|-Oz|-Ofast]");
    println!("                                              Discover & run `*_test.dm` / `*_spec.dm` suites natively with #[cfg(test)] (default -O1)");
    println!("  dm lsp                                      Start the stdio JSON-RPC 2.0 Language Server");
    println!("  dm --version | -V                           Print compiler version");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_strings(slice: &[&str]) -> Vec<String> {
        slice.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parse_opt_flags_and_overrides() {
        let args = to_strings(&[
            "-O3",
            "--cpu",
            "x86-64-v3",
            "--features",
            "+avx2, +fma",
            "--lto=thin",
            "--fast-math",
            "--no-auto-parallel",
            "--par-threshold",
            "4096",
            "--opt-report",
            "--emit-llvm",
            "out.ll",
            "--emit-llvm-unopt",
            "unopt.ll",
            "--emit-bc",
            "out.bc",
            "--emit-asm",
            "out.s",
        ]);
        let mut ov = OptOverrides::default();
        let mut i = 0;
        while i < args.len() {
            assert!(ov.try_parse_arg(&args, &mut i, true).unwrap());
        }
        let opts = ov.to_codegen_options(
            OptLevel::O2,
            TargetSpec::from_arch(demantoid_codegen_llvm::TargetArch::X86_64),
            true,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        assert_eq!(opts.opt_level, OptLevel::O3);
        assert_eq!(opts.cpu.as_deref(), Some("x86-64-v3"));
        assert_eq!(opts.features, vec!["+avx2".to_string(), "+fma".to_string()]);
        assert_eq!(opts.lto, LtoMode::Thin);
        assert!(opts.fast_math);
        assert!(!opts.auto_parallel);
        assert_eq!(opts.parallel_threshold, 4096);
        assert!(!opts.runtime_contracts);
        assert!(opts.emit_opt_report);
        assert_eq!(ov.emit_llvm.as_deref(), Some(Path::new("out.ll")));
        assert_eq!(ov.emit_llvm_unopt.as_deref(), Some(Path::new("unopt.ll")));
        assert_eq!(ov.emit_bc.as_deref(), Some(Path::new("out.bc")));
        assert_eq!(ov.emit_asm.as_deref(), Some(Path::new("out.s")));
    }

    #[test]
    fn o3_inherits_for_level_defaults_unless_overridden() {
        let args = to_strings(&["-O3"]);
        let mut ov = OptOverrides::default();
        let mut i = 0;
        assert!(ov.try_parse_arg(&args, &mut i, true).unwrap());
        let opts = ov.to_codegen_options(
            OptLevel::O2,
            TargetSpec::from_arch(demantoid_codegen_llvm::TargetArch::X86_64),
            false,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        assert_eq!(opts.opt_level, OptLevel::O3);
        assert_eq!(opts.lto, LtoMode::Full);
        assert!(opts.auto_parallel);
        assert!(!opts.fast_math);
        assert!(opts.runtime_contracts);
    }

    #[test]
    fn reject_invalid_opt_values() {
        for bad in [
            vec!["-O9"],
            vec!["--opt-level", "bogus"],
            vec!["--lto", "invalid"],
            vec!["--par-threshold", "-5"],
            vec!["--cpu"],
        ] {
            let args = to_strings(&bad);
            let mut ov = OptOverrides::default();
            let mut i = 0;
            assert!(ov.try_parse_arg(&args, &mut i, true).is_err(), "expected error for {bad:?}");
        }
    }

    #[test]
    fn reject_unknown_flags_in_audit_verify_init() {
        assert_eq!(cmd_audit(&to_strings(&["--unknown", "foo.dm"]), None), ExitCode::FAILURE);
        assert_eq!(cmd_verify(&to_strings(&["foo.dm", "--lock-specs"]), None), ExitCode::FAILURE);
        assert_eq!(cmd_init(&to_strings(&["--unknown-flag"])), ExitCode::FAILURE);
        assert_eq!(cmd_init(&to_strings(&["dir1", "dir2"])), ExitCode::FAILURE);
    }

    #[test]
    fn verified_and_runtime_contract_flag_matrix() {
        // 1. --verified + -O2 / -O3 / -Ofast automatically disables runtime contracts
        for lvl_flag in ["-O2", "-O3", "-Ofast"] {
            let args = to_strings(&[lvl_flag]);
            let mut ov = OptOverrides::default();
            let mut i = 0;
            assert!(ov.try_parse_arg(&args, &mut i, true).unwrap());
            let opts = ov.to_codegen_options(
                OptLevel::O2,
                TargetSpec::from_arch(demantoid_codegen_llvm::TargetArch::X86_64),
                true,
                Vec::new(),
                Vec::new(),
                Vec::new(),
            );
            assert!(
                !opts.runtime_contracts,
                "--verified with {lvl_flag} should auto-elide runtime contracts"
            );
        }

        // 2. --verified + -O3 + explicit --runtime-contracts keeps runtime contracts enabled
        let args = to_strings(&["-O3", "--runtime-contracts"]);
        let mut ov = OptOverrides::default();
        let mut i = 0;
        while i < args.len() {
            assert!(ov.try_parse_arg(&args, &mut i, true).unwrap());
        }
        let opts = ov.to_codegen_options(
            OptLevel::O2,
            TargetSpec::from_arch(demantoid_codegen_llvm::TargetArch::X86_64),
            true,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        assert!(opts.runtime_contracts);

        // 3. --verified + -O0 keeps runtime contracts enabled for debugging unless overridden
        let args = to_strings(&["-O0"]);
        let mut ov = OptOverrides::default();
        let mut i = 0;
        assert!(ov.try_parse_arg(&args, &mut i, true).unwrap());
        let opts = ov.to_codegen_options(
            OptLevel::O2,
            TargetSpec::from_arch(demantoid_codegen_llvm::TargetArch::X86_64),
            true,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        assert!(opts.runtime_contracts);

        // 4. explicit --no-runtime-contracts works even without --verified
        let args = to_strings(&["-O2", "--no-runtime-contracts"]);
        let mut ov = OptOverrides::default();
        let mut i = 0;
        while i < args.len() {
            assert!(ov.try_parse_arg(&args, &mut i, true).unwrap());
        }
        let opts = ov.to_codegen_options(
            OptLevel::O2,
            TargetSpec::from_arch(demantoid_codegen_llvm::TargetArch::X86_64),
            false,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        assert!(!opts.runtime_contracts);
    }

    #[test]
    fn parse_target_and_os_flag_combinations() {
        let args = to_strings(&["--target", "arm64", "--os", "macos"]);
        let mut spec = TargetSpec::host();
        let mut os_ov = None;
        let mut i = 0;
        while i < args.len() {
            assert!(try_parse_target_arg(&args, &mut i, &mut spec, &mut os_ov).unwrap());
        }
        let resolved = resolve_target_spec(spec, os_ov);
        assert_eq!(resolved.triple(), "aarch64-apple-darwin");
        assert_eq!(resolved.os, TargetOs::Macos);

        let args2 = to_strings(&["--target=x86_64-pc-windows-gnu"]);
        let mut spec2 = TargetSpec::host();
        let mut os_ov2 = None;
        let mut j = 0;
        assert!(try_parse_target_arg(&args2, &mut j, &mut spec2, &mut os_ov2).unwrap());
        let resolved2 = resolve_target_spec(spec2, os_ov2);
        assert_eq!(resolved2.triple(), "x86_64-pc-windows-gnu");
        assert_eq!(resolved2.os, TargetOs::Windows);

        let bad = to_strings(&["--os", "solaris"]);
        let mut k = 0;
        assert!(try_parse_target_arg(&bad, &mut k, &mut spec2, &mut os_ov2).is_err());
    }

    #[test]
    fn fmt_preserves_multiline_strings_verbatim() {
        let src = "module M\ndef f -> String\n  s = \"line1\n    indented if end\nline3\"\n  r = r#\"\n      raw end\n\"#\n  s\nend\n";
        let out = format_demantoid(src);
        assert!(
            out.contains("\"line1\n    indented if end\nline3\""),
            "multiline double-quoted string was corrupted:\n{out}"
        );
        assert!(
            out.contains("r#\"\n      raw end\n\"#"),
            "multiline raw string was corrupted:\n{out}"
        );
        assert!(out.ends_with("  s\nend\n"), "indent drifted after multiline strings:\n{out}");
    }

    #[test]
    fn parse_pgo_bolt_and_rt_lto_flags() {
        // --pgo-gen + --emit-relocs + --rt-lto
        let args = to_strings(&["-O3", "--pgo-gen", "--emit-relocs", "--rt-lto"]);
        let mut ov = OptOverrides::default();
        let mut i = 0;
        while i < args.len() {
            assert!(ov.try_parse_arg(&args, &mut i, true).unwrap());
        }
        let p = ov.to_pipeline_options();
        assert_eq!(p.pgo_mode, PgoMode::Generate);
        assert!(p.emit_relocs);
        assert!(p.rt_bitcode_lto);

        // --pgo-use=<path>
        let args_use = to_strings(&["--pgo-use=bench.profdata", "--emit-relocs"]);
        let mut ov_use = OptOverrides::default();
        let mut j = 0;
        while j < args_use.len() {
            assert!(ov_use.try_parse_arg(&args_use, &mut j, true).unwrap());
        }
        let p_use = ov_use.to_pipeline_options();
        assert_eq!(p_use.pgo_mode, PgoMode::Use(PathBuf::from("bench.profdata")));
        assert!(p_use.emit_relocs);

        // --pgo-use <path> (space-separated)
        let args_use2 = to_strings(&["--pgo-use", "raw.profraw"]);
        let mut ov_use2 = OptOverrides::default();
        let mut k = 0;
        while k < args_use2.len() {
            assert!(ov_use2.try_parse_arg(&args_use2, &mut k, true).unwrap());
        }
        assert_eq!(
            ov_use2.to_pipeline_options().pgo_mode,
            PgoMode::Use(PathBuf::from("raw.profraw"))
        );

        // Combining --pgo-gen and --pgo-use must be rejected
        let conflict = to_strings(&["--pgo-gen", "--pgo-use=a.profdata"]);
        let mut ov_conflict = OptOverrides::default();
        let mut m = 0;
        assert!(ov_conflict.try_parse_arg(&conflict, &mut m, true).unwrap());
        assert!(ov_conflict.try_parse_arg(&conflict, &mut m, true).is_err());
    }
}
