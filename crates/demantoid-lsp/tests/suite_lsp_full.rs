//! Comprehensive integration test suite for `demantoid-lsp`.
//!
//! Covers:
//! 1. RFC 8259 JSON parser/serializer & UTF-16 `LineIndex` / `word_at_offset` / URI utilities
//! 2. JSON-RPC 2.0 `Content-Length` framing & LSP 3.17 lifecycle (`initialize`/`shutdown`/`exit`)
//! 3. Document sync (`didOpen`/`didChange`/`didSave`/`didClose`) & live diagnostics
//! 4. `textDocument/hover` & `textDocument/definition` across local, imported, and `std/*` files
//! 5. `textDocument/completion` across all 5 completion contexts (`import std.`, `@`, `::`, `.`, general)
//! 6. Mid-keystroke broken-code resilience, OS-pipe streaming, and real `dm lsp` stdio subprocess E2E

use std::collections::HashSet;
use std::fs;
use std::io::{self, BufReader, Cursor, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use demantoid_ast::{ItemKind, Span};
use demantoid_lsp::analysis::{
    compute_completion, compute_definition, compute_hover, format_fn_signature, format_type_expr,
    DocState, StdCatalog,
};
use demantoid_lsp::json::{parse_json, JsonValue};
use demantoid_lsp::text::{is_ident_char, path_to_uri, uri_to_path, word_at_offset, LineIndex, Position};
use demantoid_lsp::{read_rpc_message, write_rpc_message, LspServer};
use demantoid_parser::parse_str;

static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .expect("canonical repo root")
}

fn workspace_std_root() -> PathBuf {
    repo_root().join("std")
}

fn find_dm_binary() -> Option<PathBuf> {
    let root = repo_root();
    let ext = if cfg!(windows) { ".exe" } else { "" };
    for profile in ["debug", "release"] {
        let cand = root.join("target").join(profile).join(format!("dm{ext}"));
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

struct TempDirGuard {
    dir: PathBuf,
}

impl TempDirGuard {
    fn new(tag: &str) -> Self {
        let pid = std::process::id();
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("dm_lsp_test_{pid}_{seq}_{tag}"));
        fs::create_dir_all(&dir).expect("create temp test dir");
        Self { dir }
    }

    fn write_file(&self, rel: &str, content: &str) -> PathBuf {
        let p = self.dir.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).expect("create parent dir");
        }
        fs::write(&p, content).expect("write temp file");
        p
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn frame_msg(v: &JsonValue) -> Vec<u8> {
    let mut out = Vec::new();
    write_rpc_message(&mut out, v).expect("write_rpc_message");
    out
}

fn parse_all_frames(bytes: &[u8]) -> Vec<JsonValue> {
    let mut cursor = Cursor::new(bytes);
    let mut out = Vec::new();
    while let Some(body) = read_rpc_message(&mut cursor).expect("read_rpc_message") {
        out.push(parse_json(&body).expect("parse framed json"));
    }
    out
}

fn run_session_with_root(std_root: Option<PathBuf>, messages: Vec<JsonValue>) -> (Vec<JsonValue>, LspServer) {
    let mut input = Vec::new();
    for m in &messages {
        input.extend_from_slice(&frame_msg(m));
    }
    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let mut server = LspServer::new(std_root);
    server.run(&mut reader, &mut output).expect("server.run");
    (parse_all_frames(&output), server)
}

fn run_session(messages: Vec<JsonValue>) -> Vec<JsonValue> {
    run_session_with_root(Some(workspace_std_root()), messages).0
}

fn req_initialize(id: JsonValue, params: JsonValue) -> JsonValue {
    JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("id", id),
        ("method", "initialize".into()),
        ("params", params),
    ])
}

fn notif_initialized() -> JsonValue {
    JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("method", "initialized".into()),
        ("params", JsonValue::obj(vec![])),
    ])
}

fn req_shutdown(id: i64) -> JsonValue {
    JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("id", id.into()),
        ("method", "shutdown".into()),
        ("params", JsonValue::Null),
    ])
}

fn notif_exit() -> JsonValue {
    JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("method", "exit".into()),
        ("params", JsonValue::Null),
    ])
}

fn notif_did_open(uri: &str, text: &str) -> JsonValue {
    JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("method", "textDocument/didOpen".into()),
        (
            "params",
            JsonValue::obj(vec![(
                "textDocument",
                JsonValue::obj(vec![
                    ("uri", uri.into()),
                    ("languageId", "demantoid".into()),
                    ("version", 1i64.into()),
                    ("text", text.into()),
                ]),
            )]),
        ),
    ])
}

fn notif_did_change(uri: &str, version: i64, texts: &[&str]) -> JsonValue {
    let changes = texts
        .iter()
        .map(|t| JsonValue::obj(vec![("text", (*t).into())]))
        .collect();
    JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("method", "textDocument/didChange".into()),
        (
            "params",
            JsonValue::obj(vec![
                (
                    "textDocument",
                    JsonValue::obj(vec![("uri", uri.into()), ("version", version.into())]),
                ),
                ("contentChanges", JsonValue::Array(changes)),
            ]),
        ),
    ])
}

fn notif_did_save(uri: &str, text: Option<&str>) -> JsonValue {
    let mut fields = vec![("textDocument", JsonValue::obj(vec![("uri", uri.into())]))];
    if let Some(t) = text {
        fields.push(("text", t.into()));
    }
    JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("method", "textDocument/didSave".into()),
        ("params", JsonValue::obj(fields)),
    ])
}

fn notif_did_close(uri: &str) -> JsonValue {
    JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("method", "textDocument/didClose".into()),
        (
            "params",
            JsonValue::obj(vec![("textDocument", JsonValue::obj(vec![("uri", uri.into())]))]),
        ),
    ])
}

fn req_pos(id: i64, method: &str, uri: &str, line: i64, character: i64) -> JsonValue {
    JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("id", id.into()),
        ("method", method.into()),
        (
            "params",
            JsonValue::obj(vec![
                ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                (
                    "position",
                    JsonValue::obj(vec![("line", line.into()), ("character", character.into())]),
                ),
            ]),
        ),
    ])
}

fn req_hover(id: i64, uri: &str, line: i64, character: i64) -> JsonValue {
    req_pos(id, "textDocument/hover", uri, line, character)
}

fn req_definition(id: i64, uri: &str, line: i64, character: i64) -> JsonValue {
    req_pos(id, "textDocument/definition", uri, line, character)
}

fn req_completion(id: i64, uri: &str, line: i64, character: i64) -> JsonValue {
    req_pos(id, "textDocument/completion", uri, line, character)
}

fn hover_markdown(reply: &JsonValue) -> &str {
    reply
        .get("result")
        .expect("result")
        .get("contents")
        .expect("contents")
        .get("value")
        .expect("value")
        .as_str()
        .expect("markdown str")
}

fn completion_labels(reply: &JsonValue) -> Vec<&str> {
    reply
        .get("result")
        .expect("result")
        .as_array()
        .expect("completion array")
        .iter()
        .filter_map(|item| item.get("label").and_then(|l| l.as_str()))
        .collect()
}

fn diag_array(reply: &JsonValue) -> &[JsonValue] {
    reply
        .get("params")
        .expect("params")
        .get("diagnostics")
        .expect("diagnostics")
        .as_array()
        .expect("diagnostics array")
}

/// Find the 0-based (line, UTF-16 character) of the first occurrence of `needle` inside `text`.
fn find_utf16_pos(text: &str, needle: &str) -> (i64, i64) {
    let off = text
        .find(needle)
        .unwrap_or_else(|| panic!("needle `{needle}` not found in source"));
    let li = LineIndex::new(text);
    let pos = li.offset_to_position(text, off);
    (pos.line as i64, pos.character as i64)
}

// ============================================================================
// SECTION 1: JSON PARSER/SERIALIZER & TEXT/URI UTILITIES (10 tests)
// ============================================================================

#[test]
fn json_primitives_objects_arrays_and_roundtrip() {
    let raw = r#" { "n": null, "t": true, "f": false, "i": -9007199254740991, "z": 0, "fl": 3.25e-2, "arr": [1, [], {"k": "v"}] } "#;
    let v = parse_json(raw).expect("valid json");
    assert_eq!(v.get("n"), Some(&JsonValue::Null));
    assert_eq!(v.get("t"), Some(&JsonValue::Bool(true)));
    assert_eq!(v.get("f"), Some(&JsonValue::Bool(false)));
    assert_eq!(v.get("i").and_then(JsonValue::as_i64), Some(-9007199254740991));
    assert_eq!(v.get("z").and_then(JsonValue::as_usize), Some(0));
    assert_eq!(v.get("arr").and_then(JsonValue::as_array).map(|a| a.len()), Some(3));
    let roundtrip = parse_json(&v.to_json_string()).expect("roundtrip");
    assert_eq!(roundtrip, v);
}

#[test]
fn json_string_escapes_and_utf16_surrogate_pairs() {
    let raw = r#"{"a":"\"\\\/\b\f\n\r\t\u0041","emoji":"\uD83D\uDE80","lone_hi_next":"\uD800\u0042","lone_hi_end":"\uD800","lone_lo":"\uDC00"}"#;
    let v = parse_json(raw).expect("parse escapes");
    assert_eq!(
        v.get("a").and_then(JsonValue::as_str),
        Some("\"\\/\x08\x0c\n\r\tA")
    );
    assert_eq!(v.get("emoji").and_then(JsonValue::as_str), Some("🚀"));
    assert_eq!(
        v.get("lone_hi_next").and_then(JsonValue::as_str),
        Some("\u{FFFD}B")
    );
    assert_eq!(
        v.get("lone_hi_end").and_then(JsonValue::as_str),
        Some("\u{FFFD}")
    );
    assert_eq!(
        v.get("lone_lo").and_then(JsonValue::as_str),
        Some("\u{FFFD}")
    );

    // Control characters < 0x20 serialize as `\u00xx`
    let ctrl = JsonValue::Str("\x01\x08\x0c\n\r\t\"\\".to_string());
    let s = ctrl.to_json_string();
    assert!(s.contains("\\u0001"), "expected \\u0001 in {s}");
    assert_eq!(parse_json(&s).expect("reparse ctrl"), ctrl);
}

#[test]
fn json_rejects_malformed_inputs_and_depth_limit() {
    let bad_inputs = [
        "",
        "   ",
        "{}",
        "tru",
        "fals",
        "nul",
        "123 trailing",
        "\"unterminated",
        "\"raw\nnewline\"",
        "\"bad\\q\"",
        "\"\\u12\"",
        "\"\\uZZZZ\"",
        "[1, 2",
        "[1 2]",
        "{\"a\" 1}",
        "{\"a\": 1,}",
        "-",
        "1e",
    ];
    for input in bad_inputs {
        if input == "{}" {
            assert!(parse_json(input).is_ok());
            continue;
        }
        assert!(parse_json(input).is_err(), "expected error for `{input}`");
    }

    // Nesting depth > MAX_JSON_DEPTH (128) rejected for both arrays and objects
    let deep_arr = "[".repeat(130) + &"]".repeat(130);
    assert!(parse_json(&deep_arr).is_err());
    let deep_obj = "{\"a\":".repeat(130) + "0" + &"}".repeat(130);
    assert!(parse_json(&deep_obj).is_err());
}

#[test]
fn json_numeric_accessors_and_non_finite_serialization() {
    assert_eq!(JsonValue::Int(42).as_i64(), Some(42));
    assert_eq!(JsonValue::Int(-5).as_i64(), Some(-5));
    assert_eq!(JsonValue::Int(-5).as_usize(), None);
    assert_eq!(JsonValue::Float(10.0).as_i64(), Some(10));
    assert_eq!(JsonValue::Float(10.5).as_i64(), None);
    assert_eq!(JsonValue::Float(1e30).as_i64(), None);
    assert_eq!(JsonValue::Float(-1e30).as_i64(), None);
    assert_eq!(JsonValue::Float(f64::NAN).as_i64(), None);
    assert_eq!(JsonValue::Float(f64::INFINITY).as_i64(), None);

    assert_eq!(JsonValue::Float(f64::NAN).to_json_string(), "null");
    assert_eq!(JsonValue::Float(f64::INFINITY).to_json_string(), "null");
    assert_eq!(JsonValue::Float(f64::NEG_INFINITY).to_json_string(), "null");
}

