use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use demantoid_codegen_llvm::{compile_to_native_full, EmitTargets, OptLevel, TargetSpec};
use demantoid_typeck::load_and_check_with_cfg;
use demantoid_verify::{verify_program, VerifyOptions};

use crate::args::{parse_flag_value, OptOverrides};
use crate::manifest::discover_manifest;
use crate::util::{cli_error, make_unique_temp_bin, render_errors, CliTempFile};

// ============================================================================
// `dm test [path]` — Parallel Native Test Runner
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
    let mut link_libs: Vec<String> = Vec::new();
    let mut link_dirs: Vec<String> = Vec::new();
    let mut c_sources: Vec<PathBuf> = Vec::new();
    let mut verified_gate = false;
    let mut ffi_debug = false;
    let mut update_snapshots = false;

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
        match cur {
            "--verified" => {
                verified_gate = true;
                i += 1;
            }
            "--ffi-debug" => {
                ffi_debug = true;
                i += 1;
            }
            "--update-snapshots" => {
                update_snapshots = true;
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
                if target.is_some() {
                    eprintln!("error: `dm test` accepts only one target path (unexpected `{other}`)");
                    return ExitCode::FAILURE;
                }
                target = Some(PathBuf::from(other));
                i += 1;
            }
            other => {
                eprintln!("error: unknown option `{other}`");
                return ExitCode::FAILURE;
            }
        }
    }

    let target = target.unwrap_or_else(|| PathBuf::from("."));

    // Inherit link settings from optional `demantoid.toml` if present
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Some(m) = discover_manifest(&target).or_else(|| discover_manifest(&cwd)) {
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
    }

    let mut test_files = Vec::new();
    discover_test_files(&target, &mut test_files);
    test_files.sort();
    test_files.dedup();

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
    let host_target = TargetSpec::host();
    let cfg = host_target.cfg_context(false).with_test(true);
    let opts = opt_overrides.to_codegen_options(
        OptLevel::O1,
        host_target,
        verified_gate,
        link_libs,
        link_dirs,
        c_sources,
    );

    let next_idx = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(8)
        .min(test_files.len().max(1));

    struct TestOutcome {
        idx: usize,
        passed: bool,
        status_line: String,
        stdout: String,
        stderr: String,
        opt_report: Option<String>,
        diags: Vec<(String, Vec<demantoid_ast::Diagnostic>)>,
    }

    let results: Mutex<Vec<TestOutcome>> = Mutex::new(Vec::with_capacity(test_files.len()));
    let filter_ref = filter.as_deref();
    let files_ref = &test_files;
    let cfg_ref = &cfg;
    let opts_ref = &opts;
    let next_ref = &next_idx;
    let results_ref = &results;

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(move || loop {
                let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                if idx >= files_ref.len() {
                    break;
                }
                let path = &files_ref[idx];
                let start = Instant::now();
                let path_str = path.to_string_lossy().to_string();

                let checked = match load_and_check_with_cfg(path, std_root, cfg_ref) {
                    Ok(c) => c,
                    Err(diags) => {
                        results_ref.lock().unwrap().push(TestOutcome {
                            idx,
                            passed: false,
                            status_line: format!("test {} ... FAILED (typecheck)", path.display()),
                            stdout: String::new(),
                            stderr: String::new(),
                            opt_report: None,
                            diags: vec![(path_str, diags)],
                        });
                        continue;
                    }
                };

                if verified_gate {
                    if let Err(diags) = verify_program(&checked, &VerifyOptions::default()) {
                        results_ref.lock().unwrap().push(TestOutcome {
                            idx,
                            passed: false,
                            status_line: format!("test {} ... FAILED (verify)", path.display()),
                            stdout: String::new(),
                            stderr: String::new(),
                            opt_report: None,
                            diags: vec![(path_str, diags)],
                        });
                        continue;
                    }
                }

                let tmp_guard = CliTempFile(make_unique_temp_bin(&format!("dm_test_{idx}")));
                let tmp_bin = tmp_guard.0.clone();
                let emit = EmitTargets {
                    output_path: &tmp_bin,
                    emit_llvm: None,
                    emit_llvm_unopt: None,
                    emit_bc: None,
                    emit_asm: None,
                };

                let opt_report = match compile_to_native_full(&checked, opts_ref, rt, &emit) {
                    Ok(stats) => {
                        if opts_ref.emit_opt_report {
                            Some(stats.format_report(&opts_ref.to_opt_config()))
                        } else {
                            None
                        }
                    }
                    Err(diags) => {
                        results_ref.lock().unwrap().push(TestOutcome {
                            idx,
                            passed: false,
                            status_line: format!("test {} ... FAILED (codegen)", path.display()),
                            stdout: String::new(),
                            stderr: String::new(),
                            opt_report: None,
                            diags: vec![(path_str, diags)],
                        });
                        continue;
                    }
                };

                let mut run_cmd = Command::new(&tmp_bin);
                if std::env::var_os("DM_BACKTRACE").is_none() {
                    run_cmd.env("DM_BACKTRACE", "1");
                }
                if ffi_debug {
                    run_cmd.env("DM_ALLOC_DEBUG", "1");
                }
                if update_snapshots {
                    run_cmd.env("DM_UPDATE_SNAPSHOTS", "1");
                }
                if let Some(flt) = filter_ref {
                    run_cmd.env("DM_TEST_FILTER", flt);
                }
                let output = run_cmd.output();
                drop(tmp_guard);
                let elapsed_ms = start.elapsed().as_millis();

                let outcome = match output {
                    Ok(out) if out.status.success() => TestOutcome {
                        idx,
                        passed: true,
                        status_line: format!("test {} ... ok ({elapsed_ms}ms)", path.display()),
                        stdout: String::new(),
                        stderr: String::new(),
                        opt_report,
                        diags: Vec::new(),
                    },
                    Ok(out) => TestOutcome {
                        idx,
                        passed: false,
                        status_line: format!(
                            "test {} ... FAILED (exit {}, {elapsed_ms}ms)",
                            path.display(),
                            out.status.code().unwrap_or(1)
                        ),
                        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                        opt_report,
                        diags: Vec::new(),
                    },
                    Err(e) => TestOutcome {
                        idx,
                        passed: false,
                        status_line: format!("test {} ... FAILED ({e})", path.display()),
                        stdout: String::new(),
                        stderr: String::new(),
                        opt_report,
                        diags: Vec::new(),
                    },
                };
                results_ref.lock().unwrap().push(outcome);
            });
        }
    });

    let mut outcomes = results.into_inner().unwrap();
    outcomes.sort_by_key(|o| o.idx);

    let mut passed = 0usize;
    let mut failed = 0usize;
    for o in outcomes {
        if let Some(rep) = o.opt_report {
            print!("{rep}");
        }
        println!("{}", o.status_line);
        for (p, diags) in &o.diags {
            render_errors(p, diags);
        }
        if !o.stdout.trim().is_empty() {
            println!("--- stdout ---\n{}", o.stdout.trim_end());
        }
        if !o.stderr.trim().is_empty() {
            eprintln!("--- stderr ---\n{}", o.stderr.trim_end());
        }
        if o.passed {
            passed += 1;
        } else {
            failed += 1;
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
