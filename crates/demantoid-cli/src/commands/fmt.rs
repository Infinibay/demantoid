use std::collections::HashSet;
use std::fs;
use std::process::ExitCode;

use demantoid_ast::{FnBody, Item, ItemKind};
use demantoid_parser::parse_str;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FmtBlock {
    Normal,
    Trait,
    ExternSpec,
    Match,
    WhenBody,
}

#[derive(Debug, Default)]
struct AstFmtHints {
    block_module_lines: HashSet<usize>,
    trait_block_fn_lines: HashSet<usize>,
}

fn collect_ast_fmt_hints(src: &str) -> AstFmtHints {
    let mut hints = AstFmtHints::default();
    let Ok(program) = parse_str(src) else {
        return hints;
    };
    let mut line_starts = vec![0usize];
    for (i, b) in src.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    let offset_to_line = |off: usize| -> usize {
        match line_starts.binary_search(&off) {
            Ok(idx) => idx,
            Err(idx) => idx.saturating_sub(1),
        }
    };

    fn walk_items(
        items: &[Item],
        offset_to_line: &dyn Fn(usize) -> usize,
        hints: &mut AstFmtHints,
    ) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => {
                    hints.block_module_lines.insert(offset_to_line(item.span.start));
                    walk_items(&m.items, offset_to_line, hints);
                }
                ItemKind::Trait(tr) => {
                    for m in &tr.methods {
                        if matches!(m.body, Some(FnBody::Block(_))) {
                            hints.trait_block_fn_lines.insert(offset_to_line(m.span.start));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    walk_items(&program.items, &offset_to_line, &mut hints);
    hints
}

#[derive(Debug)]
struct ScannedLine {
    words: Vec<String>,
    has_standalone_eq: bool,
    eq_followed_by: Option<String>,
    open_delims: usize,
    close_delims: usize,
    starts_with_close_delim: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FmtStringState {
    Normal,
    DoubleQuote { interp_depth: usize },
    RawString { hashes: usize },
}

/// Scan code tokens on a single line while preserving string/char literals and `#` comments verbatim,
/// tracking multi-line string literal state across lines.
fn scan_code_line(trimmed: &str, str_state: &mut FmtStringState) -> ScannedLine {
    let bytes = trimmed.as_bytes();
    let mut i = 0usize;
    let mut words: Vec<String> = Vec::new();
    let mut has_standalone_eq = false;
    let mut just_saw_standalone_eq = false;
    let mut eq_followed_by: Option<String> = None;
    let mut open_delims = 0usize;
    let mut close_delims = 0usize;
    let mut starts_with_close_delim = false;
    let mut saw_any_code = false;

    while i < bytes.len() {
        // Continue an active multi-line raw string from a previous line
        if let FmtStringState::RawString { hashes } = *str_state {
            saw_any_code = true;
            if bytes[i] == b'"' {
                let mut matched = true;
                for h in 0..hashes {
                    if bytes.get(i + 1 + h) != Some(&b'#') {
                        matched = false;
                        break;
                    }
                }
                if matched {
                    i += 1 + hashes;
                    *str_state = FmtStringState::Normal;
                    continue;
                }
            }
            i += 1;
            continue;
        }
        // Continue an active multi-line double-quoted string from a previous line
        if let FmtStringState::DoubleQuote { mut interp_depth } = *str_state {
            saw_any_code = true;
            if interp_depth == 0 {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if bytes[i] == b'#' && bytes.get(i + 1) == Some(&b'{') {
                    interp_depth = 1;
                    *str_state = FmtStringState::DoubleQuote { interp_depth };
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    *str_state = FmtStringState::Normal;
                    continue;
                }
                i += 1;
                continue;
            } else {
                if bytes[i] == b'{' {
                    interp_depth += 1;
                    *str_state = FmtStringState::DoubleQuote { interp_depth };
                } else if bytes[i] == b'}' {
                    interp_depth -= 1;
                    *str_state = FmtStringState::DoubleQuote { interp_depth };
                } else if bytes[i] == b'"' {
                    i += 1;
                    while i < bytes.len() {
                        if bytes[i] == b'\\' {
                            i = (i + 2).min(bytes.len());
                        } else if bytes[i] == b'"' {
                            i += 1;
                            break;
                        } else {
                            i += 1;
                        }
                    }
                    continue;
                }
                i += 1;
                continue;
            }
        }

        let b = bytes[i];
        // Line comment `# ...` (but NOT `#[...]` attribute)
        if b == b'#' {
            if bytes.get(i + 1) == Some(&b'[') {
                // Attribute `#[...]`: skip to matching `]` while respecting string literals
                i += 2;
                let mut depth = 1usize;
                while i < bytes.len() && depth > 0 {
                    if bytes[i] == b'"' {
                        i += 1;
                        while i < bytes.len() {
                            if bytes[i] == b'\\' {
                                i = (i + 2).min(bytes.len());
                            } else if bytes[i] == b'"' {
                                i += 1;
                                break;
                            } else {
                                i += 1;
                            }
                        }
                        continue;
                    }
                    if bytes[i] == b'[' {
                        depth += 1;
                    } else if bytes[i] == b']' {
                        depth -= 1;
                    }
                    i += 1;
                }
                saw_any_code = true;
                continue;
            }
            break;
        }
        // Raw string literal `r"..."` or `r#"..."#`
        if b == b'r' {
            let mut hashes = 0usize;
            while bytes.get(i + 1 + hashes) == Some(&b'#') {
                hashes += 1;
            }
            if bytes.get(i + 1 + hashes) == Some(&b'"') {
                saw_any_code = true;
                just_saw_standalone_eq = false;
                i += 1 + hashes + 1;
                let mut closed = false;
                while i < bytes.len() {
                    if bytes[i] == b'"' {
                        let mut matched = true;
                        for h in 0..hashes {
                            if bytes.get(i + 1 + h) != Some(&b'#') {
                                matched = false;
                                break;
                            }
                        }
                        if matched {
                            i += 1 + hashes;
                            closed = true;
                            break;
                        }
                    }
                    i += 1;
                }
                if !closed {
                    *str_state = FmtStringState::RawString { hashes };
                }
                continue;
            }
        }
        // Double-quoted string literal (with escapes and nested `#{...}` interpolation)
        if b == b'"' {
            saw_any_code = true;
            just_saw_standalone_eq = false;
            i += 1;
            let mut interp_depth = 0usize;
            let mut closed = false;
            while i < bytes.len() {
                if interp_depth == 0 {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                        continue;
                    }
                    if bytes[i] == b'#' && bytes.get(i + 1) == Some(&b'{') {
                        interp_depth = 1;
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        i += 1;
                        closed = true;
                        break;
                    }
                    i += 1;
                } else {
                    if bytes[i] == b'{' {
                        interp_depth += 1;
                    } else if bytes[i] == b'}' {
                        interp_depth -= 1;
                    } else if bytes[i] == b'"' {
                        // Inner string literal inside interpolation
                        i += 1;
                        while i < bytes.len() {
                            if bytes[i] == b'\\' {
                                i = (i + 2).min(bytes.len());
                            } else if bytes[i] == b'"' {
                                i += 1;
                                break;
                            } else {
                                i += 1;
                            }
                        }
                        continue;
                    }
                    i += 1;
                }
            }
            if !closed {
                *str_state = FmtStringState::DoubleQuote { interp_depth };
            }
            continue;
        }
        // Char literal `'...'`
        if b == b'\'' {
            saw_any_code = true;
            just_saw_standalone_eq = false;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                } else if bytes[i] == b'\'' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Delimiters
        if matches!(b, b'(' | b'[' | b'{') {
            saw_any_code = true;
            just_saw_standalone_eq = false;
            open_delims += 1;
            i += 1;
            continue;
        }
        if matches!(b, b')' | b']' | b'}') {
            if !saw_any_code {
                starts_with_close_delim = true;
            }
            saw_any_code = true;
            just_saw_standalone_eq = false;
            if open_delims > 0 {
                open_delims -= 1;
            } else {
                close_delims += 1;
            }
            i += 1;
            continue;
        }
        // Operators involving `=`
        if b == b'=' {
            saw_any_code = true;
            let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
            let next = bytes.get(i + 1).copied();
            let compound =
                matches!(prev, Some(b'!' | b'<' | b'>' | b'+' | b'-' | b'*' | b'/' | b'=' | b'?'))
                    || matches!(next, Some(b'=' | b'>'));
            if !compound && open_delims == 0 {
                has_standalone_eq = true;
                just_saw_standalone_eq = true;
            } else {
                just_saw_standalone_eq = false;
            }
            i += 1;
            continue;
        }
        // Identifiers / keywords (keep `?` and `!` suffixes)
        if b.is_ascii_alphabetic() || b == b'_' {
            saw_any_code = true;
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b'?' | b'!'))
            {
                i += 1;
            }
            let word = trimmed[start..i].to_string();
            if just_saw_standalone_eq && eq_followed_by.is_none() {
                eq_followed_by = Some(word.clone());
            }
            just_saw_standalone_eq = false;
            words.push(word);
            continue;
        }
        saw_any_code = true;
        just_saw_standalone_eq = false;
        i += 1;
    }

    ScannedLine {
        words,
        has_standalone_eq,
        eq_followed_by,
        open_delims,
        close_delims,
        starts_with_close_delim,
    }
}

pub fn format_demantoid(src: &str) -> String {
    let normalized = src.replace("\r\n", "\n");
    let hints = collect_ast_fmt_hints(&normalized);
    let mut stack: Vec<FmtBlock> = Vec::new();
    let mut delim_depth: usize = 0;
    let mut saw_first_code_line = false;
    let mut str_state = FmtStringState::Normal;
    let mut out_lines: Vec<String> = Vec::new();

    for (line_idx, raw_line) in normalized.split('\n').enumerate() {
        // Lines continuing a multi-line string literal MUST be preserved verbatim (never trimmed/indented)
        if str_state != FmtStringState::Normal {
            let scan = scan_code_line(raw_line, &mut str_state);
            out_lines.push(raw_line.to_string());
            if str_state == FmtStringState::Normal {
                delim_depth = delim_depth.saturating_sub(scan.close_delims) + scan.open_delims;
            }
            continue;
        }

        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            out_lines.push(String::new());
            continue;
        }

        // Pure comment line: keep text verbatim at current indentation level.
        if trimmed.starts_with('#') && !trimmed.starts_with("#[") {
            let indent = (stack.len() + delim_depth) * 2;
            out_lines.push(format!("{}{}", " ".repeat(indent), trimmed));
            continue;
        }

        let scan = scan_code_line(trimmed, &mut str_state);
        let first = scan.words.first().map(|s| s.as_str()).unwrap_or("");
        let is_first_code = !saw_first_code_line;
        saw_first_code_line = true;

        // 1. Pre-line dedents (`end`, `elsif`, `else`, `when`, leading closing delimiter)
        let mut line_delim_adjust = 0usize;
        if scan.starts_with_close_delim && scan.close_delims > 0 {
            line_delim_adjust = scan.close_delims.min(delim_depth);
        }

        let mut temp_dedent = false;
        match first {
            "end" => {
                if matches!(stack.last(), Some(FmtBlock::WhenBody)) {
                    stack.pop();
                }
                stack.pop();
            }
            "elsif" | "else" => {
                if matches!(stack.last(), Some(FmtBlock::WhenBody)) {
                    stack.pop();
                }
                temp_dedent = !stack.is_empty();
            }
            "when" => {
                if matches!(stack.last(), Some(FmtBlock::WhenBody)) {
                    stack.pop();
                }
            }
            _ => {}
        }

        let effective_block_depth = if temp_dedent {
            stack.len().saturating_sub(1)
        } else {
            stack.len()
        };
        let effective_delim_depth = delim_depth.saturating_sub(line_delim_adjust);
        let indent = (effective_block_depth + effective_delim_depth) * 2;
        out_lines.push(format!("{}{}", " ".repeat(indent), trimmed));

        // 2. Update delimiter nesting after emitting the line
        delim_depth = delim_depth.saturating_sub(scan.close_delims) + scan.open_delims;

        // 3. Post-line block opens (skip if balanced by an inline `end` on the same line)
        let inline_ends = scan
            .words
            .iter()
            .skip(if first == "end" { 1 } else { 0 })
            .filter(|w| w.as_str() == "end")
            .count();

        let opened = detect_opened_block(
            &scan,
            line_idx,
            is_first_code,
            stack.last().copied(),
            &hints,
        );
        if let Some(blk) = opened {
            if inline_ends == 0 {
                stack.push(blk);
            }
        }
    }

    // Trim trailing empty lines and ensure a single trailing newline for non-empty files.
    while out_lines.last().is_some_and(|l| l.is_empty()) {
        out_lines.pop();
    }
    if out_lines.is_empty() {
        return String::new();
    }
    let mut result = out_lines.join("\n");
    result.push('\n');
    result
}