#[test]
fn text_line_index_ascii_crlf_and_multibyte_utf16() {
    let text = "abc\r\né—日\n🦀x\n";
    let li = LineIndex::new(text);

    // Line 0: "abc"
    assert_eq!(li.line_text(text, 0), "abc");
    assert_eq!(li.offset_to_position(text, 2), Position { line: 0, character: 2 });
    assert_eq!(li.position_to_offset(text, Position { line: 0, character: 2 }), 2);

    // Line 1: "é—日" (2 + 3 + 3 = 8 UTF-8 bytes, 3 UTF-16 code units)
    assert_eq!(li.line_text(text, 1), "é—日");
    let sun_off = text.find('日').unwrap();
    let sun_pos = li.offset_to_position(text, sun_off);
    assert_eq!(sun_pos, Position { line: 1, character: 2 });
    assert_eq!(li.position_to_offset(text, sun_pos), sun_off);

    // Line 2: "🦀x" (🦀 is 4 UTF-8 bytes and 2 UTF-16 code units!)
    assert_eq!(li.line_text(text, 2), "🦀x");
    let x_off = text.find('x').unwrap();
    let x_pos = li.offset_to_position(text, x_off);
    assert_eq!(x_pos, Position { line: 2, character: 2 });
    assert_eq!(li.position_to_offset(text, x_pos), x_off);
}

#[test]
fn text_line_index_span_to_range_and_out_of_bounds_clamping() {
    let text = "ab\n😀cd\n";
    let li = LineIndex::new(text);

    // Point span expands to 1 character
    let pt = li.span_to_range(text, Span::new(0, 0));
    assert_eq!(pt.start, Position { line: 0, character: 0 });
    assert_eq!(pt.end, Position { line: 0, character: 1 });

    // Point span on '\n' does NOT cross newline
    let nl = li.span_to_range(text, Span::new(2, 2));
    assert_eq!(nl.start, nl.end);

    // Mid-UTF-8 byte offsets clamp safely to char boundaries
    let emoji_off = text.find('😀').unwrap();
    let clamped = li.span_to_range(text, Span::new(emoji_off + 1, emoji_off + 3));
    assert_eq!(clamped.start, Position { line: 1, character: 0 });
    assert_eq!(clamped.end, Position { line: 1, character: 2 });

    // Out-of-bounds line/col/offset never panics
    assert_eq!(li.line_text(text, 999), "");
    assert_eq!(li.position_to_offset(text, Position { line: 999, character: 50 }), text.len());
    assert_eq!(li.offset_to_position(text, 99999).line, 2);
}

#[test]
fn text_word_at_offset_identifiers_predicates_mutators_fields_qualifiers() {
    assert!(is_ident_char('a') && is_ident_char('_') && is_ident_char('?') && is_ident_char('!'));
    assert!(!is_ident_char('.') && !is_ident_char(':') && !is_ident_char('@'));

    let s = "x.empty? arr.push! @balance Shape::Circle std.text.string.split  😀foo";
    let w_pred = word_at_offset(s, s.find("empty?").unwrap() + 3).unwrap();
    assert_eq!(w_pred.word, "empty?");
    assert_eq!(w_pred.qualifier.as_deref(), Some("x"));

    let w_mut = word_at_offset(s, s.find("push!").unwrap() + 5).unwrap(); // end-of-word step-back
    assert_eq!(w_mut.word, "push!");
    assert_eq!(w_mut.qualifier.as_deref(), Some("arr"));

    let w_field = word_at_offset(s, s.find("@balance").unwrap()).unwrap();
    assert_eq!(w_field.word, "balance");
    assert!(w_field.is_field);

    let w_enum = word_at_offset(s, s.find("Circle").unwrap() + 2).unwrap();
    assert_eq!(w_enum.word, "Circle");
    assert_eq!(w_enum.qualifier.as_deref(), Some("Shape"));

    let w_std = word_at_offset(s, s.find("split").unwrap() + 1).unwrap();
    assert_eq!(w_std.word, "split");
    assert_eq!(w_std.qualifier.as_deref(), Some("std.text.string"));

    let w_emoji = word_at_offset(s, s.find("foo").unwrap()).unwrap();
    assert_eq!(w_emoji.word, "foo");
    assert!(w_emoji.qualifier.is_none());

    assert!(word_at_offset("", 0).is_none());
    assert!(word_at_offset("   ", 1).is_none());
    assert!(word_at_offset(" @ ", 1).is_none());
}

#[test]
fn text_uri_path_roundtrip_percent_encoding_and_windows() {
    assert_eq!(uri_to_path("http://example.com/a.dm"), None);
    assert_eq!(
        uri_to_path("file:///tmp/my%20dir/file%231.dm"),
        Some(PathBuf::from("/tmp/my dir/file#1.dm"))
    );
    assert_eq!(
        uri_to_path("file://localhost/tmp/demo.dm"),
        Some(PathBuf::from("/tmp/demo.dm"))
    );
    assert_eq!(
        uri_to_path("file:///C:/Users/dev/app.dm"),
        Some(PathBuf::from("C:/Users/dev/app.dm"))
    );

    let td = TempDirGuard::new("uri_roundtrip");
    let p = td.write_file("space dir/demo #1.dm", "module U\n");
    let uri = path_to_uri(&p);
    assert!(uri.starts_with("file:///"), "got {uri}");
    assert!(uri.contains("%20") && uri.contains("%23"), "expected percent-encoding: {uri}");
    assert_eq!(uri_to_path(&uri), Some(p.canonicalize().unwrap()));
}

#[test]
fn analysis_format_type_expr_and_fn_signature() {
    let src = r#"
module FmtDemo
pub verified total pure def compute[T: Equatable + Hashable, const N: UInt64](
  mut a: FixedArray[T, N],
  take b: Option[Int64] = nil,
  cb: Fn(Int64, StrView) -> Bool
) -> res: (Int64, any Printable)
  (0, 0)
end
extern_spec("libc", link: "c")
  def c_abs(x: Int32) -> Int32 as "abs"
end
"#;
    let prog = parse_str(src).expect("parse");
    let mut saw_fn = false;
    let mut saw_ext = false;
    for item in &prog.items {
        match &item.kind {
            ItemKind::Fn(f) if f.name == "compute" => {
                saw_fn = true;
                let sig = format_fn_signature(f);
                assert!(sig.contains("pub verified total pure def compute[T: Equatable + Hashable, const N: UInt64]"), "{sig}");
                assert!(sig.contains("mut a: FixedArray[T, N]"), "{sig}");
                assert!(sig.contains("take b: Option[Int64] = ..."), "{sig}");
                assert!(sig.contains("cb: Fn(Int64, StrView) -> Bool"), "{sig}");
                assert!(sig.contains("-> res: (Int64, any Printable)"), "{sig}");
                let ret_ty = format_type_expr(&f.ret.as_ref().unwrap().ty);
                assert_eq!(ret_ty, "(Int64, any Printable)");
            }
            ItemKind::ExternSpec(es) => {
                saw_ext = true;
                let sig = format_fn_signature(&es.methods[0]);
                assert!(sig.contains("def c_abs(x: Int32) -> Int32 as \"abs\""), "{sig}");
            }
            _ => {}
        }
    }
    assert!(saw_fn && saw_ext);
}

#[test]
fn std_catalog_loads_all_63_modules_and_reloads_once() {
    let mut empty = StdCatalog::load(None);
    assert!(empty.std_root.is_none());
    assert!(empty.modules.is_empty());

    empty.reload_if_needed(Some(workspace_std_root()));
    assert_eq!(empty.modules.len(), 68, "expected all 68 std modules");
    for (name, info) in &empty.modules {
        assert!(!info.summary.is_empty(), "empty summary for std.{name}");
        assert!(info.uri.starts_with("file:///"), "bad uri for std.{name}: {}", info.uri);
        assert!(info.path.is_file(), "missing path for std.{name}");
    }

    // Subsequent reload_if_needed does NOT overwrite already loaded catalog
    empty.reload_if_needed(Some(PathBuf::from("/nonexistent_dir_xyz")));
    assert_eq!(empty.modules.len(), 68);
}

// ============================================================================
// SECTION 2: JSON-RPC FRAMING & PROTOCOL LIFECYCLE (12 tests)
// ============================================================================

#[test]
fn rpc_framing_roundtrip_and_extra_headers() {
    // Multi-byte UTF-8 body ensures Content-Length counts bytes, not chars!
    let msg = JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("id", 1i64.into()),
        ("method", "test".into()),
        ("text", "café—日本語🚀".into()),
    ]);
    let body = msg.to_json_string();
    let wire = format!(
        "\r\nContent-Type: application/vscode-jsonrpc; charset=utf-8\r\ncontent-length: {}\n\n{}",
        body.len(),
        body
    );
    let mut cursor = Cursor::new(wire.into_bytes());
    let decoded = read_rpc_message(&mut cursor)
        .expect("read ok")
        .expect("some body");
    assert_eq!(parse_json(&decoded).expect("parse"), msg);
    assert_eq!(read_rpc_message(&mut cursor).expect("clean eof"), None);
}

struct TinyChunkReader {
    data: Vec<u8>,
    pos: usize,
    chunk: usize,
}

impl Read for TinyChunkReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let n = (self.data.len() - self.pos).min(self.chunk).min(buf.len());
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

#[test]
fn rpc_framing_partial_chunked_stream_reads() {
    let mut stream_bytes = Vec::new();
    stream_bytes.extend_from_slice(&frame_msg(&req_initialize(1i64.into(), JsonValue::obj(vec![]))));
    stream_bytes.extend_from_slice(&frame_msg(&notif_initialized()));
    stream_bytes.extend_from_slice(&frame_msg(&req_shutdown(2)));
    stream_bytes.extend_from_slice(&frame_msg(&notif_exit()));

    // Feed 1 byte at a time through BufReader to verify framing works across arbitrary splits
    let inner = TinyChunkReader {
        data: stream_bytes,
        pos: 0,
        chunk: 1,
    };
    let mut reader = BufReader::with_capacity(4, inner);
    let mut output = Vec::new();
    let mut server = LspServer::new(Some(workspace_std_root()));
    server.run(&mut reader, &mut output).expect("run 1-byte chunks");
    assert!(server.clean_exit());

    let replies = parse_all_frames(&output);
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0].get("id").and_then(JsonValue::as_i64), Some(1));
    assert_eq!(replies[1].get("id").and_then(JsonValue::as_i64), Some(2));
    assert_eq!(replies[1].get("result"), Some(&JsonValue::Null));
}

