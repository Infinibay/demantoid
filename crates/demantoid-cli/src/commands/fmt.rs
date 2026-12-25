use std::fs;
use std::process::ExitCode;

pub use demantoid_lsp::format::format_demantoid;

use crate::util::cli_error;

// ============================================================================
// `dm fmt` — Canonical 2-Space Ruby-Style Formatter for `.dm`
// ============================================================================

pub(crate) fn cmd_fmt(args: &[String]) -> ExitCode {
    let mut check_only = false;
    let mut files: Vec<String> = Vec::new();
    for a in args {
        match a.as_str() {
            "--check" => check_only = true,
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
            "`dm fmt` requires at least one `.dm` file",
            Some("usage: `dm fmt <file.dm>... [--check]`"),
        );
        return ExitCode::FAILURE;
    }

    let mut needs_fmt = false;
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
        let formatted = format_demantoid(&src);
        if formatted != src {
            if check_only {
                println!("DIFF {path}");
                needs_fmt = true;
            } else if let Err(e) = fs::write(path, &formatted) {
                cli_error(
                    "C0003",
                    &format!("cannot write `{path}`: {e}"),
                    Some("check file permissions and available disk space"),
                );
                had_err = true;
            } else {
                println!("FMT  {path}");
            }
        } else if check_only {
            println!("OK   {path}");
        }
    }

    if had_err || (check_only && needs_fmt) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_preserves_multiline_strings_verbatim() {
        let src = "module M\ndef f -> String\n  s = \"line1\n    indented if end\nline3\"\n  r = r#\"\n      raw end\n\"#\n  s\nend\n";
        let out = format_demantoid(src);
        assert!(
            out.contains("\"line1\n    indented if end\nline3\""),
            "multiline double-quoted string was corrupted:\n{out}"
        );
        assert!(
            out.contains("r#\"\n      raw end\n\"#"),
            "multiline raw string was corrupted:\n{out}"
        );
        assert!(
            out.ends_with("  s\nend\n"),
            "indent drifted after multiline strings:\n{out}"
        );
    }
}
