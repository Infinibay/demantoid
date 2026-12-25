//! `dm doc <file.dm|dir> [--out <dir>]` — Generates Markdown documentation from `#` comments,
//! public signatures, and `requires`/`ensures` contracts.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use demantoid_ast::{FnDecl, ItemKind, Param, Program};
use demantoid_lsp::analysis::format_type_expr as fmt_type;
use demantoid_parser::parse_str;

use crate::args::parse_flag_value;
use crate::util::cli_error;

pub(crate) fn cmd_doc(args: &[String]) -> ExitCode {
    let mut target: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match parse_flag_value(args, &mut i, "--out") {
            Ok(Some(val)) => {
                out_dir = Some(PathBuf::from(val));
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        let cur = args[i].as_str();
        if cur.starts_with('-') {
            eprintln!("error: unknown option `{cur}`");
            return ExitCode::FAILURE;
        }
        if target.is_some() {
            eprintln!("error: `dm doc` accepts only one target file or directory (unexpected `{cur}`)");
            return ExitCode::FAILURE;
        }
        target = Some(PathBuf::from(cur));
        i += 1;
    }

    let Some(target_path) = target else {
        cli_error(
            "C0002",
            "`dm doc` requires a `.dm` file or directory",
            Some("usage: `dm doc <file.dm|dir> [--out <dir>]`"),
        );
        return ExitCode::FAILURE;
    };

    let mut files = Vec::new();
    collect_dm_files(&target_path, &mut files);
    files.sort();
    if files.is_empty() {
        cli_error(
            "C0003",
            &format!("no `.dm` files found at `{}`", target_path.display()),
            Some("pass a `.dm` file or a directory containing `.dm` source files"),
        );
        return ExitCode::FAILURE;
    }

    if let Some(ref dir) = out_dir {
        if let Err(e) = fs::create_dir_all(dir) {
            cli_error(
                "C0003",
                &format!("cannot create output directory `{}`: {e}", dir.display()),
                Some("check directory permissions"),
            );
            return ExitCode::FAILURE;
        }
    }

    let mut had_err = false;
    for path in &files {
        let src = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                cli_error("C0003", &format!("cannot read `{}`: {e}", path.display()), None);
                had_err = true;
                continue;
            }
        };
        let prog = match parse_str(&src) {
            Ok(p) => p,
            Err(diags) => {
                crate::util::render_errors(&path.to_string_lossy(), &diags);
                had_err = true;
                continue;
            }
        };
        let md = render_module_doc(&path.to_string_lossy(), &src, &prog);
        if let Some(ref dir) = out_dir {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("module");
            let out_file = dir.join(format!("{stem}.md"));
            if let Err(e) = fs::write(&out_file, &md) {
                cli_error("C0003", &format!("cannot write `{}`: {e}", out_file.display()), None);
                had_err = true;
            } else {
                println!("DOC  {} -> {}", path.display(), out_file.display());
            }
        } else {
            print!("{md}");
        }
    }

    if had_err {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn collect_dm_files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_file() {
        if path.extension().and_then(|e| e.to_str()) == Some("dm") {
            out.push(path.to_path_buf());
        }
        return;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let name = entry.file_name();
            if matches!(name.to_string_lossy().as_ref(), "target" | ".git" | ".dm-cache") {
                continue;
            }
            collect_dm_files(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("dm") {
            out.push(p);
        }
    }
}

pub(crate) fn render_module_doc(path: &str, src: &str, prog: &Program) -> String {
    let mod_name = prog.module.as_deref().unwrap_or(path);
    let mut out = format!("# Module `{mod_name}`\n\n");
    out.push_str(&format!("_Source: `{path}`_\n\n"));

    for item in &prog.items {
        match &item.kind {
            ItemKind::Struct(s) if s.is_pub => {
                out.push_str(&format!("## `struct {}`\n\n", s.name));
                if let Some(doc) = extract_doc_comments(src, item.span.start) {
                    out.push_str(&doc);
                    out.push_str("\n\n");
                }
                if !s.fields.is_empty() {
                    out.push_str("**Fields:**\n");
                    for f in &s.fields {
                        out.push_str(&format!("- `{}: {}`\n", f.name, fmt_type(&f.ty)));
                    }
                    out.push('\n');
                }
            }
            ItemKind::Enum(e) if e.is_pub => {
                out.push_str(&format!("## `enum {}`\n\n", e.name));
                if let Some(doc) = extract_doc_comments(src, item.span.start) {
                    out.push_str(&doc);
                    out.push_str("\n\n");
                }
                out.push_str("**Variants:** ");
                let names: Vec<&str> = e.variants.iter().map(|v| v.name.as_str()).collect();
                out.push_str(&names.join(", "));
                out.push_str("\n\n");
            }
            ItemKind::Trait(t) if t.is_pub => {
                out.push_str(&format!("## `trait {}`\n\n", t.name));
                if let Some(doc) = extract_doc_comments(src, item.span.start) {
                    out.push_str(&doc);
                    out.push_str("\n\n");
                }
            }
            ItemKind::Fn(f) if f.modifiers.is_pub => {
                render_fn_doc(src, item.span.start, f, &mut out);
            }
            _ => {}
        }
    }
    out
}

fn render_fn_doc(src: &str, start_off: usize, f: &FnDecl, out: &mut String) {
    let mut mods = Vec::new();
    if f.modifiers.is_verified {
        mods.push("verified");
    }
    if f.modifiers.is_total {
        mods.push("total");
    }
    if f.modifiers.trusted_reason.is_some() {
        mods.push("trusted");
    }
    let prefix = if mods.is_empty() {
        String::new()
    } else {
        format!("{} ", mods.join(" "))
    };
    let params: Vec<String> = f
        .params
        .iter()
        .filter_map(|p| match p {
            Param::Regular { name, ty, .. } => Some(format!("{name}: {}", fmt_type(ty))),
            Param::Uses { .. } => None,
        })
        .collect();
    let ret = f
        .ret
        .as_ref()
        .map(|r| format!(" -> {}", fmt_type(&r.ty)))
        .unwrap_or_default();
    out.push_str(&format!(
        "### `{prefix}def {}({}){ret}`\n\n",
        f.name,
        params.join(", ")
    ));
    if let Some(doc) = extract_doc_comments(src, start_off) {
        out.push_str(&doc);
        out.push_str("\n\n");
    }
    if !f.contracts.is_empty() {
        out.push_str("**Contracts:**\n");
        for c in &f.contracts {
            let kind = format!("{:?}", c.kind).to_lowercase();
            let snippet = src
                .get(c.span.start..c.span.end)
                .map(|s| s.trim())
                .unwrap_or("");
            if !snippet.is_empty() {
                out.push_str(&format!("- `{snippet}`\n"));
            } else {
                out.push_str(&format!("- `{kind}`\n"));
            }
        }
        out.push('\n');
    }
}

fn extract_doc_comments(src: &str, item_start: usize) -> Option<String> {
    let prefix = src.get(..item_start)?;
    let mut lines: Vec<&str> = Vec::new();
    for raw in prefix.lines().rev() {
        let trimmed = raw.trim();
        if let Some(rest) = trimmed.strip_prefix('#') {
            if rest.starts_with('[') {
                // Skip `#[...]` attribute lines directly above item
                continue;
            }
            lines.push(rest.trim());
        } else if trimmed.is_empty() && lines.is_empty() {
            continue;
        } else {
            break;
        }
    }
    if lines.is_empty() {
        None
    } else {
        lines.reverse();
        Some(lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_markdown_for_pub_fn_with_comments_and_contracts() {
        let src = r#"module MathDoc

# Clamps x into the inclusive range [lo, hi].
pub verified total def clamp(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures res >= lo && res <= hi
  if x < lo then lo elsif x > hi then hi else x end
end
"#;
        let prog = parse_str(src).unwrap();
        let md = render_module_doc("math.dm", src, &prog);
        assert!(md.contains("# Module `MathDoc`"), "{md}");
        assert!(md.contains("verified total def clamp(x: Int64, lo: Int64, hi: Int64) -> Int64"), "{md}");
        assert!(md.contains("Clamps x into the inclusive range [lo, hi]."), "{md}");
        assert!(md.contains("**Contracts:**"), "{md}");
    }
}