#[test]
fn rpc_framing_rejects_malformed_headers_and_truncated_body() {
    // Non-numeric Content-Length
    let mut c1 = Cursor::new(b"Content-Length: abc\r\n\r\n{}".as_slice());
    assert_eq!(read_rpc_message(&mut c1).unwrap_err().kind(), io::ErrorKind::InvalidData);

    // Oversized Content-Length (> 64MB)
    let mut c2 = Cursor::new(b"Content-Length: 999999999\r\n\r\n".as_slice());
    assert_eq!(read_rpc_message(&mut c2).unwrap_err().kind(), io::ErrorKind::InvalidData);

    // Missing Content-Length after other header
    let mut c3 = Cursor::new(b"X-Custom: 1\r\n\r\n{}".as_slice());
    assert_eq!(read_rpc_message(&mut c3).unwrap_err().kind(), io::ErrorKind::InvalidData);

    // Header line > 16KB
    let long_hdr = format!("X-Pad: {}\r\n\r\n", "a".repeat(20_000));
    let mut c4 = Cursor::new(long_hdr.into_bytes());
    assert_eq!(read_rpc_message(&mut c4).unwrap_err().kind(), io::ErrorKind::InvalidData);

    // Invalid UTF-8 in header
    let mut c5 = Cursor::new(b"Content-\xFF-Length: 2\r\n\r\n{}".as_slice());
    assert_eq!(read_rpc_message(&mut c5).unwrap_err().kind(), io::ErrorKind::InvalidData);

    // Invalid UTF-8 in body
    let mut c6 = Cursor::new(b"Content-Length: 2\r\n\r\n\xFF\xFE".as_slice());
    assert_eq!(read_rpc_message(&mut c6).unwrap_err().kind(), io::ErrorKind::InvalidData);

    // Truncated body
    let mut c7 = Cursor::new(b"Content-Length: 50\r\n\r\n{\"a\":1}".as_slice());
    assert_eq!(read_rpc_message(&mut c7).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);

    // Empty stream -> clean EOF None
    let mut c8 = Cursor::new(b"".as_slice());
    assert_eq!(read_rpc_message(&mut c8).unwrap(), None);
}

#[test]
fn lifecycle_initialize_capabilities_and_server_info() {
    let replies = run_session(vec![req_initialize("init-req-1".into(), JsonValue::obj(vec![]))]);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].get("jsonrpc").and_then(JsonValue::as_str), Some("2.0"));
    assert_eq!(replies[0].get("id").and_then(JsonValue::as_str), Some("init-req-1"));

    let res = replies[0].get("result").expect("result");
    let caps = res.get("capabilities").expect("capabilities");
    assert_eq!(caps.get("textDocumentSync").and_then(JsonValue::as_i64), Some(1));
    assert_eq!(caps.get("hoverProvider"), Some(&JsonValue::Bool(true)));
    assert_eq!(caps.get("definitionProvider"), Some(&JsonValue::Bool(true)));
    let triggers: Vec<&str> = caps
        .get("completionProvider")
        .unwrap()
        .get("triggerCharacters")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .filter_map(JsonValue::as_str)
        .collect();
    assert_eq!(triggers, vec![".", "@", ":"]);

    let info = res.get("serverInfo").expect("serverInfo");
    assert_eq!(info.get("name").and_then(JsonValue::as_str), Some("demantoid-lsp"));
    assert!(!info.get("version").and_then(JsonValue::as_str).unwrap().is_empty());
}

#[test]
fn lifecycle_initialize_discovers_std_from_root_uri_and_root_path() {
    let root_uri = path_to_uri(&repo_root());
    let src = "module M\nimport std.math\ndef main -> Int64 = abs_i64(-3)\n";

    // Via rootUri
    let (r1, _) = run_session_with_root(
        None,
        vec![
            req_initialize(1i64.into(), JsonValue::obj(vec![("rootUri", root_uri.into())])),
            notif_did_open("file:///tmp/root_uri_check.dm", src),
        ],
    );
    assert!(diag_array(&r1[1]).is_empty(), "expected 0 diags via rootUri: {:?}", r1[1]);

    // Via legacy rootPath
    let (r2, _) = run_session_with_root(
        None,
        vec![
            req_initialize(
                1i64.into(),
                JsonValue::obj(vec![("rootPath", repo_root().to_string_lossy().into_owned().into())]),
            ),
            notif_did_open("file:///tmp/root_path_check.dm", src),
        ],
    );
    assert!(diag_array(&r2[1]).is_empty(), "expected 0 diags via rootPath: {:?}", r2[1]);
}

#[test]
fn lifecycle_did_open_discovers_std_from_document_uri() {
    let fake_in_repo_uri = path_to_uri(&repo_root().join("programs").join("virtual_lsp_probe.dm"));
    let src = "module Probe\nimport std.core.bits\ndef main -> Int64 = popcount(7_u64).to_i64\n";
    let (replies, _) = run_session_with_root(
        None,
        vec![
            req_initialize(1i64.into(), JsonValue::obj(vec![])),
            notif_did_open(&fake_in_repo_uri, src),
        ],
    );
    assert!(
        diag_array(&replies[1]).is_empty(),
        "expected std auto-discovery from URI: {:?}",
        replies[1]
    );
}

#[test]
fn lifecycle_shutdown_then_exit_is_clean() {
    let (replies, server) = run_session_with_root(
        Some(workspace_std_root()),
        vec![
            req_initialize(1i64.into(), JsonValue::obj(vec![])),
            notif_initialized(),
            req_shutdown(2),
            notif_exit(),
        ],
    );
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[1].get("result"), Some(&JsonValue::Null));
    assert!(server.shutdown_requested());
    assert!(server.clean_exit());
}

#[test]
fn lifecycle_exit_without_shutdown_is_unclean() {
    let (replies, server) = run_session_with_root(
        Some(workspace_std_root()),
        vec![
            req_initialize(1i64.into(), JsonValue::obj(vec![])),
            notif_exit(),
            // Message after `exit` must never be processed
            req_shutdown(99),
        ],
    );
    assert_eq!(replies.len(), 1);
    assert!(!server.shutdown_requested());
    assert!(!server.clean_exit());
}

#[test]
fn lifecycle_post_shutdown_requests_rejected_notifications_ignored() {
    let (replies, server) = run_session_with_root(
        Some(workspace_std_root()),
        vec![
            req_initialize(1i64.into(), JsonValue::obj(vec![])),
            req_shutdown(2),
            // Notifications after shutdown must produce no reply
            notif_did_open("file:///tmp/after_sd.dm", "module X\n"),
            // Requests after shutdown must return -32600 InvalidRequest
            req_hover(3, "file:///tmp/after_sd.dm", 0, 0),
            req_definition(4, "file:///tmp/after_sd.dm", 0, 0),
            req_completion(5, "file:///tmp/after_sd.dm", 0, 0),
            notif_exit(),
        ],
    );
    assert!(server.clean_exit());
    assert_eq!(replies.len(), 5);
    for (idx, expected_id) in [(2, 3), (3, 4), (4, 5)] {
        assert_eq!(replies[idx].get("id").and_then(JsonValue::as_i64), Some(expected_id));
        assert_eq!(
            replies[idx].get("error").unwrap().get("code").and_then(JsonValue::as_i64),
            Some(-32600)
        );
    }
}

#[test]
fn lifecycle_unknown_method_returns_method_not_found() {
    let methods = [
        "textDocument/nonExistentC",
        "textDocument/nonExistentA",
        "textDocument/nonExistentB",
        "workspace/symbol",
        "custom/nonexistent",
    ];
    let mut msgs = vec![req_initialize(1i64.into(), JsonValue::obj(vec![]))];
    for (i, m) in methods.iter().enumerate() {
        msgs.push(JsonValue::obj(vec![
            ("jsonrpc", "2.0".into()),
            ("id", ((i + 10) as i64).into()),
            ("method", (*m).into()),
            ("params", JsonValue::obj(vec![])),
        ]));
    }
    let replies = run_session(msgs);
    assert_eq!(replies.len(), 1 + methods.len());
    for (i, m) in methods.iter().enumerate() {
        let err = replies[i + 1].get("error").expect("error object");
        assert_eq!(err.get("code").and_then(JsonValue::as_i64), Some(-32601));
        assert!(err.get("message").unwrap().as_str().unwrap().contains(m));
    }
}

#[test]
fn lifecycle_unknown_notifications_and_cancel_request_silent() {
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        JsonValue::obj(vec![
            ("jsonrpc", "2.0".into()),
            ("method", "$/cancelRequest".into()),
            ("params", JsonValue::obj(vec![("id", 99i64.into())])),
        ]),
        JsonValue::obj(vec![
            ("jsonrpc", "2.0".into()),
            ("method", "workspace/didChangeConfiguration".into()),
            ("params", JsonValue::obj(vec![])),
        ]),
        // Message without `method` (e.g. stray response) silently ignored
        JsonValue::obj(vec![("jsonrpc", "2.0".into()), ("id", 77i64.into()), ("result", JsonValue::Null)]),
        req_shutdown(2),
        notif_exit(),
    ]);
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0].get("id").and_then(JsonValue::as_i64), Some(1));
    assert_eq!(replies[1].get("id").and_then(JsonValue::as_i64), Some(2));
}

#[test]
fn lifecycle_malformed_json_body_recovers_cleanly() {
    let mut raw = Vec::new();
    // 1. Corrupt JSON inside a valid Content-Length frame
    let bad1 = "{not valid json";
    raw.extend_from_slice(format!("Content-Length: {}\r\n\r\n{bad1}", bad1.len()).as_bytes());
    // 2. Empty JSON body
    raw.extend_from_slice(b"Content-Length: 0\r\n\r\n");
    // 3. Valid initialize + shutdown + exit
    raw.extend_from_slice(&frame_msg(&req_initialize(42i64.into(), JsonValue::obj(vec![]))));
    raw.extend_from_slice(&frame_msg(&req_shutdown(43)));
    raw.extend_from_slice(&frame_msg(&notif_exit()));

    let mut reader = Cursor::new(raw);
    let mut output = Vec::new();
    let mut server = LspServer::new(Some(workspace_std_root()));
    server.run(&mut reader, &mut output).expect("server recovers");
    assert!(server.clean_exit());

    let replies = parse_all_frames(&output);
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0].get("id").and_then(JsonValue::as_i64), Some(42));
    assert_eq!(replies[1].get("id").and_then(JsonValue::as_i64), Some(43));
}

// ============================================================================
// SECTION 3: DOCUMENT SYNCHRONIZATION & LIVE DIAGNOSTICS (16 tests)
// ============================================================================

#[test]
fn sync_did_open_valid_module_zero_diagnostics() {
    let uri = "file:///tmp/valid_sync.dm";
    let src = r###"
module ValidSync
import std.math

struct Vec2
  x: Int64
  y: Int64
end

impl Vec2
  def manhattan -> Int64
    abs_i64(@x) + abs_i64(@y)
  end
end

def main -> Int64
  v = Vec2.new(x: -3, y: 4)
  v.manhattan
end
"###;
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
    ]);
    assert_eq!(replies[1].get("method").and_then(JsonValue::as_str), Some("textDocument/publishDiagnostics"));
    assert_eq!(replies[1].get("params").unwrap().get("uri").and_then(JsonValue::as_str), Some(uri));
    assert!(diag_array(&replies[1]).is_empty(), "got {:?}", replies[1]);
}

#[test]
fn sync_did_open_lexer_error_diagnostic() {
    let uri = "file:///tmp/lex_err.dm";
    let src = "module LexErr\ndef main -> Int64\n  s = \"unterminated\n  0\nend\n";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
    ]);
    let diags = diag_array(&replies[1]);
    assert!(!diags.is_empty(), "expected lexer error diagnostic");
    assert_eq!(diags[0].get("severity").and_then(JsonValue::as_i64), Some(1));
    assert_eq!(diags[0].get("source").and_then(JsonValue::as_str), Some("demantoid"));
    assert!(diags[0].get("range").is_some());
}

#[test]
fn sync_did_open_parser_error_diagnostic() {
    let uri = "file:///tmp/parse_err.dm";
    let src = "module ParseErr\ndef broken(x: Int64) -> Int64\n  if x > 0\n    1\n";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
    ]);
    let diags = diag_array(&replies[1]);
    assert!(!diags.is_empty(), "expected parser error diagnostic for missing `end`");
    assert_eq!(diags[0].get("severity").and_then(JsonValue::as_i64), Some(1));
}

