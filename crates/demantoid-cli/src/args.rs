use std::path::{Path, PathBuf};

use demantoid_codegen_llvm::pipeline::{PgoMode, PipelineOptions};
use demantoid_codegen_llvm::{
    AllocProfile, CodegenOptions, ContractMode, EmitTargets, LtoMode, OptLevel, TargetOs,
    TargetSpec,
};

pub(crate) fn try_parse_bench_flag(
    arg: &str,
    cfg_bench: &mut bool,
    cfg_bench_name: &mut Option<String>,
) -> Result<bool, String> {
    if arg == "--bench" {
        *cfg_bench = true;
        return Ok(true);
    }
    if let Some(val) = arg.strip_prefix("--bench=") {
        let trimmed = val.trim();
        if trimmed.is_empty() {
            return Err("option `--bench=<name>` requires a non-empty benchmark name".to_string());
        }
        *cfg_bench = true;
        *cfg_bench_name = Some(trimmed.to_string());
        return Ok(true);
    }
    Ok(false)
}

pub(crate) fn try_parse_target_arg(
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

pub(crate) fn resolve_target_spec(spec: TargetSpec, os_override: Option<TargetOs>) -> TargetSpec {
    match os_override {
        Some(os) => spec.with_os(os),
        None => spec,
    }
}

pub(crate) fn parse_flag_value<'a>(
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
pub(crate) struct OptOverrides {
    opt_level: Option<OptLevel>,
    cpu: Option<String>,
    features: Vec<String>,
    lto: Option<LtoMode>,
    fast_math: Option<bool>,
    auto_parallel: Option<bool>,
    parallel_threshold: Option<i64>,
    runtime_contracts: Option<bool>,
    retain_guards: bool,
    contract_mode: Option<ContractMode>,
    alloc_profile: Option<AllocProfile>,
    emit_opt_report: bool,
    emit_llvm: Option<PathBuf>,
    emit_llvm_unopt: Option<PathBuf>,
    emit_bc: Option<PathBuf>,
    pub(crate) emit_asm: Option<PathBuf>,
    pgo_gen: bool,
    pgo_use: Option<PathBuf>,
    emit_relocs: bool,
    rt_lto: bool,
    debug_info: Option<bool>,
    pub(crate) no_cache: bool,
    pub(crate) cache_stats: bool,
}

impl OptOverrides {
    pub(crate) fn try_parse_arg(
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
            "-g" | "--debug" => {
                self.debug_info = Some(true);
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
                self.contract_mode = Some(ContractMode::Always);
                *i += 1;
                return Ok(true);
            }
            "--retain-guards" | "--no-assume" => {
                self.retain_guards = true;
                self.runtime_contracts = Some(true);
                *i += 1;
                return Ok(true);
            }
            "--no-runtime-contracts" => {
                self.runtime_contracts = Some(false);
                self.contract_mode = Some(ContractMode::Off);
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
            "--no-cache" => {
                self.no_cache = true;
                *i += 1;
                return Ok(true);
            }
            "--cache-stats" => {
                self.cache_stats = true;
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

        if let Some(val) = parse_flag_value(args, i, "--contracts")? {
            match val {
                "always" => {
                    self.runtime_contracts = Some(true);
                    self.contract_mode = Some(ContractMode::Always);
                }
                "off" => {
                    self.runtime_contracts = Some(false);
                    self.contract_mode = Some(ContractMode::Off);
                }
                "debug" => {
                    self.runtime_contracts = None;
                    self.contract_mode = Some(ContractMode::Debug);
                }
                _ => {
                    return Err(format!(
                        "unsupported `--contracts` mode `{val}` (use always, debug, off)"
                    ));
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

        if let Some(val) = parse_flag_value(args, i, "--alloc-profile")? {
            let Some(profile) = AllocProfile::from_str(val) else {
                return Err(format!(
                    "unsupported `--alloc-profile` value `{val}` (use balanced, low-footprint, throughput, realtime)"
                ));
            };
            self.alloc_profile = Some(profile);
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

    pub(crate) fn to_codegen_options(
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
        if let Some(cm) = self.contract_mode {
            opts.contract_mode = cm;
        }
        opts.retain_guards = self.retain_guards;
        opts.runtime_contracts = if self.retain_guards {
            true
        } else if self.contract_mode == Some(ContractMode::Debug) {
            level == OptLevel::O0
        } else {
            self.runtime_contracts
                .unwrap_or(!(verified_gate && level.llvm_numeric() >= 2))
        };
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
        if let Some(ap) = self.alloc_profile {
            opts.alloc_profile = ap;
        }
        if let Some(di) = self.debug_info {
            opts.debug_info = di;
        }
        opts.emit_opt_report = self.emit_opt_report;
        opts.link_libs = link_libs;
        opts.link_dirs = link_dirs;
        opts.c_sources = c_sources;
        opts
    }

    pub(crate) fn emit_targets<'a>(&'a self, output_path: &'a Path) -> EmitTargets<'a> {
        EmitTargets {
            output_path,
            emit_llvm: self.emit_llvm.as_deref(),
            emit_llvm_unopt: self.emit_llvm_unopt.as_deref(),
            emit_bc: self.emit_bc.as_deref(),
            emit_asm: self.emit_asm.as_deref(),
        }
    }

    pub(crate) fn to_pipeline_options(&self) -> PipelineOptions {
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
            cache_dir: env_opts.cache_dir,
            disable_cache: self.no_cache || env_opts.disable_cache,
        }
    }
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
