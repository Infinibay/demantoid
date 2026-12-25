use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

use demantoid_codegen_llvm::{
    compile_to_native_full, EmitTargets, OptLevel, TargetSpec,
};
use demantoid_typeck::load_and_check_with_cfg;

use crate::args::{parse_flag_value, OptOverrides};
use crate::util::{cli_error, make_unique_temp_bin, render_errors, CliTempFile};

// ============================================================================
// `dm test [path]` — Native Test Runner
// ============================================================================

pub(crate) fn cmd_test(args: &[String], std_root: Option<&Path>, rt_path: Option<&Path>) -> ExitCode {
    let Some(rt) = rt_path else {
        cli_error(
            "C0004",
            "cannot locate or build Rust runtime `libdemantoid_rt.a`",
            Some("build the runtime with `cargo build -p demantoid-rt --release` or run `dm` from the Demantoid workspace root"),
        );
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
        cli_error(
            "C0008",
            &format!(
                "no `*_test.dm` or `*_spec.dm` files found under `{}`{}",
                target.display(),
                filter
                    .as_deref()
                    .map(|f| format!(" matching filter `{f}`"))
                    .unwrap_or_default()
            ),
            Some("name test files `*_test.dm` or `*_spec.dm` (e.g. `tests/math_test.dm`), or pass a `.dm` file path directly"),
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
    let specs_subdir = path.join("specs");
    let has_test_dir = tests_subdir.is_dir() || spec_subdir.is_dir() || specs_subdir.is_dir();
    if tests_subdir.is_dir() {
        walk_test_dir(&tests_subdir, out);
    }
    if spec_subdir.is_dir() {
        walk_test_dir(&spec_subdir, out);
    }
    if specs_subdir.is_dir() {
        walk_test_dir(&specs_subdir, out);
    }
    // Also check direct `*_test.dm` / `*_spec.dm` files in `path` (or recursively if no `tests/`/`spec/`/`specs/` subdir)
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