#[test]
fn sync_did_open_type_error_mismatched_comparison_zero_eq_str() {
    let uri = "file:///tmp/type_err.dm";
    let src = r###"
module TypeErr
def main -> Int64
  if 0 == "0"
    return 1
  end
  0
end
"###;
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
    ]);
    let diags = diag_array(&replies[1]);
    assert!(
        !diags.is_empty(),
        "expected type error diagnostic for `0 == \"0\"`"
    );
    let msg = diags[0].get("message").unwrap().as_str().unwrap();
    assert!(
        msg.contains("Int64") || msg.contains("String") || msg.contains("compare") || msg.contains("type"),
        "unexpected diagnostic message: {msg}"
    );
}

#[test]
fn sync_did_open_mvs_view_in_struct_and_mut_aliasing_diagnostics() {
    let uri1 = "file:///tmp/mvs_view.dm";
    let bad_view = "module Mvs1\nstruct Bad\n  s: StrView\nend\n";
    let uri2 = "file:///tmp/mvs_alias.dm";
    let bad_alias = r###"
module Mvs2
def swap_two(mut a: Int64, mut b: Int64)
  tmp = a
  a = b
  b = tmp
end
def main -> Int64
  x = 1
  swap_two(mut x, mut x)
  x
end
"###;
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri1, bad_view),
        notif_did_open(uri2, bad_alias),
    ]);
    let d1 = diag_array(&replies[1]);
    assert!(!d1.is_empty(), "expected MVS view error");
    let m1 = d1[0].get("message").unwrap().as_str().unwrap();
    assert!(m1.contains("MVS") || m1.contains("view"), "got {m1}");

    let d2 = diag_array(&replies[2]);
    assert!(!d2.is_empty(), "expected MVS mut aliasing error");
    let m2 = d2[0].get("message").unwrap().as_str().unwrap();
    assert!(m2.contains("alias") || m2.contains("mut") || m2.contains("MVS"), "got {m2}");
}

#[test]
fn sync_did_open_no_alloc_violation_diagnostic() {
    let uri = "file:///tmp/noalloc_err.dm";
    let src = r###"
module NoAllocErr
no_alloc
def main -> Int64
  arr: Array[Int64] = [1, 2, 3]
  arr.len.to_i64
end
"###;
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
    ]);
    let diags = diag_array(&replies[1]);
    assert!(!diags.is_empty(), "expected no_alloc diagnostic");
    let msg = diags[0].get("message").unwrap().as_str().unwrap();
    assert!(msg.contains("no_alloc") || msg.contains("alloc"), "got {msg}");
}

#[test]
fn sync_did_open_unresolved_import_diagnostic() {
    let uri = "file:///tmp/bad_imp.dm";
    let src = "module BadImp\nimport does.not.exist_xyz\ndef main -> Int64 = 0\n";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
    ]);
    let diags = diag_array(&replies[1]);
    assert_eq!(diags.len(), 1);
    let msg = diags[0].get("message").unwrap().as_str().unwrap();
    assert!(msg.contains("cannot resolve import"), "got {msg}");
    let line = diags[0]
        .get("range")
        .unwrap()
        .get("start")
        .unwrap()
        .get("line")
        .unwrap()
        .as_i64();
    assert_eq!(line, Some(1));
}

#[test]
fn sync_did_open_broken_local_import_diagnostic() {
    let td = TempDirGuard::new("broken_local_imp");
    td.write_file("broken_dep.dm", "module BrokenDep\ndef bad(x: Int64 -> Int64\n");
    let main_path = td.write_file("app.dm", "module App\nimport broken_dep\ndef main -> Int64 = 0\n");
    let uri = path_to_uri(&main_path);

    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(&uri, &fs::read_to_string(&main_path).unwrap()),
    ]);
    let diags = diag_array(&replies[1]);
    assert!(!diags.is_empty(), "expected broken import diagnostic");
    let msg = diags[0].get("message").unwrap().as_str().unwrap();
    assert!(msg.contains("in import `broken_dep`"), "got {msg}");
}

#[test]
fn sync_did_change_error_then_fix_clears_diagnostics() {
    let uri = "file:///tmp/edit_cycle.dm";
    let v1 = "module EditCycle\ndef main -> Int64 = 42\n";
    let v2 = "module EditCycle\ndef main -> Int64 = \"wrong\"\n";
    let v3 = "module EditCycle\ndef main -> Int64 = 99\n";

    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, v1),
        notif_did_change(uri, 2, &[v2]),
        notif_did_change(uri, 3, &[v3]),
    ]);
    assert!(diag_array(&replies[1]).is_empty(), "v1 should be valid");
    assert!(!diag_array(&replies[2]).is_empty(), "v2 should report return type error");
    assert!(diag_array(&replies[3]).is_empty(), "v3 fix must clear diagnostics to []");
}

#[test]
fn sync_did_change_multiple_content_changes_uses_latest() {
    let uri = "file:///tmp/multi_changes.dm";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, "module MC\ndef main -> Int64 = 0\n"),
        notif_did_change(
            uri,
            2,
            &[
                "module MC\ndef broken(",
                "module MC\ndef main -> Int64 = 7\n",
            ],
        ),
    ]);
    assert!(diag_array(&replies[2]).is_empty(), "last contentChange is valid");
}

#[test]
fn sync_did_change_on_unopened_uri_initializes_doc() {
    let uri = "file:///tmp/unopened_change.dm";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_change(uri, 1, &["module Unopened\ndef greet -> Int64 = 123\n"]),
        req_hover(2, uri, 1, 5),
    ]);
    assert!(diag_array(&replies[1]).is_empty());
    assert!(hover_markdown(&replies[2]).contains("def greet -> Int64"));
}

#[test]
fn sync_did_save_reanalyzes_with_and_without_text() {
    let uri = "file:///tmp/save_demo.dm";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, "module SaveDemo\ndef main -> Int64 = 1\n"),
        notif_did_save(uri, None),
        notif_did_save(uri, Some("module SaveDemo\nstruct Bad\n  v: StrView\nend\n")),
    ]);
    assert_eq!(replies.len(), 4);
    assert!(diag_array(&replies[1]).is_empty());
    assert!(diag_array(&replies[2]).is_empty());
    assert!(!diag_array(&replies[3]).is_empty(), "didSave with bad text must publish error");
}

#[test]
fn sync_did_close_clears_diagnostics_and_evicts_doc() {
    let uri = "file:///tmp/close_demo.dm";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, "module CloseDemo\nstruct Bad\n  v: StrView\nend\n"),
        notif_did_close(uri),
        req_hover(2, uri, 1, 8),
        req_definition(3, uri, 1, 8),
        req_completion(4, uri, 1, 8),
    ]);
    assert!(!diag_array(&replies[1]).is_empty());
    assert!(diag_array(&replies[2]).is_empty(), "didClose must publish empty diagnostics");
    assert_eq!(replies[3].get("result"), Some(&JsonValue::Null));
    assert_eq!(replies[4].get("result"), Some(&JsonValue::Null));
    assert_eq!(replies[5].get("result"), Some(&JsonValue::Array(Vec::new())));
}

#[test]
fn sync_multi_document_isolation() {
    let uri_a = "file:///tmp/doc_a.dm";
    let uri_b = "file:///tmp/doc_b.dm";
    let src_a = "module DocA\ndef alpha_only -> Int64 = 1\n";
    let src_b = "module DocB\nstruct BadB\n  s: StrView\nend\n";

    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri_a, src_a),
        notif_did_open(uri_b, src_b),
        notif_did_close(uri_b),
        req_hover(2, uri_a, 1, 6),
        req_hover(3, uri_b, 1, 8),
    ]);
    assert!(diag_array(&replies[1]).is_empty());
    assert!(!diag_array(&replies[2]).is_empty());
    assert!(diag_array(&replies[3]).is_empty());
    assert!(hover_markdown(&replies[4]).contains("def alpha_only -> Int64"));
    assert_eq!(replies[5].get("result"), Some(&JsonValue::Null));
}

#[test]
fn sync_cfg_test_active_only_in_test_dm_files() {
    let src = r###"
module CfgTestDemo

#[cfg(test)]
struct OnlyInTestBad
  s: StrView
end

def main -> Int64 = 0
"###;
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open("file:///tmp/normal.dm", src),
        notif_did_open("file:///tmp/normal_test.dm", src),
    ]);
    assert!(
        diag_array(&replies[1]).is_empty(),
        "#[cfg(test)] item should be filtered out in normal.dm: {:?}",
        replies[1]
    );
    assert!(
        !diag_array(&replies[2]).is_empty(),
        "#[cfg(test)] item MUST be checked in *_test.dm"
    );
}

#[test]
fn sync_cfg_bench_active_only_in_bench_dm_files() {
    let src = r###"
module CfgBenchDemo

#[cfg(bench)]
struct OnlyInBenchBad
  s: StrView
end

def main -> Int64 = 0
"###;
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open("file:///tmp/normal.dm", src),
        notif_did_open("file:///tmp/normal_bench.dm", src),
    ]);
    assert!(
        diag_array(&replies[1]).is_empty(),
        "#[cfg(bench)] item should be filtered out in normal.dm: {:?}",
        replies[1]
    );
    assert!(
        !diag_array(&replies[2]).is_empty(),
        "#[cfg(bench)] item MUST be checked in *_bench.dm"
    );
}

#[test]
fn sync_diagnostics_utf16_column_accuracy_after_emoji() {
    let uri = "file:///tmp/utf16_diag.dm";
    // Line 2 has a 4-byte emoji (2 UTF-16 code units) in a comment or string before error token
    let src = "module U16Diag\ndef main -> Int64\n  s = \"😀\"; x = 0 == \"bad\"\n  0\nend\n";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
    ]);
    let diags = diag_array(&replies[1]);
    assert!(!diags.is_empty(), "expected type error after emoji");
    let start = diags[0].get("range").unwrap().get("start").unwrap();
    assert_eq!(start.get("line").and_then(JsonValue::as_i64), Some(2));
    // Verify character column is >= UTF-16 offset past `"😀"; ` (2 + 4 + 1 + 2 + 2 + 2 = 13)
    let col = start.get("character").and_then(JsonValue::as_i64).unwrap();
    assert!(col >= 12, "expected UTF-16 column after emoji, got {col}");
}

// ============================================================================
// SECTION 4: HOVER & GO-TO-DEFINITION NAVIGATION (16 tests)
// ============================================================================

#[test]
fn hover_verified_total_fn_with_contracts_and_modifiers() {
    let uri = "file:///tmp/hover_fn.dm";
    let src = r###"
module HoverFn

pub verified total def clamp_pos(x: Int64) -> res: Int64
  requires x >= 0
  ensures  res >= 0 && res <= 100
  if x > 100 then 100 else x end
end

def main -> Int64
  clamp_pos(42)
end
"###;
    let (line, col) = find_utf16_pos(src, "clamp_pos(42)");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_hover(2, uri, line, col + 2),
    ]);
    let md = hover_markdown(&replies[2]);
    assert!(md.contains("pub verified total def clamp_pos(x: Int64) -> res: Int64"), "{md}");
    assert!(md.contains("requires x >= 0"), "{md}");
    assert!(md.contains("ensures res >= 0 && res <= 100"), "{md}");
    assert!(md.contains("Formally `verified`"), "{md}");
    assert!(md.contains("`total`"), "{md}");
    assert!(replies[2].get("result").unwrap().get("range").is_some());
}

#[test]
fn hover_generic_struct_view_struct_and_invariants() {
    let uri = "file:///tmp/hover_struct.dm";
    let src = r###"
module HoverStruct

pub struct Account[T]
  owner: T
  balance: Int64
  invariant @balance >= 0
end

view struct SliceView
  text: StrView
end

def use_it(a: Account[Int64], v: SliceView) -> Int64
  a.balance
end
"###;
    let (l1, c1) = find_utf16_pos(src, "Account[Int64]");
    let (l2, c2) = find_utf16_pos(src, "SliceView)");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_hover(2, uri, l1, c1 + 1),
        req_hover(3, uri, l2, c2 + 1),
    ]);
    let md1 = hover_markdown(&replies[2]);
    assert!(md1.contains("pub struct Account[T]"), "{md1}");
    assert!(md1.contains("balance: Int64"), "{md1}");
    assert!(md1.contains("invariant @balance >= 0"), "{md1}");

    let md2 = hover_markdown(&replies[3]);
    assert!(md2.contains("view struct SliceView"), "{md2}");
    assert!(md2.contains("text: StrView"), "{md2}");
}

