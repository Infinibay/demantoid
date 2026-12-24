use std::path::Path;
use std::process::ExitCode;

use demantoid_codegen_llvm::{TargetOs, TargetSpec};
use demantoid_typeck::load_and_check_with_cfg;
use demantoid_verify::audit_program;

use crate::args::{resolve_target_spec, try_parse_bench_flag, try_parse_target_arg};
use crate::util::render_errors;

pub(crate) fn cmd_audit(args: &[String], std_root: Option<&Path>) -> ExitCode {
    let mut file: Option<String> = None;
    let mut json = false;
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
        let a = args[i].as_str();
        if a == "--json" {
            json = true;
            i += 1;
        } else if a == "--test" {
            cfg_test = true;
            i += 1;
        } else if matches!(try_parse_bench_flag(a, &mut cfg_bench, &mut cfg_bench_name), Ok(true)) {
            i += 1;
        } else if a.starts_with("--bench=") {
            eprintln!("error: option `--bench=<name>` requires a non-empty benchmark name");
            return ExitCode::FAILURE;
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
