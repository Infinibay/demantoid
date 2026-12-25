//! `dm repl` — Interactive Demantoid REPL backed by fast `-O0` native compilation.

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::{Command, ExitCode};

use demantoid_codegen_llvm::{compile_to_native_full, CodegenOptions, EmitTargets, OptLevel, TargetSpec};
use demantoid_typeck::load_and_check_with_cfg;

use crate::util::{cli_error, make_unique_temp_bin, render_errors, CliTempFile};

pub(crate) fn cmd_repl(std_root: Option<&Path>, rt_path: Option<&Path>) -> ExitCode {
    let Some(rt) = rt_path else {
        cli_error(
            "C0004",
            "cannot locate or build Rust runtime `libdemantoid_rt.a`",
            Some("build the runtime with `cargo build -p demantoid-rt --release` or run `dm` from the Demantoid workspace root"),
        );
        return ExitCode::FAILURE;
    };

    println!(
        "Demantoid REPL v{} — type expressions or definitions (`:help` for commands, `:quit` to exit)",
        env!("CARGO_PKG_VERSION")
    );

    let mut imports: Vec<String> = vec!["import std.prelude".to_string()];
    let mut decls: Vec<String> = Vec::new();
    let mut stmts: Vec<String> = Vec::new();

    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let mut line = String::new();

    loop {
        print!("dm> ");
        let _ = io::stdout().flush();
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break, // EOF
            Ok(_) => {}
            Err(e) => {
                eprintln!("error: failed reading stdin: {e}");
                return ExitCode::FAILURE;
            }
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match trimmed {
            ":quit" | ":exit" | ":q" => break,
            ":help" | ":h" => {
                println!("REPL commands:");
                println!("  :help   Show this help");
                println!("  :clear  Reset accumulated definitions and variables");
                println!("  :defs   Show accumulated imports & declarations");
                println!("  :quit   Exit the REPL");
                continue;
            }
            ":clear" => {
                imports = vec!["import std.prelude".to_string()];
                decls.clear();
                stmts.clear();
                println!("(cleared session state)");
                continue;
            }
            ":defs" => {
                for imp in &imports {
                    println!("{imp}");
                }
                for d in &decls {
                    println!("{d}");
                }
                for s in &stmts {
                    println!("{s}");
                }
                continue;
            }
            _ => {}
        }

        if trimmed.starts_with("import ") {
            imports.push(trimmed.to_string());
            continue;
        }

        // Accumulate multi-line block declarations (`def`, `struct`, `enum`, `impl`, `trait`)
        let mut entry = trimmed.to_string();
        if is_multiline_decl_start(trimmed) && !trimmed.ends_with(" end") && !trimmed.contains(" = ") {
            let mut depth = 1usize;
            while depth > 0 {
                print!("..> ");
                let _ = io::stdout().flush();
                let mut cont = String::new();
                if reader.read_line(&mut cont).unwrap_or(0) == 0 {
                    break;
                }
                let ct = cont.trim();
                if ct == "end" {
                    depth = depth.saturating_sub(1);
                } else if is_multiline_decl_start(ct) || ct.ends_with(" do") {
                    depth += 1;
                }
                entry.push('\n');
                entry.push_str(cont.trim_end());
            }
            decls.push(entry);
            continue;
        }

        let is_binding = is_local_binding(trimmed);
        let program_src = build_repl_program(&imports, &decls, &stmts, trimmed, is_binding);
        if let Ok(output) = eval_repl_source(&program_src, std_root, rt) {
            if !output.is_empty() {
                print!("{output}");
            }
            if is_binding {
                stmts.push(trimmed.to_string());
            }
        }
    }

    ExitCode::SUCCESS
}

fn is_multiline_decl_start(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or("");
    matches!(
        first,
        "def" | "pub" | "verified" | "total" | "struct" | "enum" | "trait" | "impl"
    )
}

fn is_local_binding(line: &str) -> bool {
    if let Some((lhs, _)) = line.split_once('=') {
        let lhs = lhs.trim();
        !lhs.is_empty()
            && !lhs.ends_with(['!', '<', '>', '='])
            && lhs.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | ' '))
    } else {
        false
    }
}

pub(crate) fn build_repl_program(
    imports: &[String],
    decls: &[String],
    stmts: &[String],
    input: &str,
    is_binding: bool,
) -> String {
    let mut src = String::from("module DemantoidRepl\n");
    for imp in imports {
        src.push_str(imp);
        src.push('\n');
    }
    for d in decls {
        src.push_str(d);
        src.push('\n');
    }
    src.push_str("def main -> Int64\n");
    for s in stmts {
        src.push_str("  ");
        src.push_str(s);
        src.push('\n');
    }
    if is_binding || input.starts_with("puts ") || input.starts_with("print ") {
        src.push_str("  ");
        src.push_str(input);
        src.push('\n');
    } else {
        src.push_str("  __repl_val = ");
        src.push_str(input);
        src.push('\n');
        src.push_str("  puts \"=> #{__repl_val}\"\n");
    }
    src.push_str("  0\nend\n");
    src
}

fn eval_repl_source(src: &str, std_root: Option<&Path>, rt: &Path) -> Result<String, ()> {
    let tmp_dm = CliTempFile(make_unique_temp_bin("dm_repl_src").with_extension("dm"));
    let tmp_bin = CliTempFile(make_unique_temp_bin("dm_repl_bin"));
    if std::fs::write(&tmp_dm.0, src).is_err() {
        return Err(());
    }
    let target = TargetSpec::host();
    let cfg = target.cfg_context(false);
    let checked = match load_and_check_with_cfg(&tmp_dm.0, std_root, &cfg) {
        Ok(c) => c,
        Err(diags) => {
            render_errors(&tmp_dm.0.to_string_lossy(), &diags);
            return Err(());
        }
    };
    let opts = CodegenOptions::for_target(OptLevel::O0, target);
    let emit = EmitTargets {
        output_path: &tmp_bin.0,
        ..Default::default()
    };
    if let Err(diags) = compile_to_native_full(&checked, &opts, rt, &emit) {
        render_errors(&tmp_dm.0.to_string_lossy(), &diags);
        return Err(());
    }
    match Command::new(&tmp_bin.0).output() {
        Ok(out) => {
            if !out.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&out.stderr));
            }
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        }
        Err(e) => {
            eprintln!("error: failed to run REPL expression: {e}");
            Err(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repl_builds_valid_harness_for_expr_and_binding() {
        let src = build_repl_program(
            &["import std.prelude".to_string()],
            &[],
            &["x = 10".to_string()],
            "x + 32",
            false,
        );
        assert!(src.contains("x = 10"));
        assert!(src.contains("__repl_val = x + 32"));
        assert!(src.contains("puts \"=> #{__repl_val}\""));
    }
}