#[test]
fn hover_enum_and_enum_variants_unit_and_payload() {
    let uri = "file:///tmp/hover_enum.dm";
    let src = r###"
module HoverEnum

pub enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty

def area(s: Shape) -> Float64
  a = Shape::Empty
  b = Shape::Rect(3.0, 4.0)
  0.0
end
"###;
    let (l_en, c_en) = find_utf16_pos(src, "Shape)");
    let (l_u, c_u) = find_utf16_pos(src, "Shape::Empty");
    let (l_p, c_p) = find_utf16_pos(src, "Shape::Rect(3.0");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_hover(2, uri, l_en, c_en + 1),
        req_hover(3, uri, l_u, c_u + 8),
        req_hover(4, uri, l_p, c_p + 8),
    ]);
    let md_en = hover_markdown(&replies[2]);
    assert!(md_en.contains("pub enum Shape") && md_en.contains("Rect(Float64, Float64)"), "{md_en}");
    let md_u = hover_markdown(&replies[3]);
    assert!(md_u.contains("Shape::Empty") && md_u.contains("Variant of `enum Shape`"), "{md_u}");
    let md_p = hover_markdown(&replies[4]);
    assert!(md_p.contains("Shape::Rect(Float64, Float64)"), "{md_p}");
}

#[test]
fn hover_trait_normal_and_trait_alias() {
    let uri = "file:///tmp/hover_trait.dm";
    let src = r###"
module HoverTrait

pub trait Measurable
  def measure -> Int64
end

pub trait TagLike = Measurable + Equatable

def main -> Int64 = 0
"###;
    let (l1, c1) = find_utf16_pos(src, "Measurable +");
    let (l2, c2) = find_utf16_pos(src, "TagLike");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_hover(2, uri, l1, c1 + 2),
        req_hover(3, uri, l2, c2 + 2),
    ]);
    let md1 = hover_markdown(&replies[2]);
    assert!(md1.contains("pub trait Measurable") && md1.contains("def measure -> Int64"), "{md1}");
    let md2 = hover_markdown(&replies[3]);
    assert!(md2.contains("pub trait TagLike = Measurable + Equatable"), "{md2}");
}

#[test]
fn hover_type_alias_with_where_refinement_and_const() {
    let uri = "file:///tmp/hover_alias_const.dm";
    let src = r###"
module HoverAliasConst

pub type PosInt = Int64 where self > 0
pub const MAX_ITEMS: Int64 = 512

def use_both(x: PosInt) -> Int64
  x + MAX_ITEMS
end
"###;
    let (l1, c1) = find_utf16_pos(src, "PosInt)");
    let (l2, c2) = find_utf16_pos(src, "MAX_ITEMS\n");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_hover(2, uri, l1, c1 + 1),
        req_hover(3, uri, l2, c2 + 1),
    ]);
    let md1 = hover_markdown(&replies[2]);
    assert!(md1.contains("pub type PosInt = Int64 where self > 0"), "{md1}");
    let md2 = hover_markdown(&replies[3]);
    assert!(md2.contains("pub const MAX_ITEMS: Int64"), "{md2}");
}

#[test]
fn hover_impl_extend_and_extern_spec_methods() {
    let uri = "file:///tmp/hover_methods.dm";
    let src = r###"
module HoverMethods

struct Meter
  val: Int64
end

impl Meter
  def read_meter -> Int64 = @val
end

extend Int64
  def doubled_ext -> Int64 = self * 2
end

extern_spec("libc", link: "c")
  def c_abs_demo(x: Int32) -> Int32 as "abs"
end

def main -> Int64
  m = Meter.new(val: 5)
  a = m.read_meter
  b = a.doubled_ext
  c = trusted(reason: "demo") do c_abs_demo(-1_i32) end
  b + c.to_i64
end
"###;
    let (l1, c1) = find_utf16_pos(src, "read_meter\n");
    let (l2, c2) = find_utf16_pos(src, "doubled_ext\n");
    let (l3, c3) = find_utf16_pos(src, "c_abs_demo(-1");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_hover(2, uri, l1, c1 + 2),
        req_hover(3, uri, l2, c2 + 2),
        req_hover(4, uri, l3, c3 + 2),
    ]);
    let md1 = hover_markdown(&replies[2]);
    assert!(md1.contains("def read_meter -> Int64") && md1.contains("impl Meter"), "{md1}");
    let md2 = hover_markdown(&replies[3]);
    assert!(md2.contains("def doubled_ext -> Int64") && md2.contains("extend Int64"), "{md2}");
    let md3 = hover_markdown(&replies[4]);
    assert!(md3.contains("as \"abs\"") && md3.contains("extern_spec(\"libc\", link: \"c\")"), "{md3}");
}

#[test]
fn hover_fn_parameters_all_modes_and_at_field() {
    let uri = "file:///tmp/hover_params.dm";
    let src = r###"
module HoverParams

struct Bag
  count: Int64
end

impl Bag
  def add!(mut delta: Int64, take label: String, scale: Int64) -> Int64
    @count = @count + delta * scale
    @count
  end
end
"###;
    let (l_mut, c_mut) = find_utf16_pos(src, "delta *");
    let (l_sc, c_sc) = find_utf16_pos(src, "scale\n");
    let (l_tk, c_tk) = find_utf16_pos(src, "label: String");
    let (l_fld, c_fld) = find_utf16_pos(src, "@count\n");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_hover(2, uri, l_mut, c_mut + 1),
        req_hover(3, uri, l_sc, c_sc + 1),
        req_hover(4, uri, l_tk, c_tk + 1),
        req_hover(5, uri, l_fld, c_fld + 2),
    ]);
    assert!(hover_markdown(&replies[2]).contains("(param) mut delta: Int64"));
    assert!(hover_markdown(&replies[3]).contains("(param) scale: Int64"));
    assert!(hover_markdown(&replies[4]).contains("(param) take label: String"));
    let md_f = hover_markdown(&replies[5]);
    assert!(md_f.contains("@count: Int64") && md_f.contains("struct Bag"), "{md_f}");
}

#[test]
fn hover_local_imported_file_symbols() {
    let td = TempDirGuard::new("hover_local_imp");
    td.write_file(
        "geo.dm",
        r###"
module GeoLib
pub struct Point2D
  px: Int64
  py: Int64
end
pub enum Axis = Horiz | Vert(Int64)
pub def origin_sum(p: Point2D) -> Int64 = p.px + p.py
"###,
    );
    let main_src = r###"
module MainGeo
import geo

impl Point2D
  def get_px -> Int64
    @px
  end
end

def main -> Int64
  p = Point2D.new(px: 1, py: 2)
  a = Axis::Vert(5)
  origin_sum(p)
end
"###;
    let main_path = td.write_file("main.dm", main_src);
    let uri = path_to_uri(&main_path);

    let (l_st, c_st) = find_utf16_pos(main_src, "Point2D.new");
    let (l_fld, c_fld) = find_utf16_pos(main_src, "@px");
    let (l_var, c_var) = find_utf16_pos(main_src, "Vert(5)");
    let (l_fn, c_fn) = find_utf16_pos(main_src, "origin_sum(p)");

    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(&uri, main_src),
        req_hover(2, &uri, l_st, c_st + 2),
        req_hover(3, &uri, l_fld, c_fld + 1),
        req_hover(4, &uri, l_var, c_var + 1),
        req_hover(5, &uri, l_fn, c_fn + 2),
    ]);
    assert!(diag_array(&replies[1]).is_empty(), "diags: {:?}", replies[1]);
    assert!(hover_markdown(&replies[2]).contains("pub struct Point2D") && hover_markdown(&replies[2]).contains("GeoLib"));
    assert!(hover_markdown(&replies[3]).contains("@px: Int64"));
    assert!(hover_markdown(&replies[4]).contains("Axis::Vert(Int64)"));
    assert!(hover_markdown(&replies[5]).contains("pub def origin_sum(p: Point2D) -> Int64"));
}

#[test]
fn hover_std_modules_nested_and_unimported_fallback() {
    let uri = "file:///tmp/hover_std.dm";
    let src = r###"
module HoverStd
import std.core.bits

def main -> Int64
  x = std.math.abs_i64(-5)
  # unimported std symbol fallback: `is_pow2?` from std.core.bits
  y = is_pow2?(8_u64)
  0
end
"###;
    let (l_imp, c_imp) = find_utf16_pos(src, "bits\n");
    let (l_mod, c_mod) = find_utf16_pos(src, "math.abs_i64");
    let (l_fn, c_fn) = find_utf16_pos(src, "abs_i64(-5)");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_hover(2, uri, l_imp, c_imp + 1),
        req_hover(3, uri, l_mod, c_mod + 1),
        req_hover(4, uri, l_fn, c_fn + 2),
    ]);
    let md_imp = hover_markdown(&replies[2]);
    assert!(md_imp.contains("std.core.bits") && md_imp.contains("BitSet64"), "{md_imp}");
    let md_mod = hover_markdown(&replies[3]);
    assert!(md_mod.contains("std.math") && md_mod.contains("abs_i64"), "{md_mod}");
    let md_fn = hover_markdown(&replies[4]);
    assert!(md_fn.contains("abs_i64") && md_fn.contains("std.math"), "{md_fn}");
}

#[test]
fn hover_returns_null_on_whitespace_unknown_and_closed_doc() {
    let uri = "file:///tmp/hover_null.dm";
    let src = "module HoverNull\n\ndef main -> Int64\n  # totally_unknown_xyz_symbol\n  0\nend\n";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_hover(2, uri, 1, 0),    // blank line
        req_hover(3, uri, 3, 10),   // unknown symbol
        req_hover(4, uri, 999, 50), // out-of-bounds
        JsonValue::obj(vec![        // missing params
            ("jsonrpc", "2.0".into()),
            ("id", 5i64.into()),
            ("method", "textDocument/hover".into()),
        ]),
        req_hover(6, "file:///tmp/never_opened.dm", 0, 0),
    ]);
    for (offset, reply) in replies[2..=6].iter().enumerate() {
        assert_eq!(reply.get("result"), Some(&JsonValue::Null), "idx {}: {reply:?}", offset + 2);
    }
}

#[test]
fn definition_local_fn_struct_enum_trait_alias_const_nested_module() {
    let uri = "file:///tmp/def_local_all.dm";
    let src = "\
module DefLocalAll
const K_LIMIT: Int64 = 10
type Score = Int64
trait Scorable
  def score -> Int64
end
struct Player
  pts: Score
end
enum Mode = Fast | Slow
module InnerMod
  pub def inner_fn -> Int64 = K_LIMIT
end
def main(p: Player, m: Mode) -> Int64
  InnerMod.inner_fn + p.pts
end
";
    let (l_k, c_k) = find_utf16_pos(src, "K_LIMIT\n");
    let (l_t, c_t) = find_utf16_pos(src, "Score\n");
    let (l_p, c_p) = find_utf16_pos(src, "Player,");
    let (l_m, c_m) = find_utf16_pos(src, "Mode)");
    let (l_im, c_im) = find_utf16_pos(src, "InnerMod.inner_fn");
    let (l_if, c_if) = find_utf16_pos(src, "inner_fn +");

    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_definition(2, uri, l_k, c_k + 1),
        req_definition(3, uri, l_t, c_t + 1),
        req_definition(4, uri, l_p, c_p + 1),
        req_definition(5, uri, l_m, c_m + 1),
        req_definition(6, uri, l_im, c_im + 1),
        req_definition(7, uri, l_if, c_if + 1),
    ]);
    let line_of = |r: &JsonValue| -> Option<i64> {
        r.get("result")?.get("range")?.get("start")?.get("line")?.as_i64()
    };
    assert_eq!(line_of(&replies[2]), Some(1), "K_LIMIT on line 1");
    assert_eq!(line_of(&replies[3]), Some(2), "Score on line 2");
    assert_eq!(line_of(&replies[4]), Some(6), "Player on line 6");
    assert_eq!(line_of(&replies[5]), Some(9), "Mode on line 9");
    assert_eq!(line_of(&replies[6]), Some(10), "InnerMod on line 10");
    assert_eq!(line_of(&replies[7]), Some(11), "inner_fn on line 11");
}