fn detect_opened_block(
    scan: &ScannedLine,
    line_idx: usize,
    is_first_code: bool,
    current_block: Option<FmtBlock>,
    hints: &AstFmtHints,
) -> Option<FmtBlock> {
    let words = &scan.words;
    if words.is_empty() {
        return None;
    }

    // Skip leading modifiers (`pub`, `verified`, `total`, `pure`, `spec`, `view`, `trusted`)
    let mut idx = 0usize;
    while idx < words.len() {
        match words[idx].as_str() {
            "pub" | "verified" | "total" | "pure" | "spec" | "view" | "trusted" => idx += 1,
            _ => break,
        }
    }
    let head = words.get(idx).map(|s| s.as_str()).unwrap_or("");

    match head {
        "module" => {
            if hints.block_module_lines.contains(&line_idx) {
                return Some(FmtBlock::Normal);
            }
            if is_first_code {
                return None; // File-level `module Foo` declaration (no `end`)
            }
            return Some(FmtBlock::Normal);
        }
        "struct" | "extend" => return Some(FmtBlock::Normal),
        "enum" => {
            // `enum Shape = Circle(Float64) | Empty` is a one-line enum declaration
            if scan.has_standalone_eq {
                return None;
            }
            return Some(FmtBlock::Normal);
        }
        "extern_spec" => return Some(FmtBlock::ExternSpec),
        "trait" => {
            // `trait Printable = Display + Debug` is a one-line trait alias
            if scan.has_standalone_eq {
                return None;
            }
            return Some(FmtBlock::Trait);
        }
        "impl" => {
            // `impl Trait for Type via @field` is a one-line delegation
            if words.iter().any(|w| w == "via") {
                return None;
            }
            return Some(FmtBlock::Normal);
        }
        "safe" => {
            if matches!(current_block, Some(FmtBlock::ExternSpec)) {
                return None;
            }
            return None;
        }
        "def" => {
            // One-line expression body: `def foo(x: Int64) -> Int64 = x + 1`
            if scan.has_standalone_eq {
                return None;
            }
            if matches!(current_block, Some(FmtBlock::ExternSpec)) {
                return None;
            }
            if matches!(current_block, Some(FmtBlock::Trait)) {
                return if hints.trait_block_fn_lines.contains(&line_idx) {
                    Some(FmtBlock::Normal)
                } else {
                    None
                };
            }
            return Some(FmtBlock::Normal);
        }
        "while" | "for" => return Some(FmtBlock::Normal),
        "match" | "case" => return Some(FmtBlock::Match),
        "when" => {
            // `when Some(v) then expr` is single-line; `when Err(e)` opens a multi-line arm body
            if words.iter().any(|w| w == "then") {
                return None;
            }
            return Some(FmtBlock::WhenBody);
        }
        "if" => return Some(FmtBlock::Normal),
        _ => {}
    }

    // Check for RHS `= if ...` or `= match ...` / `= case ...` (ignoring postfix `x = 1 if ok`)
    if scan.has_standalone_eq {
        if matches!(scan.eq_followed_by.as_deref(), Some("match" | "case")) {
            return Some(FmtBlock::Match);
        }
        if scan.eq_followed_by.as_deref() == Some("if") && !words.iter().any(|w| w == "then") {
            return Some(FmtBlock::Normal);
        }
    }

    // Check for trailing `do` block (`region do |r|`, `3.times do |i|`, `defer do`, `trusted(...) do`, etc.)
    if words.iter().any(|w| w == "do") {
        return Some(FmtBlock::Normal);
    }

    None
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
        assert!(out.ends_with("  s\nend\n"), "indent drifted after multiline strings:\n{out}");
    }
}
