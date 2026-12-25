use std::path::{Path, PathBuf};

use demantoid_ast::Span;

use crate::json::JsonValue;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub character: usize,
}

impl Position {
    pub fn to_json(self) -> JsonValue {
        JsonValue::obj(vec![
            ("line", self.line.into()),
            ("character", self.character.into()),
        ])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

impl Range {
    pub fn to_json(self) -> JsonValue {
        JsonValue::obj(vec![
            (
                "start",
                JsonValue::obj(vec![
                    ("line", self.start.line.into()),
                    ("character", self.start.character.into()),
                ]),
            ),
            (
                "end",
                JsonValue::obj(vec![
                    ("line", self.end.line.into()),
                    ("character", self.end.character.into()),
                ]),
            ),
        ])
    }
}

/// Fast UTF-8 byte offset <-> LSP (0-based line, UTF-16 code unit) converter.
#[derive(Debug, Clone)]
pub struct LineIndex {
    line_starts: Vec<usize>,
    len: usize,
}

impl LineIndex {
    pub fn new(text: &str) -> Self {
        let mut line_starts = vec![0];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        Self {
            line_starts,
            len: text.len(),
        }
    }

    pub fn offset_to_position(&self, text: &str, byte_offset: usize) -> Position {
        let max_len = self.len.min(text.len());
        let clamped = floor_char_boundary(text, byte_offset.min(max_len));
        let line = match self.line_starts.binary_search(&clamped) {
            Ok(idx) => idx,
            Err(idx) => idx.saturating_sub(1),
        };
        let line_start = floor_char_boundary(text, self.line_starts[line].min(max_len));
        let mut utf16_col = 0usize;
        for (rel_idx, ch) in text[line_start..].char_indices() {
            if line_start + rel_idx >= clamped {
                break;
            }
            if ch == '\n' {
                break;
            }
            utf16_col += ch.len_utf16();
        }
        Position {
            line,
            character: utf16_col,
        }
    }

    pub fn position_to_offset(&self, text: &str, pos: Position) -> usize {
        let max_len = self.len.min(text.len());
        let Some(&raw_start) = self.line_starts.get(pos.line) else {
            return max_len;
        };
        let line_start = floor_char_boundary(text, raw_start.min(max_len));
        let raw_end = self
            .line_starts
            .get(pos.line + 1)
            .copied()
            .unwrap_or(max_len);
        let line_end = floor_char_boundary(text, raw_end.min(max_len)).max(line_start);
        let slice = &text[line_start..line_end];
        let mut utf16_col = 0usize;
        for (rel_idx, ch) in slice.char_indices() {
            if ch == '\n' || ch == '\r' {
                return line_start + rel_idx;
            }
            if utf16_col >= pos.character {
                return line_start + rel_idx;
            }
            utf16_col += ch.len_utf16();
        }
        line_start + slice.trim_end_matches(['\r', '\n']).len()
    }

    pub fn span_to_range(&self, text: &str, span: Span) -> Range {
        let max_len = self.len.min(text.len());
        let start_off = floor_char_boundary(text, span.start.min(max_len));
        let mut end_off = floor_char_boundary(text, span.end.min(max_len));
        if end_off <= start_off && start_off < max_len {
            // Ensure at least a 1-char squiggle for point spans
            if let Some(ch) = text[start_off..].chars().next() {
                if ch != '\n' {
                    end_off = start_off + ch.len_utf8();
                }
            }
        }
        Range {
            start: self.offset_to_position(text, start_off),
            end: self.offset_to_position(text, end_off),
        }
    }

    pub fn line_text<'a>(&self, text: &'a str, line: usize) -> &'a str {
        let max_len = self.len.min(text.len());
        let Some(&raw_start) = self.line_starts.get(line) else {
            return "";
        };
        let start = floor_char_boundary(text, raw_start.min(max_len));
        let raw_end = self.line_starts.get(line + 1).copied().unwrap_or(max_len);
        let end = floor_char_boundary(text, raw_end.min(max_len)).max(start);
        text[start..end].trim_end_matches(['\r', '\n'])
    }
}

/// Demantoid identifier character test (includes `?` and `!` suffixes).
pub fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '?' | '!')
}