#[test]
fn definition_impl_extend_extern_spec_and_fn_param() {
    let uri = "file:///tmp/def_methods_param.dm";
    let src = "\
module DefMethodsParam
struct Counter
  n: Int64
end
impl Counter
  def step_up -> Int64 = @n + 1
end
extend Int64
  def triple_me -> Int64 = self * 3
end
extern_spec(\"libc\", link: \"c\")
  def ext_abs(x: Int32) -> Int32 as \"abs\"
end
def compute(input_val: Int64) -> Int64
  c = Counter.new(n: input_val)
  c.step_up.triple_me
end
";
    let (l_param, c_param) = find_utf16_pos(src, "input_val)");
    let (l_impl, c_impl) = find_utf16_pos(src, "step_up.");
    let (l_ext, c_ext) = find_utf16_pos(src, "triple_me\n");
    let (l_c, c_c) = find_utf16_pos(src, "ext_abs(");

    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_definition(2, uri, l_param, c_param + 2),
        req_definition(3, uri, l_impl, c_impl + 2),
        req_definition(4, uri, l_ext, c_ext + 2),
        req_definition(5, uri, l_c, c_c + 2),
    ]);
    let line_of = |r: &JsonValue| -> Option<i64> {
        r.get("result")?.get("range")?.get("start")?.get("line")?.as_i64()
    };
    assert_eq!(line_of(&replies[2]), Some(13), "input_val param on line 13");
    assert_eq!(line_of(&replies[3]), Some(5), "step_up on line 5");
    assert_eq!(line_of(&replies[4]), Some(8), "triple_me on line 8");
    assert_eq!(line_of(&replies[5]), Some(11), "ext_abs on line 11");
}

#[test]
fn definition_at_field_and_enum_variant_local_and_imported() {
    let td = TempDirGuard::new("def_field_enum");
    let dep_path = td.write_file(
        "types.dm",
        "\
module TypesDep
pub struct RemoteBox
  secret: Int64
end
pub enum RemoteKind = Alpha | Beta(Int64)
",
    );
    let dep_uri = path_to_uri(&dep_path);
    let main_src = "\
module MainDef
import types

impl RemoteBox
  def reveal -> Int64
    @secret
  end
end

def main -> Int64
  k = RemoteKind::Beta(9)
  0
end
";
    let main_path = td.write_file("main.dm", main_src);
    let main_uri = path_to_uri(&main_path);

    let (l_fld, c_fld) = find_utf16_pos(main_src, "@secret");
    let (l_var, c_var) = find_utf16_pos(main_src, "Beta(9)");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(&main_uri, main_src),
        req_definition(2, &main_uri, l_fld, c_fld + 2),
        req_definition(3, &main_uri, l_var, c_var + 1),
    ]);
    assert_eq!(replies[2].get("result").unwrap().get("uri").and_then(JsonValue::as_str), Some(dep_uri.as_str()));
    assert_eq!(
        replies[2].get("result").unwrap().get("range").unwrap().get("start").unwrap().get("line").and_then(JsonValue::as_i64),
        Some(2)
    );
    assert_eq!(replies[3].get("result").unwrap().get("uri").and_then(JsonValue::as_str), Some(dep_uri.as_str()));
    assert_eq!(
        replies[3].get("result").unwrap().get("range").unwrap().get("start").unwrap().get("line").and_then(JsonValue::as_i64),
        Some(4)
    );
}

#[test]
fn definition_import_lines_std_and_local_files() {
    let td = TempDirGuard::new("def_imports");
    let helper_path = td.write_file("sub/helper.dm", "module SubHelper\npub def hi -> Int64 = 1\n");
    let helper_uri = path_to_uri(&helper_path);
    let main_src = "module App\nimport std.core.bits\nimport sub.helper\ndef main -> Int64 = hi\n";
    let main_path = td.write_file("app.dm", main_src);
    let main_uri = path_to_uri(&main_path);

    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(&main_uri, main_src),
        req_definition(2, &main_uri, 1, 14),
        req_definition(3, &main_uri, 2, 12),
    ]);
    let u_std = replies[2].get("result").unwrap().get("uri").unwrap().as_str().unwrap();
    assert!(u_std.ends_with("/std/core/bits.dm"), "got {u_std}");
    let u_loc = replies[3].get("result").unwrap().get("uri").unwrap().as_str().unwrap();
    assert_eq!(u_loc, helper_uri);
}

#[test]
fn definition_qualified_std_and_imported_symbols() {
    let td = TempDirGuard::new("def_qualified");
    let dep_path = td.write_file("calc.dm", "module Calc\npub def double_it(x: Int64) -> Int64 = x * 2\n");
    let dep_uri = path_to_uri(&dep_path);
    let main_src = "\
module MainQual
import calc
import std.core.bits

def main -> Int64
  a = calc.double_it(3)
  b = std.core.bits.rotl64(1_u64, 2_u64)
  # Unimported std catalog fallback
  c = std.math.abs_i64(-1)
  a
end
";
    let main_path = td.write_file("main.dm", main_src);
    let main_uri = path_to_uri(&main_path);

    let (l1, c1) = find_utf16_pos(main_src, "double_it(3)");
    let (l2, c2) = find_utf16_pos(main_src, "rotl64(");
    let (l3, c3) = find_utf16_pos(main_src, "abs_i64(");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(&main_uri, main_src),
        req_definition(2, &main_uri, l1, c1 + 2),
        req_definition(3, &main_uri, l2, c2 + 2),
        req_definition(4, &main_uri, l3, c3 + 2),
    ]);
    assert_eq!(replies[2].get("result").unwrap().get("uri").and_then(JsonValue::as_str), Some(dep_uri.as_str()));
    assert!(replies[3].get("result").unwrap().get("uri").unwrap().as_str().unwrap().ends_with("/std/core/bits.dm"));
    assert!(replies[4].get("result").unwrap().get("uri").unwrap().as_str().unwrap().ends_with("/std/math.dm"));
}

#[test]
fn definition_and_hover_survive_stale_ast_during_syntax_error() {
    let uri = "file:///tmp/stale_ast.dm";
    let valid = "\
module StaleAst
def keep_me(x: Int64) -> Int64 = x + 1
def main -> Int64
  keep_me(10)
end
";
    let broken = "\
module StaleAst
def keep_me(x: Int64) -> Int64 = x + 1
def main -> Int64
  keep_me(
";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, valid),
        notif_did_change(uri, 2, &[broken]),
        req_hover(2, uri, 3, 4),
        req_definition(3, uri, 3, 4),
    ]);
    assert!(diag_array(&replies[1]).is_empty());
    assert!(!diag_array(&replies[2]).is_empty(), "broken edit must emit diagnostic");
    assert!(hover_markdown(&replies[3]).contains("def keep_me(x: Int64) -> Int64"));
    assert_eq!(
        replies[4].get("result").unwrap().get("range").unwrap().get("start").unwrap().get("line").and_then(JsonValue::as_i64),
        Some(1)
    );
}

// ============================================================================
// SECTION 5: COMPLETION PROVIDER (12 tests)
// ============================================================================

#[test]
fn completion_import_std_all_63_modules_and_prefix_filtering() {
    let uri = "file:///tmp/comp_std.dm";
    let src = "\
module CompStd
import std.
import std.core.
import std.cr
import std.zzz_nonexistent.
";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_completion(2, uri, 1, 11),
        req_completion(3, uri, 2, 16),
        req_completion(4, uri, 3, 13),
        req_completion(5, uri, 4, 27),
    ]);

    let all_std = completion_labels(&replies[2]);
    assert_eq!(all_std.len(), 68, "expected all 68 std modules");
    assert!(all_std.contains(&"prelude") && all_std.contains(&"core.bits") && all_std.contains(&"net.ws"));

    let core_sub = completion_labels(&replies[3]);
    for expected in ["bits", "cpu", "endian", "checksum", "mem", "mmio", "simd"] {
        assert!(core_sub.contains(&expected), "missing `{expected}` in {core_sub:?}");
    }
    assert!(!core_sub.contains(&"core.bits"), "must strip parent segment prefix");

    let cr_sub = completion_labels(&replies[4]);
    assert!(cr_sub.contains(&"crypto") && cr_sub.contains(&"crypto.rand") && !cr_sub.contains(&"math"));

    let none_sub = completion_labels(&replies[5]);
    assert!(none_sub.is_empty(), "expected empty completion for nonexistent std prefix");
}

#[test]
fn completion_at_fields_inside_impl_with_prefix_and_fallback() {
    let uri = "file:///tmp/comp_at.dm";
    let valid = "\
module CompAt

struct Account
  balance: Int64
  bonus: Int64
  name: String
end

struct Other
  other_field: Int64
end

impl Account
  def check -> Int64
    @balance
  end
end

def outside -> Int64
  0
end
";
    let editing = valid
        .replace("@balance", "@b")
        .replace("  0\nend", "  @\nend");
    let (l_impl, c_impl) = find_utf16_pos(&editing, "@b\n");
    let (l_out, c_out) = find_utf16_pos(&editing, "  @\n");

    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, valid),
        notif_did_change(uri, 2, &[&editing]),
        req_completion(2, uri, l_impl, c_impl + 2),
        req_completion(3, uri, l_out, c_out + 3),
    ]);

    let impl_labels = completion_labels(&replies[3]);
    assert!(impl_labels.contains(&"balance") && impl_labels.contains(&"bonus"));
    assert!(!impl_labels.contains(&"name"), "prefix `@b` should filter out `name`");
    assert!(!impl_labels.contains(&"other_field"), "should only suggest target struct fields");

    // Outside impl, `@` falls back to all local struct fields
    let fallback_labels = completion_labels(&replies[4]);
    assert!(
        fallback_labels.contains(&"balance") && fallback_labels.contains(&"other_field"),
        "expected fallback fields: {fallback_labels:?}"
    );
}

#[test]
fn completion_at_fields_for_imported_struct_impl() {
    let td = TempDirGuard::new("comp_at_imported");
    td.write_file(
        "model.dm",
        "module Model\npub struct Item\n  sku: Int64\n  stock: Int64\nend\n",
    );
    let main_valid = "\
module MainModel
import model

impl Item
  def get_sku -> Int64
    @sku
  end
end
";
    let main_edit = main_valid.replace("@sku", "@s");
    let main_path = td.write_file("main.dm", main_valid);
    let uri = path_to_uri(&main_path);
    let (line, col) = find_utf16_pos(&main_edit, "@s\n");

    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(&uri, main_valid),
        notif_did_change(&uri, 2, &[&main_edit]),
        req_completion(2, &uri, line, col + 2),
    ]);
    let labels = completion_labels(&replies[3]);
    assert!(labels.contains(&"sku") && labels.contains(&"stock"), "got {labels:?}");
}

