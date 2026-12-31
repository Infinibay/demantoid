use std::path::{Path, PathBuf};
use std::process::ExitCode;

use demantoid_ast::dm_meta::{
    DM_CAP_ENV, DM_CAP_FFI, DM_CAP_FS, DM_CAP_GPU, DM_CAP_NET, DM_CAP_PROC, DM_CAP_UNSAFE,
};
use demantoid_codegen_llvm::pipeline;
use demantoid_codegen_llvm::{compile_to_native_full, OptLevel, TargetOs, TargetSpec};
use demantoid_typeck::load_and_check_with_cfg;
use demantoid_verify::{audit_program, verify_program, Capability, VerifyOptions};

use crate::args::{resolve_target_spec, try_parse_bench_flag, try_parse_target_arg, OptOverrides};
use crate::cache::{
    compute_artifact_key, copy_cached_binary_to, get_verified_cached_binary, resolve_cache_dir,
    store_cached_binary, BuildKeyInput,
};
use crate::manifest::{discover_manifest, ensure_git_deps};
use crate::util::{cli_error, render_errors};

pub(crate) fn cmd_build(args: &[String], std_root: Option<&Path>, rt_path: Option<&Path>) -> ExitCode {
    let mut file: Option<String> = None;
    let mut output: Option<PathBuf> = None;
    let mut target_spec = TargetSpec::host();
    let mut os_override: Option<TargetOs> = None;
    let mut cfg_test = false;
    let mut cfg_bench = false;
    let mut cfg_bench_name: Option<String> = None;
    let mut verified_gate = false;
    let mut freestanding_flag = false;
    let mut shared_flag = false;
    let mut dm_abi_flag = false;
    let mut emit_dmh: Option<PathBuf> = None;
    let mut linker_script: Option<PathBuf> = None;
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
            "--freestanding" => {
                freestanding_flag = true;
                i += 1;
            }
            "--shared" => {
                shared_flag = true;
                i += 1;
            }
            "--dm-abi" => {
                dm_abi_flag = true;
                shared_flag = true;
                i += 1;
            }
            "--emit-dmh" if i + 1 < args.len() => {
                emit_dmh = Some(PathBuf::from(&args[i + 1]));
                dm_abi_flag = true;
                shared_flag = true;
                i += 2;
            }
            "--emit-dmh" => {
                eprintln!("error: option `--emit-dmh` requires a `.dmh` output path");
                return ExitCode::FAILURE;
            }
            "--linker-script" | "-T" if i + 1 < args.len() => {
                linker_script = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--linker-script" | "-T" => {
                eprintln!("error: option `{}` requires a linker script path", args[i]);
                return ExitCode::FAILURE;
            }
            "--test" => {
                cfg_test = true;
                i += 1;
            }
            other if other == "--bench" || other.starts_with("--bench=") => {
                if let Err(msg) =
                    try_parse_bench_flag(other, &mut cfg_bench, &mut cfg_bench_name)
                {
                    eprintln!("error: {msg}");
                    return ExitCode::FAILURE;
                }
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

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let manifest = file
        .as_deref()
        .and_then(|p| discover_manifest(Path::new(p)))
        .or_else(|| discover_manifest(&cwd));

    let path = if let Some(p) = file {
        p
    } else if let Some(ref m) = manifest {
        let entry = m.resolved_entry();
        if !entry.is_file() {
            cli_error(
                "C0002",
                &format!("manifest entry file `{}` does not exist", entry.display()),
                Some("create `src/main.dm`, set `entry = \"...\"` under `[package]` in `demantoid.toml`, or pass a `.dm` file explicitly"),
            );
            return ExitCode::FAILURE;
        }
        entry.to_string_lossy().into_owned()
    } else {
        cli_error(
            "C0002",
            "`dm build` requires a `.dm` file (or a `demantoid.toml` project manifest)",
            Some("usage: `dm build <file.dm> [-o <out>] [-O0..-O3] [--verified] [-l <lib>]`"),
        );
        return ExitCode::FAILURE;
    };
    if let Some(ref m) = manifest {
        if !m.git_deps.is_empty() {
            if let Err(e) = ensure_git_deps(m, false) {
                cli_error("C0002", &format!("failed to resolve git dependencies: {e}"), None);
                return ExitCode::FAILURE;
            }
        }
        for lib in &m.link_libs {
            if !link_libs.contains(lib) {
                link_libs.push(lib.clone());
            }
        }
        for dir in &m.link_dirs {
            if !link_dirs.contains(dir) {
                link_dirs.push(dir.clone());
            }
        }
        for csrc in m.resolved_c_sources() {
            if !c_sources.contains(&csrc) {
                c_sources.push(csrc);
            }
        }
        if m.verify_gate {
            verified_gate = true;
        }
    }
    let target = resolve_target_spec(target_spec, os_override);
    let cache_dir = resolve_cache_dir(manifest.as_ref());
    let use_cache = !opt_overrides.no_cache;
    let is_shared = shared_flag
        || output.as_ref().is_some_and(|p| {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            name.ends_with(".so")
                || name.contains(".so.")
                || name.ends_with(".dylib")
                || name.ends_with(".dll")
        });

    // Ultra-fast Level-1 whole-binary cache check BEFORE parsing/typechecking when unchanged
    // (100% sound: artifacts are only cached after typecheck + codegen + link succeed, and the
    // key hashes root source + all transitive local & std imports + dm binary + LLVM + runtime + all flags).
    if use_cache
        && !verified_gate
        && !freestanding_flag
        && !target.is_bare_metal()
        && !opt_overrides.to_codegen_options(OptLevel::O2, target, false, Vec::new(), Vec::new(), Vec::new()).emit_opt_report
        && opt_overrides.emit_asm.is_none()
        && rt_path.is_some()
    {
        let prelim_opts = {
            let mut o = opt_overrides.to_codegen_options(
                OptLevel::O2,
                target,
                verified_gate,
                link_libs.clone(),
                link_dirs.clone(),
                c_sources.clone(),
            );
            o.freestanding = false;
            o.shared = is_shared;
            o.linker_script = linker_script.clone();
            o.source_file = Some(PathBuf::from(&path));
            o
        };
        let prelim_pipe = opt_overrides.to_pipeline_options();
        let prelim_out = output.clone().unwrap_or_else(|| {
            let stem = Path::new(&path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("a.out");
            if is_shared {
                match target.os {
                    TargetOs::Windows => PathBuf::from(format!("{stem}.dll")),
                    TargetOs::Macos => PathBuf::from(format!("lib{stem}.dylib")),
                    _ => PathBuf::from(format!("lib{stem}.so")),
                }
            } else if target.supports_native_host_link() {
                if target.os == TargetOs::Windows {
                    PathBuf::from(format!("{stem}.exe"))
                } else {
                    PathBuf::from(stem)
                }
            } else {
                PathBuf::from(format!("{stem}.o"))
            }
        });
        let prelim_emit = opt_overrides.emit_targets(&prelim_out);
        let can_fast_hit = prelim_emit.emit_llvm.is_none()
            && prelim_emit.emit_llvm_unopt.is_none()
            && prelim_emit.emit_bc.is_none()
            && prelim_emit.emit_asm.is_none()
            && !dm_abi_flag
            && emit_dmh.is_none()
            && prelim_pipe.pgo_mode == demantoid_codegen_llvm::pipeline::PgoMode::None
            && !prelim_pipe.rt_bitcode_lto;
        if can_fast_hit {
            if let Some(rt) = rt_path {
                if let Some(key) = compute_artifact_key(&BuildKeyInput {
                    source_path: Path::new(&path),
                    opts: &prelim_opts,
                    verified_gate,
                    cfg_test,
                    cfg_bench,
                    cfg_bench_name: cfg_bench_name.as_deref(),
                    rt_path: rt,
                    std_root,
                }) {
                    if let Some(cached) = get_verified_cached_binary(&cache_dir, &key) {
                        if copy_cached_binary_to(&cached, &prelim_out).is_ok() {
                            println!(
                                "BUILT {} -> {} (target={}, opt={}, lto={}, cached)",
                                path,
                                prelim_out.display(),
                                target.triple(),
                                prelim_opts.opt_level.as_flag(),
                                prelim_opts.lto.as_str(),
                            );
                            return ExitCode::SUCCESS;
                        }
                    }
                }
            }
        }
    }

    let cfg = target
        .cfg_context(false)
        .with_freestanding(freestanding_flag || target.is_bare_metal())
        .with_test(cfg_test)
        .with_bench(cfg_bench)
        .with_bench_name(cfg_bench_name);

    let checked = match load_and_check_with_cfg(Path::new(&path), std_root, &cfg) {
        Ok(c) => c,
        Err(diags) => {
            render_errors(&path, &diags);
            return ExitCode::FAILURE;
        }
    };

    let is_freestanding = freestanding_flag || target.is_bare_metal() || checked.freestanding;
    let empty_rt = PathBuf::new();
    let rt: &Path = if is_freestanding {
        rt_path.unwrap_or(&empty_rt)
    } else if let Some(p) = rt_path {
        p
    } else {
        cli_error(
            "C0004",
            "cannot locate or build Rust runtime `libdemantoid_rt.a`",
            Some("build the runtime with `cargo build -p demantoid-rt --release` or run `dm` from the Demantoid workspace root"),
        );
        return ExitCode::FAILURE;
    };

    // Iron Rule: if `--verified`, the native verifier MUST prove all obligations before emitting a binary!
    if verified_gate {
        let v_opts = VerifyOptions {
            cache_dir: if use_cache { Some(cache_dir.clone()) } else { None },
            ..VerifyOptions::default()
        };
        match verify_program(&checked, &v_opts) {
            Ok(outcome) => {
                println!(
                    "VERIFIED {path} ({}/{} theorems proved by native Demantoid verifier)",
                    outcome.theorems_proved, outcome.theorems_generated
                );
            }
            Err(diags) => {
                let count = diags.len();
                render_errors(&path, &diags);
                eprintln!(
                    "BUILD ABORTED (--verified gate rejected {count} unproved obligation(s))"
                );
                eprintln!(
                    "  = help: run `dm verify {path}` to inspect counterexamples and refine `requires`/`ensures`/`invariant` contracts"
                );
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
        if is_shared {
            match target.os {
                TargetOs::Windows => PathBuf::from(format!("{stem}.dll")),
                TargetOs::Macos => PathBuf::from(format!("lib{stem}.dylib")),
                _ => PathBuf::from(format!("lib{stem}.so")),
            }
        } else if is_freestanding {
            if linker_script.is_some() {
                PathBuf::from(format!("{stem}.elf"))
            } else {
                PathBuf::from(format!("{stem}.o"))
            }
        } else if target.supports_native_host_link() {
            if target.os == TargetOs::Windows {
                PathBuf::from(format!("{stem}.exe"))
            } else {
                PathBuf::from(stem)
            }
        } else {
            PathBuf::from(format!("{stem}.o"))
        }
    });

    let mut opts = opt_overrides.to_codegen_options(
        OptLevel::O2,
        target,
        verified_gate,
        link_libs,
        link_dirs,
        c_sources,
    );
    opts.freestanding = is_freestanding;
    opts.shared = is_shared;
    opts.dm_abi = dm_abi_flag;
    opts.emit_dmh = emit_dmh.or_else(|| {
        if dm_abi_flag {
            let stem = Path::new(&path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("module");
            let dir = out_path.parent().unwrap_or_else(|| Path::new("."));
            Some(dir.join(format!("{stem}.dmh")))
        } else {
            None
        }
    });
    if dm_abi_flag || is_shared {
        let audit_rep = audit_program(&checked);
        opts.dm_meta_specs_hash = audit_rep.specs_hash;
        opts.dm_meta_verified_all = verified_gate;
        let mut cap_mask = 0u64;
        for mc in &audit_rep.module_capabilities {
            for cap in &mc.capabilities {
                cap_mask |= match cap {
                    Capability::Fs => DM_CAP_FS,
                    Capability::Net => DM_CAP_NET,
                    Capability::Process => DM_CAP_PROC,
                    Capability::Env => DM_CAP_ENV,
                    Capability::Ffi => DM_CAP_FFI,
                    Capability::Unsafe => DM_CAP_UNSAFE,
                    Capability::Gpu => DM_CAP_GPU,
                };
            }
        }
        opts.dm_meta_capabilities = cap_mask;
    }
    opts.linker_script = linker_script;
    opts.source_file = Some(PathBuf::from(&path));
    let emit = opt_overrides.emit_targets(&out_path);
    let mut pipeline_opts = opt_overrides.to_pipeline_options();
    if use_cache && pipeline_opts.cache_dir.is_none() {
        pipeline_opts.cache_dir = Some(cache_dir.clone());
    }

    // Level-1 whole-binary cache fast path for unchanged builds (when no IR/asm/PGO/report dump requested)
    let can_use_bin_cache = use_cache
        && !opts.emit_opt_report
        && !opts.dm_abi
        && opts.emit_dmh.is_none()
        && emit.emit_llvm.is_none()
        && emit.emit_llvm_unopt.is_none()
        && emit.emit_bc.is_none()
        && emit.emit_asm.is_none()
        && pipeline_opts.pgo_mode == demantoid_codegen_llvm::pipeline::PgoMode::None
        && !pipeline_opts.rt_bitcode_lto;

    let artifact_key = if can_use_bin_cache {
        compute_artifact_key(&BuildKeyInput {
            source_path: Path::new(&path),
            opts: &opts,
            verified_gate,
            cfg_test,
            cfg_bench,
            cfg_bench_name: checked.cfg.bench_name.as_deref(),
            rt_path: rt,
            std_root,
        })
    } else {
        None
    };

    if let Some(ref key) = artifact_key {
        if let Some(cached) = get_verified_cached_binary(&cache_dir, key) {
            if copy_cached_binary_to(&cached, &out_path).is_ok() {
                println!(
                    "BUILT {} -> {} (target={}, opt={}, lto={}, cached)",
                    path,
                    out_path.display(),
                    target.triple(),
                    opts.opt_level.as_flag(),
                    opts.lto.as_str(),
                );
                return ExitCode::SUCCESS;
            }
        }
    }

    match pipeline::with_pipeline_options(pipeline_opts, || {
        compile_to_native_full(&checked, &opts, rt, &emit)
    }) {
        Ok(stats) => {
            if let Some(ref key) = artifact_key {
                store_cached_binary(&cache_dir, key, &out_path);
            }
            let inc_note = if stats.cgu_total > 0 && (opt_overrides.cache_stats || stats.cgu_cached > 0) {
                format!(
                    ", incremental={}/{} cached",
                    stats.cgu_cached, stats.cgu_total
                )
            } else {
                String::new()
            };
            println!(
                "BUILT {} -> {} (target={}, opt={}, lto={}{})",
                path,
                out_path.display(),
                target.triple(),
                opts.opt_level.as_flag(),
                opts.lto.as_str(),
                inc_note,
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
