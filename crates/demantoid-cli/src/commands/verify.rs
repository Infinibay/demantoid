use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use demantoid_codegen_llvm::{TargetOs, TargetSpec};
use demantoid_typeck::load_and_check_with_cfg;
use demantoid_verify::{audit_program, verify_program, VerifyOptions};

use crate::args::{parse_flag_value, resolve_target_spec, try_parse_bench_flag, try_parse_target_arg};
use crate::util::{cli_error, render_errors};

pub(crate) fn cmd_verify(args: &[String], std_root: Option<&Path>) -> ExitCode {
    let mut file: Option<String> = None;
    let mut emit_cert_dir: Option<PathBuf> = None;
    let mut lock_specs: Option<PathBuf> = None;
    let mut check_lock: Option<PathBuf> = None;
    let mut target_spec = TargetSpec::host();
    let mut os_override: Option<TargetOs> = None;
    let mut cfg_test = false;
    let mut cfg_bench = false;
    let mut cfg_bench_name: Option<String> = None;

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
        match try_parse_bench_flag(&args[i], &mut cfg_bench, &mut cfg_bench_name) {
            Ok(true) => {
                i += 1;
                continue;
            }
            Ok(false) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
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
        cli_error(
            "C0002",
            "`dm verify` requires a `.dm` file",
            Some("usage: `dm verify <file.dm> [--lock-specs <file>] [--check-lock <file>]`"),
        );
        return ExitCode::FAILURE;
    };

    let resolved_target = resolve_target_spec(target_spec, os_override);
    let cfg = resolved_target
        .cfg_context(false)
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

    // Check specs.lock upfront before running the native verifier so tampering is caught immediately!
    if let Some(ref lock_path) = check_lock {
        let actual_hash = audit_program(&checked).specs_hash;
        let expected = match fs::read_to_string(lock_path) {
            Ok(s) => s.trim().to_string(),
            Err(e) => {
                cli_error(
                    "C0005",
                    &format!("cannot read lock file `{}`: {e}", lock_path.display()),
                    Some(&format!(
                        "generate a lock file first with `dm verify {path} --lock-specs {}`",
                        lock_path.display()
                    )),
                );
                return ExitCode::FAILURE;
            }
        };
        if expected != actual_hash {
            eprintln!(
                "error[C0006]: specs.lock mismatch! Contracts or trusted boundaries changed.\n  expected: {expected}\n  actual:   {actual_hash}"
            );
            eprintln!(
                "  = help: review changes to `requires`/`ensures`/`extern_spec`/`trusted` blocks, then refresh the lock with `dm verify {path} --lock-specs {}`",
                lock_path.display()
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