#[test]
fn completion_colon_colon_enum_variants_local_and_imported() {
    let td = TempDirGuard::new("comp_cc");
    td.write_file(
        "errs.dm",
        "module Errs\npub enum NetErr = Timeout | Refused(Int64) | Reset\n",
    );
    let main_valid = "\
module MainCc
import errs
enum Shape = Circle(Float64) | Cube(Float64) | Empty
def main -> Int64
  a = Shape::Empty
  b = NetErr::Timeout
  0
end
";
    let main_edit = main_valid
        .replace("Shape::Empty", "Shape::C")
        .replace("NetErr::Timeout", "NetErr::");
    let main_path = td.write_file("main.dm", main_valid);
    let uri = path_to_uri(&main_path);
    let (l1, c1) = find_utf16_pos(&main_edit, "Shape::C");
    let (l2, c2) = find_utf16_pos(&main_edit, "NetErr::");

    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(&uri, main_valid),
        notif_did_change(&uri, 2, &[&main_edit]),
        req_completion(2, &uri, l1, c1 + 8),
        req_completion(3, &uri, l2, c2 + 8),
    ]);

    let l_shape = completion_labels(&replies[3]);
    assert!(l_shape.contains(&"Circle") && l_shape.contains(&"Cube") && !l_shape.contains(&"Empty"));

    let l_err = completion_labels(&replies[4]);
    assert!(l_err.contains(&"Timeout") && l_err.contains(&"Refused") && l_err.contains(&"Reset"));
}

#[test]
fn completion_dot_std_module_members_flat_and_nested() {
    let uri = "file:///tmp/comp_std_dot.dm";
    let src = "\
module CompStdDot
def main -> Int64
  std.math.
  math.abs
  std.core.bits.
  std.text.string.sp
  0
end
";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_completion(2, uri, 2, 11),
        req_completion(3, uri, 3, 10),
        req_completion(4, uri, 4, 16),
        req_completion(5, uri, 5, 20),
    ]);
    assert!(completion_labels(&replies[2]).contains(&"abs_i64"));
    assert!(completion_labels(&replies[3]).contains(&"abs_i64"));
    assert!(completion_labels(&replies[4]).contains(&"rotl64"));
    assert!(completion_labels(&replies[5]).contains(&"split"));
}

#[test]
fn completion_dot_receiver_local_imported_extend_extern_and_builtins() {
    let td = TempDirGuard::new("comp_dot_recv");
    td.write_file(
        "ext.dm",
        "module ExtDep\npub struct S\n  v: Int64\nend\nimpl S\n  pub def remote_method -> Int64 = @v\nend\n",
    );
    let main_valid = "\
module MainDot
import ext
struct Local
  x: Int64
end
impl Local
  def local_method -> Int64 = @x
end
extend Int64
  def my_ext_m -> Int64 = self
end
extern_spec(\"libc\", link: \"c\")
  def my_c_m(x: Int32) -> Int32 as \"abs\"
end
def main -> Int64
  v = Local.new(x: 1)
  v.local_method
end
";
    let main_edit = main_valid.replace("v.local_method", "v.");
    let main_path = td.write_file("main.dm", main_valid);
    let uri = path_to_uri(&main_path);
    let (line, col) = find_utf16_pos(&main_edit, "v.");

    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(&uri, main_valid),
        notif_did_change(&uri, 2, &[&main_edit]),
        req_completion(2, &uri, line, col + 2),
    ]);
    let labels = completion_labels(&replies[3]);
    for expected in [
        "local_method",
        "remote_method",
        "my_ext_m",
        "my_c_m",
        "size",
        "empty?",
        "push!",
        "unwrap_or",
    ] {
        assert!(labels.contains(&expected), "missing `{expected}` in {labels:?}");
    }
}

#[test]
fn completion_general_keywords_builtin_types_and_local_items() {
    let uri = "file:///tmp/comp_general.dm";
    let src = "\
module CompGeneral
const MY_CONST: Int64 = 1
type MyAlias = Int64
trait MyTrait
  def t -> Int64
end
enum MyEnum = A | B
struct MyStruct
  my_fld: Int64
end
impl MyStruct
  def m -> Int64
    
    @my_fld
  end
end
def my_func -> Int64 = 0
";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_completion(2, uri, 12, 4), // blank line inside `impl MyStruct`
    ]);
    let labels = completion_labels(&replies[2]);
    for expected in [
        "@my_fld",
        "MY_CONST",
        "MyAlias",
        "MyTrait",
        "MyEnum",
        "MyStruct",
        "my_func",
        "verified",
        "Int64",
        "std.math",
        "abs_i64",
    ] {
        assert!(labels.contains(&expected), "missing `{expected}` in general completion");
    }
}

#[test]
fn completion_general_prefix_filtering() {
    let uri = "file:///tmp/comp_prefix.dm";
    let valid = "\
module CompPrefix
def my_special_helper -> Int64 = 1
def main -> Int64
  my_special_helper
end
";
    let editing = "\
module CompPrefix
def my_special_helper -> Int64 = 1
def main -> Int64
  ver
  Int
  my_sp
end
";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, valid),
        notif_did_change(uri, 2, &[editing]),
        req_completion(2, uri, 3, 5),
        req_completion(3, uri, 4, 5),
        req_completion(4, uri, 5, 7),
    ]);
    let l_ver = completion_labels(&replies[3]);
    assert!(l_ver.contains(&"verified") && !l_ver.contains(&"struct"));

    let l_int = completion_labels(&replies[4]);
    assert!(l_int.contains(&"Int64") && l_int.contains(&"Int32") && !l_int.contains(&"Bool"));

    let l_sp = completion_labels(&replies[5]);
    assert!(l_sp.contains(&"my_special_helper") && !l_sp.contains(&"main"));
}

#[test]
fn completion_predicate_and_mutator_suffixes() {
    let uri = "file:///tmp/comp_ruby_suffix.dm";
    let valid = "\
module CompRubySuffix
struct Flag
  ok: Bool
end
impl Flag
  def valid? -> Bool = @ok
  def reset!
    @ok = false
  end
end
def main -> Int64
  f = Flag.new(ok: true)
  0
end
";
    let edit = valid.replace("  0\n", "  f.val\n  f.res\n  0\n");
    let (l1, c1) = find_utf16_pos(&edit, "f.val");
    let (l2, c2) = find_utf16_pos(&edit, "f.res");

    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, valid),
        notif_did_change(uri, 2, &[&edit]),
        req_completion(2, uri, l1, c1 + 5),
        req_completion(3, uri, l2, c2 + 5),
    ]);
    assert!(completion_labels(&replies[3]).contains(&"valid?"));
    assert!(completion_labels(&replies[4]).contains(&"reset!"));
}

#[test]
fn completion_after_multibyte_utf8_and_emoji_surrogate_pairs() {
    let uri = "file:///tmp/comp_utf8.dm";
    let src = "\
module CompUtf8
enum Tok = Num(Int64) | StrTok
struct Holder
  item: Int64
end
impl Holder
  def f -> Int64
    # 🚀@i
    # —Tok::
    # 日std.math.ab
    @item
  end
end
";
    let (l1, c1) = find_utf16_pos(src, "@i\n");
    let (l2, c2) = find_utf16_pos(src, "Tok::\n");
    let (l3, c3) = find_utf16_pos(src, "std.math.ab\n");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_completion(2, uri, l1, c1 + 2),
        req_completion(3, uri, l2, c2 + 5),
        req_completion(4, uri, l3, c3 + 11),
    ]);
    assert!(completion_labels(&replies[2]).contains(&"item"));
    assert!(completion_labels(&replies[3]).contains(&"Num"));
    assert!(completion_labels(&replies[4]).contains(&"abs_i64"));
}

#[test]
fn completion_deduplicates_labels_across_sources() {
    let uri = "file:///tmp/comp_dedup.dm";
    let src = "\
module CompDedup
import std.math
def abs_i64(x: Int64) -> Int64 = x
def main -> Int64
  abs_
end
";
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, src),
        req_completion(2, uri, 4, 6),
    ]);
    let labels = completion_labels(&replies[2]);
    let unique: HashSet<&str> = labels.iter().copied().collect();
    assert_eq!(labels.len(), unique.len(), "duplicate completion labels found: {labels:?}");
    assert!(unique.contains("abs_i64"));
}

#[test]
fn completion_on_unopened_doc_and_missing_params_returns_empty() {
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        req_completion(2, "file:///tmp/does_not_exist.dm", 0, 0),
        JsonValue::obj(vec![
            ("jsonrpc", "2.0".into()),
            ("id", 3i64.into()),
            ("method", "textDocument/completion".into()),
        ]),
    ]);
    assert!(completion_labels(&replies[1]).is_empty());
    assert!(completion_labels(&replies[2]).is_empty());
}

// ============================================================================
// SECTION 6: INCOMPLETE CODE RESILIENCE & REAL `dm lsp` SUBPROCESS E2E (10 tests)
// ============================================================================

#[test]
fn resilience_incomplete_mid_keystroke_snippets_no_panic() {
    let catalog = StdCatalog::load(Some(workspace_std_root()));
    let snippets = [
        "x.",
        "foo(",
        "match x\n  when ",
        "struct Foo\n  a: ",
        "import std.",
        "Shape::",
        "def f(x: ",
        "verified total def",
        "impl S\n  @",
        "s = \"unterminated #{",
        "r#\"unterminated",
        "1 + ",
        "if x",
        "for i in ",
        "extern_spec(",
    ];
    for (idx, snip) in snippets.iter().enumerate() {
        let mut doc = DocState::new(format!("file:///tmp/snip_{idx}.dm"), (*snip).to_string());
        let _diags = doc.analyze(&catalog);
        let li = LineIndex::new(snip);
        let end_pos = li.offset_to_position(snip, snip.len());
        let _ = compute_hover(&doc, end_pos, &catalog);
        let _ = compute_definition(&doc, end_pos, &catalog);
        let comp = compute_completion(&doc, end_pos, &catalog);
        assert!(comp.as_array().is_some(), "snippet `{snip}` must return completion array");
    }
}

#[test]
fn resilience_empty_whitespace_and_comment_only_files() {
    let cases = ["", "   \n\t\r\n  ", "# just comments\n# —😀\n"];
    for (i, text) in cases.iter().enumerate() {
        let uri = format!("file:///tmp/empty_{i}.dm");
        let replies = run_session(vec![
            req_initialize(1i64.into(), JsonValue::obj(vec![])),
            notif_did_open(&uri, text),
            req_hover(2, &uri, 0, 0),
            req_definition(3, &uri, 0, 0),
            req_completion(4, &uri, 0, 0),
            req_hover(5, &uri, 50, 50),
            req_completion(6, &uri, 50, 50),
        ]);
        assert_eq!(replies[2].get("result"), Some(&JsonValue::Null));
        assert_eq!(replies[3].get("result"), Some(&JsonValue::Null));
        assert!(replies[4].get("result").unwrap().as_array().is_some());
        assert_eq!(replies[5].get("result"), Some(&JsonValue::Null));
        assert!(replies[6].get("result").unwrap().as_array().is_some());
    }
}

#[test]
fn resilience_rapid_did_change_editing_sequence() {
    let uri = "file:///tmp/rapid_edits.dm";
    let final_src = "\
module RapidEdits
import std.math

struct Point
  x: Int64
  y: Int64
end

def main -> Int64
  p = Point.new(x: -4, y: 7)
  abs_i64(p.x) + p.y
end
";
    let mut msgs = vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, ""),
    ];
    let step = (final_src.len() / 35).max(1);
    let mut version = 2i64;
    let mut req_id = 10i64;
    let mut cut = step;
    while cut < final_src.len() {
        let mut boundary = cut;
        while boundary < final_src.len() && !final_src.is_char_boundary(boundary) {
            boundary += 1;
        }
        let prefix = &final_src[..boundary];
        let li = LineIndex::new(prefix);
        let pos = li.offset_to_position(prefix, prefix.len());
        msgs.push(notif_did_change(uri, version, &[prefix]));
        msgs.push(req_completion(req_id, uri, pos.line as i64, pos.character as i64));
        req_id += 1;
        msgs.push(req_hover(req_id, uri, pos.line as i64, pos.character as i64));
        req_id += 1;
        version += 1;
        cut += step;
    }
    msgs.push(notif_did_change(uri, version, &[final_src]));
    msgs.push(req_shutdown(999));
    msgs.push(notif_exit());

    let (replies, server) = run_session_with_root(Some(workspace_std_root()), msgs);
    assert!(server.clean_exit());
    // Second-to-last reply is publishDiagnostics for the completed final_src
    let final_diag_msg = &replies[replies.len() - 2];
    assert_eq!(
        final_diag_msg.get("method").and_then(JsonValue::as_str),
        Some("textDocument/publishDiagnostics")
    );
    assert!(diag_array(final_diag_msg).is_empty(), "final completed file must have 0 diagnostics");
}

