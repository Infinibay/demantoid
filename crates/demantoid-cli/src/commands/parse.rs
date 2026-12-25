use std::fs;
use std::process::ExitCode;

use demantoid_parser::parse_str;

use crate::util::{cli_error, render_errors};

pub(crate) fn cmd_parse(args: &[String]) -> ExitCode {
    if args.is_empty() {
        cli_error(
            "C0002",
            "`dm parse` requires at least one `.dm` file",
            Some("usage: `dm parse <file.dm>...`"),
        );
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
                cli_error(
                    "C0003",
                    &format!("cannot read `{path}`: {err}"),
                    Some("check that the file path exists and is readable"),
                );
            }
        }
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