/// Extract the word under cursor along with its byte span and optional leading `@` or qualifier (`Foo::` / `std.`).
#[derive(Debug, Clone)]
pub struct CursorWord {
    pub word: String,
    pub is_field: bool,          // started with `@`
    pub qualifier: Option<String>, // e.g., `Some("Shape")` for `Shape::Circle` or `Some("std.math")`
    pub start: usize,
    pub end: usize,
}

pub fn word_at_offset(text: &str, offset: usize) -> Option<CursorWord> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut probe = floor_char_boundary(text, offset.min(bytes.len()));
    // If cursor is right after an identifier char (end of token), step back 1 char.
    if probe > 0
        && (probe == bytes.len()
            || !is_ident_char(text[probe..].chars().next().unwrap_or(' ')))
    {
        let prev = prev_char_boundary(text, probe);
        if let Some(ch) = text[prev..probe].chars().next() {
            if is_ident_char(ch) {
                probe = prev;
            }
        }
    }

    let ch = text.get(probe..)?.chars().next()?;
    if !is_ident_char(ch) && ch != '@' {
        return None;
    }

    let mut start = probe;
    while start > 0 {
        let prev = prev_char_boundary(text, start);
        let c = text[prev..start].chars().next().unwrap_or(' ');
        if is_ident_char(c) {
            start = prev;
        } else {
            break;
        }
    }

    let mut end = probe;
    if ch == '@' {
        end += 1;
    }
    while end < text.len() {
        let c = text[end..].chars().next().unwrap_or(' ');
        if is_ident_char(c) {
            end += c.len_utf8();
        } else {
            break;
        }
    }

    let is_field = if start > 0 && text.as_bytes()[start - 1] == b'@' {
        start -= 1;
        true
    } else {
        ch == '@'
    };

    let raw = &text[start..end];
    let word = raw.strip_prefix('@').unwrap_or(raw).to_string();
    if word.is_empty() {
        return None;
    }

    // Check for preceding `::` or `.` qualifier (compare raw bytes to avoid UTF-8 char-boundary panics)
    let qualifier = if !is_field && start >= 2 && text.as_bytes()[start - 2..start] == *b"::" {
        let mut qstart = start - 2;
        while qstart > 0 {
            let prev = prev_char_boundary(text, qstart);
            let c = text[prev..qstart].chars().next().unwrap_or(' ');
            if is_ident_char(c) {
                qstart = prev;
            } else {
                break;
            }
        }
        let q = &text[qstart..start - 2];
        if q.is_empty() { None } else { Some(q.to_string()) }
    } else if !is_field && start >= 1 && text.as_bytes()[start - 1] == b'.' {
        let mut qstart = start - 1;
        while qstart > 0 {
            let prev = prev_char_boundary(text, qstart);
            let c = text[prev..qstart].chars().next().unwrap_or(' ');
            if is_ident_char(c) || c == '.' {
                qstart = prev;
            } else {
                break;
            }
        }
        let q = &text[qstart..start - 1];
        if q.is_empty() { None } else { Some(q.to_string()) }
    } else {
        None
    };

    Some(CursorWord {
        word,
        is_field,
        qualifier,
        start,
        end,
    })
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn prev_char_boundary(s: &str, mut idx: usize) -> usize {
    if idx == 0 {
        return 0;
    }
    idx -= 1;
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

/// Convert `file:///path/to/file.dm` (or Windows `file:///C:/...`) to a `PathBuf` (with percent-decoding).
pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let decoded = percent_decode(rest);
    // Strip leading `/` before a Windows drive letter (e.g. `/C:/foo` -> `C:/foo`)
    let bytes = decoded.as_bytes();
    if bytes.len() >= 3
        && bytes[0] == b'/'
        && bytes[1].is_ascii_alphabetic()
        && bytes[2] == b':'
    {
        return Some(PathBuf::from(&decoded[1..]));
    }
    Some(PathBuf::from(decoded))
}

/// Convert a filesystem `Path` to a `file://` URI (handling POSIX and Windows paths).
pub fn path_to_uri(path: &Path) -> String {
    let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let raw = abs.to_string_lossy();
    // Strip Windows extended-length verbatim prefix `\\?\` if produced by canonicalize()
    let trimmed = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let normalized = trimmed.replace('\\', "/");
    let mut out = String::from("file://");
    if !normalized.starts_with('/') {
        out.push('/');
    }
    for b in normalized.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => {
                out.push(b as char);
            }
            other => {
                out.push_str(&format!("%{:02X}", other));
            }
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