#[test]
fn resilience_large_document_300_functions_fast() {
    let uri = "file:///tmp/large_300.dm";
    let mut src = String::from("module Large300\n\n");
    for i in 0..300 {
        src.push_str(&format!("def fn_{i}(x: Int64) -> Int64\n  x + {i}\nend\n\n"));
    }
    src.push_str("def main -> Int64\n  fn_299(1)\nend\n");

    let (line, col) = find_utf16_pos(&src, "fn_299(1)");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, &src),
        req_hover(2, uri, line, col + 2),
        req_definition(3, uri, line, col + 2),
        req_completion(4, uri, line, col + 5),
    ]);
    assert!(diag_array(&replies[1]).is_empty());
    assert!(hover_markdown(&replies[2]).contains("def fn_299(x: Int64) -> Int64"));
    assert_eq!(
        replies[3].get("result").unwrap().get("uri").and_then(JsonValue::as_str),
        Some(uri)
    );
    assert!(completion_labels(&replies[4]).contains(&"fn_299"));
}

#[test]
fn resilience_hostile_utf8_emoji_and_truncation_sweep() {
    let catalog = StdCatalog::load(Some(workspace_std_root()));
    let rich = "\
module HostileUtf8
# 日本語コメント — 😀🚀🦀
enum E = A(Int64) | B
def f(x: Int64) -> String
  \"café #{x} 🚀\"
end
";
    let boundaries: Vec<usize> = rich.char_indices().map(|(i, _)| i).collect();
    let step = (boundaries.len() / 30).max(1);
    for &b in boundaries.iter().step_by(step) {
        let slice = &rich[..b];
        let mut doc = DocState::new("file:///tmp/trunc_utf8.dm".to_string(), slice.to_string());
        let _ = doc.analyze(&catalog);
        let li = LineIndex::new(slice);
        let end = li.offset_to_position(slice, slice.len());
        let _ = compute_hover(&doc, end, &catalog);
        let _ = compute_definition(&doc, end, &catalog);
        assert!(compute_completion(&doc, end, &catalog).as_array().is_some());
    }
}

#[test]
fn transport_os_pipe_streaming_full_session() {
    let (client_to_srv_r, mut client_to_srv_w) = io::pipe().expect("create req pipe");
    let (srv_to_client_r, mut srv_to_client_w) = io::pipe().expect("create resp pipe");
    let std_root = workspace_std_root();

    let srv_thread = thread::spawn(move || {
        let mut reader = BufReader::new(client_to_srv_r);
        let mut server = LspServer::new(Some(std_root));
        server.run(&mut reader, &mut srv_to_client_w).expect("pipe server run");
        server.clean_exit()
    });

    let mut client_reader = BufReader::new(srv_to_client_r);
    let read_one = |r: &mut BufReader<io::PipeReader>| -> JsonValue {
        let body = read_rpc_message(r).expect("read rpc").expect("message");
        parse_json(&body).expect("json")
    };

    // Interactive request/response lockstep over real OS pipes
    write_rpc_message(&mut client_to_srv_w, &req_initialize(1i64.into(), JsonValue::obj(vec![]))).unwrap();
    let init_r = read_one(&mut client_reader);
    assert_eq!(init_r.get("id").and_then(JsonValue::as_i64), Some(1));

    let uri = "file:///tmp/pipe_demo.dm";
    let src = "module PipeDemo\nimport std.math\ndef main -> Int64 = abs_i64(-9)\n";
    write_rpc_message(&mut client_to_srv_w, &notif_did_open(uri, src)).unwrap();
    let diag_r = read_one(&mut client_reader);
    assert!(diag_array(&diag_r).is_empty());

    write_rpc_message(&mut client_to_srv_w, &req_hover(2, uri, 2, 22)).unwrap();
    let hov_r = read_one(&mut client_reader);
    assert!(hover_markdown(&hov_r).contains("abs_i64"));

    write_rpc_message(&mut client_to_srv_w, &req_shutdown(3)).unwrap();
    let sd_r = read_one(&mut client_reader);
    assert_eq!(sd_r.get("result"), Some(&JsonValue::Null));

    write_rpc_message(&mut client_to_srv_w, &notif_exit()).unwrap();
    drop(client_to_srv_w);
    assert!(srv_thread.join().expect("server thread join"), "expected clean_exit == true");
}

/// Run a real `dm lsp` subprocess if built in `target/{debug,release}/dm`, otherwise
/// run the exact same JSON-RPC stream through an OS-pipe `LspServer` thread.
fn run_dm_lsp_subprocess(messages: &[JsonValue]) -> (Vec<JsonValue>, i32) {
    let mut payload = Vec::new();
    for m in messages {
        payload.extend_from_slice(&frame_msg(m));
    }

    if let Some(dm) = find_dm_binary() {
        let mut child = Command::new(&dm)
            .current_dir(repo_root())
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn dm lsp");
        child
            .stdin
            .as_mut()
            .expect("stdin")
            .write_all(&payload)
            .expect("write stdin");
        let output = child.wait_with_output().expect("wait dm lsp");
        let code = output.status.code().unwrap_or(-1);
        let frames = parse_all_frames(&output.stdout);
        return (frames, code);
    }

    // Fallback when `demantoid-lsp` tests are run standalone before `demantoid-cli` is built
    let mut reader = Cursor::new(payload);
    let mut out = Vec::new();
    let mut server = LspServer::new(Some(workspace_std_root()));
    server.run(&mut reader, &mut out).expect("fallback server run");
    let code = if server.clean_exit() { 0 } else { 1 };
    (parse_all_frames(&out), code)
}

#[test]
fn subprocess_dm_lsp_full_lifecycle_hover_def_comp() {
    let uri = "file:///tmp/subproc_full.dm";
    let src_ok = "\
module SubprocFull
import std.math

def helper(n: Int64) -> Int64 = abs_i64(n)

def main -> Int64
  helper(-12)
end
";
    let src_bad = "module SubprocFull\ndef main -> Int64 = 0 == \"0\"\n";

    let (frames, exit_code) = run_dm_lsp_subprocess(&[
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_initialized(),
        notif_did_open(uri, src_ok),
        req_hover(2, uri, 6, 4),
        req_definition(3, uri, 6, 4),
        req_completion(4, uri, 6, 4),
        notif_did_change(uri, 2, &[src_bad]),
        notif_did_change(uri, 3, &[src_ok]),
        req_shutdown(5),
        notif_exit(),
    ]);

    assert_eq!(exit_code, 0, "clean shutdown+exit must return exit code 0");
    assert_eq!(frames.len(), 8);
    assert!(diag_array(&frames[1]).is_empty());
    assert!(hover_markdown(&frames[2]).contains("def helper(n: Int64) -> Int64"));
    assert_eq!(
        frames[3].get("result").unwrap().get("range").unwrap().get("start").unwrap().get("line").and_then(JsonValue::as_i64),
        Some(3)
    );
    assert!(completion_labels(&frames[4]).contains(&"helper"));
    assert!(!diag_array(&frames[5]).is_empty(), "mismatched comparison must emit diagnostic");
    assert!(diag_array(&frames[6]).is_empty(), "fixing code must clear diagnostic");
    assert_eq!(frames[7].get("result"), Some(&JsonValue::Null));
}

#[test]
fn subprocess_dm_lsp_exit_without_shutdown_returns_exit_code_1() {
    let (frames, exit_code) = run_dm_lsp_subprocess(&[
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_exit(),
    ]);
    assert_eq!(frames.len(), 1);
    assert_eq!(exit_code, 1, "exit without shutdown must return exit code 1 per LSP 3.17");
}

#[test]
fn subprocess_dm_lsp_unknown_method_and_post_shutdown_errors() {
    let (frames, exit_code) = run_dm_lsp_subprocess(&[
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        JsonValue::obj(vec![
            ("jsonrpc", "2.0".into()),
            ("id", 2i64.into()),
            ("method", "textDocument/nonExistentMethod".into()),
            ("params", JsonValue::obj(vec![])),
        ]),
        req_shutdown(3),
        req_hover(4, "file:///tmp/x.dm", 0, 0),
        notif_exit(),
    ]);
    assert_eq!(exit_code, 0);
    assert_eq!(frames.len(), 4);
    assert_eq!(
        frames[1].get("error").unwrap().get("code").and_then(JsonValue::as_i64),
        Some(-32601)
    );
    assert_eq!(frames[2].get("result"), Some(&JsonValue::Null));
    assert_eq!(
        frames[3].get("error").unwrap().get("code").and_then(JsonValue::as_i64),
        Some(-32600)
    );
}

#[test]
fn subprocess_dm_lsp_utf8_diagnostics_and_local_import_on_disk() {
    let td = TempDirGuard::new("subproc_disk");
    let lib_path = td.write_file(
        "mylib.dm",
        "module MyLib\n# 🚀 library\npub def answer -> Int64 = 42\n",
    );
    let lib_uri = path_to_uri(&lib_path);
    let app_src = "\
module MyApp
import mylib
# 日本語 — 🚀
def main -> Int64
  answer
end
";
    let app_path = td.write_file("app.dm", app_src);
    let app_uri = path_to_uri(&app_path);

    let (line, col) = find_utf16_pos(app_src, "answer");
    let (frames, exit_code) = run_dm_lsp_subprocess(&[
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(&app_uri, app_src),
        req_definition(2, &app_uri, line, col + 2),
        req_hover(3, &app_uri, line, col + 2),
        notif_did_close(&app_uri),
        req_shutdown(4),
        notif_exit(),
    ]);
    assert_eq!(exit_code, 0);
    assert!(diag_array(&frames[1]).is_empty(), "diags: {:?}", frames[1]);
    assert_eq!(
        frames[2].get("result").unwrap().get("uri").and_then(JsonValue::as_str),
        Some(lib_uri.as_str())
    );
    assert!(hover_markdown(&frames[3]).contains("pub def answer -> Int64"));
    assert!(diag_array(&frames[4]).is_empty());
}

#[test]
fn derive_methods_completion_hover_and_zero_diagnostics() {
    let uri = "file:///tmp/derive_lsp.dm";
    let clean_src = "\
module DeriveLsp

#[derive(Equatable, Comparable, Hashable, Debug, Default, Clone)]
struct Pt
  x: Int64
  y: Int64
end

def main -> Int64
  a = Pt(x: 1, y: 2)
  b = Pt.default
  _ok = a == b || a < b
  _s = a.inspect
  0
end
";
    let editing_src = clean_src.replace("  0\n", "  a.\n  0\n");
    let (line, col) = find_utf16_pos(&editing_src, "a.\n");
    let replies = run_session(vec![
        req_initialize(1i64.into(), JsonValue::obj(vec![])),
        notif_did_open(uri, clean_src),
        notif_did_change(uri, 2, &[editing_src.as_str()]),
        req_completion(2, uri, line, col + 2),
    ]);
    assert!(
        diag_array(&replies[1]).is_empty(),
        "clean derive document must have 0 diagnostics, got: {:?}",
        replies[1]
    );
    let labels = completion_labels(&replies[3]);
    for expected in ["equals?", "compare", "hash64", "inspect", "clone"] {
        assert!(
            labels.contains(&expected),
            "expected derived method `{expected}` in dot completion, got: {labels:?}"
        );
    }
}
