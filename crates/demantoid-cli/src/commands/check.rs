use std::path::Path;
use std::process::ExitCode;

use demantoid_codegen_llvm::{TargetOs, TargetSpec};
use demantoid_typeck::load_and_check_with_cfg;

use crate::args::{resolve_target_spec, try_parse_bench_flag, try_parse_target_arg};
use crate::manifest::discover_manifest;
use crate::util::{cli_error, render_errors};

pub(crate) fn cmd_check(args: &[String], std_root: Option<&Path>) -> ExitCode {
    let mut files: Vec<String> = Vec::new();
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
        let cur = args[i].as_str();
        if cur == "--test" {
            cfg_test = true;
            i += 1;
            continue;
        }
        match try_parse_bench_flag(cur, &mut cfg_bench, &mut cfg_bench_name) {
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
        if cur.starts_with('-') {
            eprintln!("error: unknown option `{cur}`");
            return ExitCode::FAILURE;
        }
        files.push(cur.to_string());
        i += 1;
    }

    if files.is_empty() {
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        if let Some(m) = discover_manifest(&cwd) {
            let entry = m.resolved_entry();
            if entry.is_file() {
                files.push(entry.to_string_lossy().into_owned());
            }
        }
    }
    if files.is_empty() {
        cli_error(
            "C0002",
            "`dm check` requires at least one `.dm` file (or a `demantoid.toml` project manifest)",
            Some("usage: `dm check <file.dm>... [--target <triple>] [--test]`"),
        );
        return ExitCode::FAILURE;
    }

    let resolved_target = resolve_target_spec(target_spec, os_override);
    let cfg = resolved_target
        .cfg_context(false)
        .with_test(cfg_test)
        .with_bench(cfg_bench)
        .with_bench_name(cfg_bench_name);

    let mut failed = false;
    for path in &files {
        match load_and_check_with_cfg(Path::new(path), std_root, &cfg) {
            Ok(checked) => {
                if !checked.warnings.is_empty() {
                    render_errors(path, &checked.warnings);
                }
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
