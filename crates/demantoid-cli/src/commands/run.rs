use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use demantoid_codegen_llvm::pipeline;
use demantoid_codegen_llvm::{compile_to_native_full, OptLevel, TargetSpec};
use demantoid_typeck::load_and_check_with_cfg;
use demantoid_verify::{verify_program, VerifyOptions};

use crate::args::{try_parse_bench_flag, OptOverrides};
use crate::cache::{
    compute_artifact_key, get_verified_cached_binary, resolve_cache_dir, store_cached_binary,
    BuildKeyInput,
};
use crate::manifest::{discover_manifest, ensure_git_deps};
use crate::util::{cli_error, make_unique_temp_bin, nonzero_exit_code, render_errors, CliTempFile};

pub(crate) fn cmd_run(args: &[String], std_root: Option<&Path>, rt_path: Option<&Path>) -> ExitCode {
    let mut file: Option<String> = None;
    let mut verified_gate = false;
    let mut cfg_test = false;
    let mut cfg_bench = false;
    let mut cfg_bench_name: Option<String> = None;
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
            other if other == "--bench" || other.starts_with("--bench=") => {
                if let Err(msg) =
                    try_parse_bench_flag(other, &mut cfg_bench, &mut cfg_bench_name)
                {
                    eprintln!("error: {msg}");
                    return ExitCode::FAILURE;
                }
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
            "`dm run` requires a `.dm` file (or a `demantoid.toml` project manifest)",
            Some("usage: `dm run <file.dm> [--verified] [-l <lib>] [-- <program args>...]`"),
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
    let Some(rt) = rt_path else {
        cli_error(
            "C0004",
            "cannot locate or build Rust runtime `libdemantoid_rt.a`",
            Some("build the runtime with `cargo build -p demantoid-rt --release` or run `dm` from the Demantoid workspace root"),
        );
        return ExitCode::FAILURE;
    };

    let host_target = TargetSpec::host();
    let cache_dir = resolve_cache_dir(manifest.as_ref());
    let use_cache = !opt_overrides.no_cache;
    let mut opts = opt_overrides.to_codegen_options(
        OptLevel::O1,
        host_target,
        verified_gate,
        link_libs,
        link_dirs,
        c_sources,
    );
    opts.source_file = Some(PathBuf::from(&path));

    // Ultra-fast Level-1 whole-binary cache check BEFORE parsing/typechecking when unchanged
    let can_use_cache = use_cache
        && !opts.emit_opt_report
        && opt_overrides.emit_asm.is_none();
    let cache_key = if can_use_cache {
        compute_artifact_key(&BuildKeyInput {
            source_path: Path::new(&path),
            opts: &opts,
            verified_gate,
            cfg_test,
            cfg_bench,
            cfg_bench_name: cfg_bench_name.as_deref(),
            rt_path: rt,
            std_root,
        })
    } else {
        None
    };

    if let Some(ref key) = cache_key {
        if let Some(cached) = get_verified_cached_binary(&cache_dir, key) {
            return match Command::new(&cached).args(&pass_args).status() {
                Ok(st) if st.success() => ExitCode::SUCCESS,
                Ok(st) => nonzero_exit_code(st.code()),
                Err(e) => {
                    eprintln!("error: failed to run cached binary: {e}");
                    ExitCode::FAILURE
                }
            };
        }
    }

    let checked = match load_and_check_with_cfg(
        Path::new(&path),
        std_root,
        &host_target
            .cfg_context(false)
            .with_test(cfg_test)
            .with_bench(cfg_bench)
            .with_bench_name(cfg_bench_name),
    ) {
        Ok(c) => c,
        Err(diags) => {
            render_errors(&path, &diags);
            return ExitCode::FAILURE;
        }
    };

    if verified_gate {
        let v_opts = VerifyOptions {
            cache_dir: if use_cache { Some(cache_dir.clone()) } else { None },
            ..VerifyOptions::default()
        };
        if let Err(diags) = verify_program(&checked, &v_opts) {
            let count = diags.len();
            render_errors(&path, &diags);
            eprintln!(
                "RUN ABORTED (--verified gate rejected {count} unproved obligation(s))"
            );
            eprintln!(
                "  = help: run `dm verify {path}` to inspect counterexamples, or omit `--verified` to run with runtime contract checks"
            );
            return ExitCode::FAILURE;
        }
    }

    let tmp_guard = CliTempFile(make_unique_temp_bin("dm_run"));
    let tmp_bin = tmp_guard.0.clone();
    let emit = opt_overrides.emit_targets(&tmp_bin);
    let mut pipeline_opts = opt_overrides.to_pipeline_options();
    if use_cache && pipeline_opts.cache_dir.is_none() {
        pipeline_opts.cache_dir = Some(cache_dir.clone());
    }

    let stats = match pipeline::with_pipeline_options(pipeline_opts, || {
        compile_to_native_full(&checked, &opts, rt, &emit)
    }) {
        Ok(s) => s,
        Err(diags) => {
            render_errors(&path, &diags);
            return ExitCode::FAILURE;
        }
    };
    if let Some(ref key) = cache_key {
        store_cached_binary(&cache_dir, key, &tmp_bin);
    }
    if opt_overrides.cache_stats && stats.cgu_total > 0 {
        eprintln!(
            "[cache] incremental: {}/{} fragments cached, {} compiled ({}ms)",
            stats.cgu_cached, stats.cgu_total, stats.cgu_compiled, stats.llvm_opt_ms
        );
    }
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
