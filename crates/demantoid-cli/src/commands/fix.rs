//! `dm fix <file.dm>... [--dry-run]` — Applies deterministic `FixIt` suggestions from parser & typeck.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use demantoid_ast::{Diagnostic, FixIt};
use demantoid_codegen_llvm::TargetSpec;
use demantoid_parser::parse_str_with_warnings;
use demantoid_typeck::load_and_check_with_cfg;

use crate::util::cli_error;

pub(crate) fn cmd_fix(args: &[String], std_root: Option<&Path>) -> ExitCode {
    let mut dry_run = false;
    let mut files: Vec<String> = Vec::new();
    for a in args {
        match a.as_str() {
            "--dry-run" => dry_run = true,
            other if other.starts_with('-') => {
                eprintln!("error: unknown option `{other}`");
                return ExitCode::FAILURE;
            }
            other => files.push(other.to_string()),
        }
    }
    if files.is_empty() {
        cli_error(
            "C0002",
            "`dm fix` requires at least one `.dm` file",
            Some("usage: `dm fix <file.dm>... [--dry-run]`"),
        );
        return ExitCode::FAILURE;
    }

    let cfg = TargetSpec::host().cfg_context(false);
    let mut had_err = false;

    for path in &files {
        let src = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                cli_error(
                    "C0003",
                    &format!("cannot read `{path}`: {e}"),
                    Some("check that the file path exists and is readable"),
                );
                had_err = true;
                continue;
            }
        };

        let mut all_diags: Vec<Diagnostic> = Vec::new();
        match parse_str_with_warnings(&src) {
            Ok((_prog, warnings)) => {
                all_diags.extend(warnings);
                if let Err(tc_diags) = load_and_check_with_cfg(Path::new(path), std_root, &cfg) {
                    all_diags.extend(tc_diags);
                }
            }
            Err(parse_diags) => {
                all_diags.extend(parse_diags);
            }
        }

        let (patched, applied) = apply_fix_its(&src, &all_diags);
        if applied.is_empty() {
            println!("OK    {path} (0 fixes needed)");
            continue;
        }
        if dry_run {
            println!("DRY   {path} ({} fix(es) available):", applied.len());
            for fix in &applied {
                println!("  - [{}..{}] {}", fix.span.start, fix.span.end, fix.message);
            }
        } else if let Err(e) = fs::write(path, &patched) {
            cli_error(
                "C0003",
                &format!("cannot write `{path}`: {e}"),
                Some("check file permissions and available disk space"),
            );
            had_err = true;
        } else {
            println!("FIXED {path} ({} fix(es) applied)", applied.len());
            for fix in &applied {
                println!("  - {}", fix.message);
            }
        }
    }

    if had_err {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Applies all non-overlapping `FixIt` edits from `diags` to `src` (right-to-left).
pub(crate) fn apply_fix_its(src: &str, diags: &[Diagnostic]) -> (String, Vec<FixIt>) {
    let mut fixes: Vec<FixIt> = diags
        .iter()
        .flat_map(|d| d.fix_its.iter().cloned())
        .filter(|f| f.span.start <= f.span.end && f.span.end <= src.len())
        .collect();

    // Sort by start ascending, then end ascending to filter overlaps cleanly
    fixes.sort_by_key(|f| (f.span.start, f.span.end));
    let mut non_overlapping: Vec<FixIt> = Vec::new();
    let mut last_end = 0usize;
    for f in fixes {
        if f.span.start >= last_end {
            last_end = f.span.end;
            non_overlapping.push(f);
        }
    }

    let mut out = src.to_string();
    for f in non_overlapping.iter().rev() {
        if out.is_char_boundary(f.span.start) && out.is_char_boundary(f.span.end) {
            out.replace_range(f.span.start..f.span.end, &f.replacement);
        }
    }
    (out, non_overlapping)
}

#[cfg(test)]
mod tests {
    use super::*;
    use demantoid_ast::Span;

    #[test]
    fn apply_fix_its_replaces_non_overlapping_spans() {
        let src = "mut x = 1\nmut y = 2\n";
        let d1 = Diagnostic::warning("redundant mut", Span::new(0, 3))
            .with_fix_it(Span::new(0, 4), "", "remove `mut`");
        let d2 = Diagnostic::warning("redundant mut", Span::new(10, 13))
            .with_fix_it(Span::new(10, 14), "", "remove `mut`");
        let (patched, applied) = apply_fix_its(src, &[d1, d2]);
        assert_eq!(applied.len(), 2);
        assert_eq!(patched, "x = 1\ny = 2\n");
    }
}
