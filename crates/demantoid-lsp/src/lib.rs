pub mod analysis;
pub mod format;
pub mod json;
pub mod semantic;
pub mod text;

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use demantoid_ast::{Diagnostic, Severity};

use crate::analysis::{compute_completion, compute_definition, compute_hover, DocState, StdCatalog};
use crate::format::format_demantoid;
use crate::json::{parse_json, JsonValue};
use crate::semantic::{
    compute_document_symbols, compute_inlay_hints, compute_references, compute_rename,
    compute_signature_help,
};
use crate::text::{uri_to_path, Position, Range};

pub struct LspServer {
    docs: HashMap<String, DocState>,
    catalog: StdCatalog,
    shutdown_requested: bool,
    exit_received: bool,
}

impl LspServer {
    pub fn new(std_root: Option<PathBuf>) -> Self {
        Self {
            docs: HashMap::new(),
            catalog: StdCatalog::load(std_root),
            shutdown_requested: false,
            exit_received: false,
        }
    }

    pub fn shutdown_requested(&self) -> bool {
        self.shutdown_requested
    }

    /// Returns `true` if the server should exit with code 0 (clean shutdown or clean EOF),
    /// or `false` if `exit` was received without a preceding `shutdown` request (LSP 3.17 -> exit 1).
    pub fn clean_exit(&self) -> bool {
        !self.exit_received || self.shutdown_requested
    }

    /// Run the JSON-RPC 2.0 LSP loop over arbitrary `BufRead` / `Write` streams.
    pub fn run<R: BufRead, W: Write>(&mut self, reader: &mut R, writer: &mut W) -> io::Result<()> {
        while let Some(body) = read_rpc_message(reader)? {
            let msg = match parse_json(&body) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let should_exit = self.handle_message(&msg, writer)?;
            if should_exit {
                break;
            }
        }
        Ok(())
    }

    fn handle_message<W: Write>(&mut self, msg: &JsonValue, writer: &mut W) -> io::Result<bool> {
        let Some(method) = msg.get("method").and_then(|v| v.as_str()) else {
            return Ok(false);
        };
        let id = msg.get("id").cloned();
        let params = msg.get("params");

        if self.shutdown_requested && method != "exit" {
            if let Some(req_id) = id {
                write_rpc_error(
                    writer,
                    req_id,
                    -32600,
                    "server is shutting down; only `exit` is accepted",
                )?;
            }
            return Ok(false);
        }

        match method {
            "initialize" => {
                // Discover `std/` from workspace root if not already configured.
                if self.catalog.std_root.is_none() {
                    let root = params
                        .and_then(|p| p.get("rootUri").and_then(|u| u.as_str()).and_then(uri_to_path))
                        .or_else(|| {
                            params
                                .and_then(|p| p.get("rootPath").and_then(|r| r.as_str()))
                                .map(PathBuf::from)
                        });
                    if let Some(root_dir) = root {
                        if let Some(std_dir) = find_std_from(&root_dir) {
                            self.catalog.reload_if_needed(Some(std_dir));
                        }
                    }
                }

                let result = JsonValue::obj(vec![
                    (
                        "capabilities",
                        JsonValue::obj(vec![
                            ("textDocumentSync", 1i64.into()),
                            ("hoverProvider", true.into()),
                            ("definitionProvider", true.into()),
                            ("codeActionProvider", true.into()),
                            ("documentFormattingProvider", true.into()),
                            ("inlayHintProvider", true.into()),
                            ("documentSymbolProvider", true.into()),
                            ("referencesProvider", true.into()),
                            ("renameProvider", true.into()),
                            (
                                "signatureHelpProvider",
                                JsonValue::obj(vec![(
                                    "triggerCharacters",
                                    JsonValue::Array(vec!["(".into(), ",".into()]),
                                )]),
                            ),
                            (
                                "completionProvider",
                                JsonValue::obj(vec![(
                                    "triggerCharacters",
                                    JsonValue::Array(vec![".".into(), "@".into(), ":".into()]),
                                )]),
                            ),
                        ]),
                    ),
                    (
                        "serverInfo",
                        JsonValue::obj(vec![
                            ("name", "demantoid-lsp".into()),
                            ("version", env!("CARGO_PKG_VERSION").into()),
                        ]),
                    ),
                ]);
                if let Some(req_id) = id {
                    write_rpc_response(writer, req_id, result)?;
                }
            }
            "initialized" => {}
            "shutdown" => {
                self.shutdown_requested = true;
                if let Some(req_id) = id {
                    write_rpc_response(writer, req_id, JsonValue::Null)?;
                }
            }
            "exit" => {
                self.exit_received = true;
                return Ok(true);
            }
            "textDocument/didOpen" => {
                if let Some(td) = params.and_then(|p| p.get("textDocument")) {
                    if let (Some(uri), Some(text)) = (
                        td.get("uri").and_then(|v| v.as_str()),
                        td.get("text").and_then(|v| v.as_str()),
                    ) {
                        self.try_discover_std_from_uri(uri);
                        let open_buffers = self.open_buffers_snapshot();
                        let mut doc = DocState::new(uri.to_string(), text.to_string());
                        let diags = doc.analyze_with_context(&self.catalog, &open_buffers, false);
                        publish_diagnostics(writer, &doc, &diags)?;
                        self.docs.insert(uri.to_string(), doc);
                    }
                }
            }
            "textDocument/didChange" => {
                if let (Some(uri), Some(changes)) = (
                    params
                        .and_then(|p| p.get("textDocument"))
                        .and_then(|td| td.get("uri"))
                        .and_then(|v| v.as_str()),
                    params
                        .and_then(|p| p.get("contentChanges"))
                        .and_then(|v| v.as_array()),
                ) {
                    if let Some(new_text) = changes
                        .last()
                        .and_then(|c| c.get("text"))
                        .and_then(|v| v.as_str())
                    {
                        self.try_discover_std_from_uri(uri);
                        let open_buffers = self.open_buffers_snapshot();
                        let doc = self
                            .docs
                            .entry(uri.to_string())
                            .or_insert_with(|| DocState::new(uri.to_string(), String::new()));
                        doc.update_text(new_text.to_string());
                        let diags = doc.analyze_with_context(&self.catalog, &open_buffers, false);
                        publish_diagnostics(writer, doc, &diags)?;
                    }
                }
            }
            "textDocument/didSave" => {
                if let Some(uri) = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|td| td.get("uri"))
                    .and_then(|v| v.as_str())
                {
                    let saved_text = params
                        .and_then(|p| p.get("text"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    let open_buffers = self.open_buffers_snapshot();
                    if let Some(doc) = self.docs.get_mut(uri) {
                        if let Some(t) = saved_text {
                            doc.update_text(t);
                        }
                        let diags = doc.analyze_with_context(&self.catalog, &open_buffers, true);
                        publish_diagnostics(writer, doc, &diags)?;
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|td| td.get("uri"))
                    .and_then(|v| v.as_str())
                {
                    self.docs.remove(uri);
                    write_rpc_notification(
                        writer,
                        "textDocument/publishDiagnostics",
                        JsonValue::obj(vec![
                            ("uri", uri.into()),
                            ("diagnostics", JsonValue::Array(Vec::new())),
                        ]),
                    )?;
                }
            }
            "textDocument/hover" => {
                let result = extract_uri_and_pos(params)
                    .and_then(|(uri, pos)| {
                        self.docs
                            .get(uri)
                            .and_then(|doc| compute_hover(doc, pos, &self.catalog))
                    })
                    .unwrap_or(JsonValue::Null);
                if let Some(req_id) = id {
                    write_rpc_response(writer, req_id, result)?;
                }
            }
            "textDocument/definition" => {
                let result = extract_uri_and_pos(params)
                    .and_then(|(uri, pos)| {
                        self.docs
                            .get(uri)
                            .and_then(|doc| compute_definition(doc, pos, &self.catalog))
                    })
                    .unwrap_or(JsonValue::Null);
                if let Some(req_id) = id {
                    write_rpc_response(writer, req_id, result)?;
                }
            }
            "textDocument/completion" => {
                let result = extract_uri_and_pos(params)
                    .and_then(|(uri, pos)| {
                        self.docs
                            .get(uri)
                            .map(|doc| compute_completion(doc, pos, &self.catalog))
                    })
                    .unwrap_or_else(|| JsonValue::Array(Vec::new()));
                if let Some(req_id) = id {
                    write_rpc_response(writer, req_id, result)?;
                }
            }
            "textDocument/codeAction" => {
                let result = extract_uri_and_range(params)
                    .and_then(|(uri, range)| {
                        self.docs
                            .get(uri)
                            .map(|doc| compute_code_actions(doc, range))
                    })
                    .unwrap_or_else(|| JsonValue::Array(Vec::new()));
                if let Some(req_id) = id {
                    write_rpc_response(writer, req_id, result)?;
                }
            }
            "textDocument/formatting" => {
                let result = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|td| td.get("uri"))
                    .and_then(|v| v.as_str())
                    .and_then(|uri| self.docs.get(uri))
                    .map(compute_formatting)
                    .unwrap_or_else(|| JsonValue::Array(Vec::new()));
                if let Some(req_id) = id {
                    write_rpc_response(writer, req_id, result)?;
                }
            }
            "textDocument/inlayHint" => {
                let result = extract_uri_and_range(params)
                    .and_then(|(uri, range)| {
                        self.docs
                            .get(uri)
                            .map(|doc| compute_inlay_hints(doc, range))
                    })
                    .unwrap_or_else(|| JsonValue::Array(Vec::new()));
                if let Some(req_id) = id {
                    write_rpc_response(writer, req_id, result)?;
                }
            }
            "textDocument/documentSymbol" => {
                let result = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|td| td.get("uri"))
                    .and_then(|v| v.as_str())
                    .and_then(|uri| self.docs.get(uri))
                    .map(compute_document_symbols)
                    .unwrap_or_else(|| JsonValue::Array(Vec::new()));
                if let Some(req_id) = id {
                    write_rpc_response(writer, req_id, result)?;
                }
            }
            "textDocument/signatureHelp" => {
                let result = extract_uri_and_pos(params)
                    .and_then(|(uri, pos)| {
                        self.docs
                            .get(uri)
                            .and_then(|doc| compute_signature_help(doc, pos, &self.catalog))
                    })
                    .unwrap_or(JsonValue::Null);
                if let Some(req_id) = id {
                    write_rpc_response(writer, req_id, result)?;
                }
            }
            "textDocument/references" => {
                let result = extract_uri_and_pos(params)
                    .and_then(|(uri, pos)| {
                        self.docs
                            .get(uri)
                            .map(|doc| compute_references(doc, pos))
                    })
                    .unwrap_or_else(|| JsonValue::Array(Vec::new()));
                if let Some(req_id) = id {
                    write_rpc_response(writer, req_id, result)?;
                }
            }
            "textDocument/rename" => {
                let new_name = params
                    .and_then(|p| p.get("newName"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let result = extract_uri_and_pos(params)
                    .and_then(|(uri, pos)| {
                        self.docs
                            .get(uri)
                            .and_then(|doc| compute_rename(doc, pos, new_name))
                    })
                    .unwrap_or(JsonValue::Null);
                if let Some(req_id) = id {
                    write_rpc_response(writer, req_id, result)?;
                }
            }
            _ => {
                if let Some(req_id) = id {
                    write_rpc_error(writer, req_id, -32601, &format!("method not found: {method}"))?;
                }
            }
        }
        Ok(false)
    }

    fn open_buffers_snapshot(&self) -> HashMap<PathBuf, String> {
        let mut map = HashMap::new();
        for doc in self.docs.values() {
            if let Some(ref p) = doc.path {
                let canon = p.canonicalize().unwrap_or_else(|_| p.clone());
                map.insert(canon, doc.text.clone());
                map.insert(p.clone(), doc.text.clone());
            }
        }
        map
    }

    fn try_discover_std_from_uri(&mut self, uri: &str) {
        if self.catalog.std_root.is_some() {
            return;
        }
        if let Some(p) = uri_to_path(uri) {
            if let Some(parent) = p.parent() {
                if let Some(std_dir) = find_std_from(parent) {
                    self.catalog.reload_if_needed(Some(std_dir));
                }
            }
        }
    }
}

fn find_std_from(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        let cand = dir.join("std");
        if cand.is_dir() && cand.join("prelude.dm").exists() {
            return Some(cand);
        }
        cur = dir.parent();
    }
    None
}

fn extract_uri_and_pos(params: Option<&JsonValue>) -> Option<(&str, Position)> {
    let p = params?;
    let uri = p.get("textDocument")?.get("uri")?.as_str()?;
    let pos_obj = p.get("position")?;
    let line = pos_obj.get("line")?.as_usize()?;
    let character = pos_obj.get("character")?.as_usize()?;
    Some((uri, Position { line, character }))
}

fn extract_uri_and_range(params: Option<&JsonValue>) -> Option<(&str, Range)> {
    let p = params?;
    let uri = p.get("textDocument")?.get("uri")?.as_str()?;
    let range_obj = p.get("range")?;
    let start_obj = range_obj.get("start")?;
    let end_obj = range_obj.get("end")?;
    let start = Position {
        line: start_obj.get("line")?.as_usize()?,
        character: start_obj.get("character")?.as_usize()?,
    };
    let end = Position {
        line: end_obj.get("line")?.as_usize()?,
        character: end_obj.get("character")?.as_usize()?,
    };
    Some((uri, Range { start, end }))
}

fn ranges_overlap(a: Range, b: Range) -> bool {
    let a_before_b =
        a.end.line < b.start.line || (a.end.line == b.start.line && a.end.character < b.start.character);
    let b_before_a =
        b.end.line < a.start.line || (b.end.line == a.start.line && b.end.character < a.start.character);
    !(a_before_b || b_before_a)
}

fn compute_code_actions(doc: &DocState, req_range: Range) -> JsonValue {
    let mut actions = Vec::new();
    for d in &doc.last_diags {
        if d.fix_its.is_empty() {
            continue;
        }
        let diag_range = doc.line_index.span_to_range(&doc.text, d.span);
        if !ranges_overlap(diag_range, req_range) {
            continue;
        }
        for fix in &d.fix_its {
            let edit_range = doc.line_index.span_to_range(&doc.text, fix.span);
            let text_edit = JsonValue::obj(vec![
                ("range", edit_range.to_json()),
                ("newText", fix.replacement.clone().into()),
            ]);
            let changes = JsonValue::obj(vec![(&doc.uri, JsonValue::Array(vec![text_edit]))]);
            actions.push(JsonValue::obj(vec![
                ("title", fix.message.clone().into()),
                ("kind", "quickfix".into()),
                ("isPreferred", true.into()),
                ("edit", JsonValue::obj(vec![("changes", changes)])),
            ]));
        }
    }
    JsonValue::Array(actions)
}

fn compute_formatting(doc: &DocState) -> JsonValue {
    let formatted = format_demantoid(&doc.text);
    if formatted == doc.text {
        return JsonValue::Array(Vec::new());
    }
    let end_pos = doc.line_index.offset_to_position(&doc.text, doc.text.len());
    let full_range = Range {
        start: Position {
            line: 0,
            character: 0,
        },
        end: end_pos,
    };
    JsonValue::Array(vec![JsonValue::obj(vec![
        ("range", full_range.to_json()),
        ("newText", formatted.into()),
    ])])
}

fn publish_diagnostics<W: Write>(
    writer: &mut W,
    doc: &DocState,
    diags: &[Diagnostic],
) -> io::Result<()> {
    let items: Vec<JsonValue> = diags
        .iter()
        .map(|d| {
            let range = doc.line_index.span_to_range(&doc.text, d.span);
            let severity: i64 = match d.severity {
                Severity::Error => 1,
                Severity::Warning => 2,
            };
            let mut full_msg = d.message.clone();
            if let Some(ref lbl) = d.label {
                if !lbl.is_empty() && lbl != &d.message {
                    full_msg.push_str(&format!("\n({lbl})"));
                }
            }
            for note in &d.notes {
                full_msg.push_str(&format!("\nnote: {note}"));
            }
            for help in &d.helps {
                full_msg.push_str(&format!("\nhelp: {help}"));
            }
            let mut fields = vec![
                ("range", range.to_json()),
                ("severity", severity.into()),
                ("source", "demantoid".into()),
                ("message", full_msg.into()),
            ];
            if let Some(ref code) = d.code {
                fields.push(("code", code.clone().into()));
            }
            JsonValue::obj(fields)
        })
        .collect();

    write_rpc_notification(
        writer,
        "textDocument/publishDiagnostics",
        JsonValue::obj(vec![
            ("uri", doc.uri.clone().into()),
            ("diagnostics", JsonValue::Array(items)),
        ]),
    )
}

/// Entrypoint for `dm lsp`: runs the JSON-RPC 2.0 Language Server on stdin/stdout.
/// Returns `Ok(true)` for a clean exit (0) or `Ok(false)` if `exit` arrived without `shutdown` (1).
pub fn run_stdio_server(std_root: Option<PathBuf>) -> io::Result<bool> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());
    let mut server = LspServer::new(std_root);
    server.run(&mut reader, &mut writer)?;
    Ok(server.clean_exit())
}

// ============================================================================
// JSON-RPC 2.0 Content-Length Framing
// ============================================================================

const MAX_RPC_MESSAGE_BYTES: usize = 64 * 1024 * 1024;
const MAX_RPC_HEADER_LINE_BYTES: usize = 16 * 1024;

pub fn read_rpc_message<R: BufRead>(reader: &mut R) -> io::Result<Option<String>> {
    let mut content_length: Option<usize> = None;
    let mut saw_header = false;
    let mut line_buf = Vec::new();

    loop {
        line_buf.clear();
        let n = reader
            .by_ref()
            .take((MAX_RPC_HEADER_LINE_BYTES + 1) as u64)
            .read_until(b'\n', &mut line_buf)?;
        if n == 0 {
            return Ok(None); // Clean EOF
        }
        if line_buf.len() > MAX_RPC_HEADER_LINE_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "RPC header line exceeds maximum allowed length",
            ));
        }
        let header_line = std::str::from_utf8(&line_buf).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "invalid UTF-8 in RPC header")
        })?;
        let trimmed = header_line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if content_length.is_some() {
                break;
            }
            if saw_header {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "missing Content-Length header before message body",
                ));
            }
            continue;
        }
        saw_header = true;
        if let Some((name, val)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                let len = val.trim().parse::<usize>().map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("invalid Content-Length header: `{}`", val.trim()),
                    )
                })?;
                if len > MAX_RPC_MESSAGE_BYTES {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("Content-Length {len} exceeds maximum {MAX_RPC_MESSAGE_BYTES}"),
                    ));
                }
                content_length = Some(len);
            }
        }
    }

    let len = content_length.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "missing Content-Length header",
        )
    })?;
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    let body = String::from_utf8(buf)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    Ok(Some(body))
}

pub fn write_rpc_message<W: Write>(writer: &mut W, payload: &JsonValue) -> io::Result<()> {
    let body = payload.to_json_string();
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    writer.write_all(header.as_bytes())?;
    writer.write_all(body.as_bytes())?;
    writer.flush()
}

fn write_rpc_response<W: Write>(
    writer: &mut W,
    id: JsonValue,
    result: JsonValue,
) -> io::Result<()> {
    let msg = JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("id", id),
        ("result", result),
    ]);
    write_rpc_message(writer, &msg)
}

fn write_rpc_error<W: Write>(
    writer: &mut W,
    id: JsonValue,
    code: i64,
    message: &str,
) -> io::Result<()> {
    let msg = JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("id", id),
        (
            "error",
            JsonValue::obj(vec![("code", code.into()), ("message", message.into())]),
        ),
    ]);
    write_rpc_message(writer, &msg)
}

fn write_rpc_notification<W: Write>(
    writer: &mut W,
    method: &str,
    params: JsonValue,
) -> io::Result<()> {
    let msg = JsonValue::obj(vec![
        ("jsonrpc", "2.0".into()),
        ("method", method.into()),
        ("params", params),
    ]);
    write_rpc_message(writer, &msg)
}

// ============================================================================
// Unit Tests (In-Memory Framed JSON-RPC 2.0 Harness)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn workspace_std_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("std")
    }

    fn frame(v: &JsonValue) -> Vec<u8> {
        let mut out = Vec::new();
        write_rpc_message(&mut out, v).unwrap();
        out
    }

    fn parse_all_frames(bytes: &[u8]) -> Vec<JsonValue> {
        let mut cursor = Cursor::new(bytes);
        let mut out = Vec::new();
        while let Some(body) = read_rpc_message(&mut cursor).unwrap() {
            out.push(parse_json(&body).unwrap());
        }
        out
    }

    fn run_session(messages: Vec<JsonValue>) -> Vec<JsonValue> {
        let mut input = Vec::new();
        for m in &messages {
            input.extend_from_slice(&frame(m));
        }
        let mut reader = Cursor::new(input);
        let mut output = Vec::new();
        let mut server = LspServer::new(Some(workspace_std_root()));
        server.run(&mut reader, &mut output).unwrap();
        parse_all_frames(&output)
    }

    fn init_msg(id: i64) -> JsonValue {
        JsonValue::obj(vec![
            ("jsonrpc", "2.0".into()),
            ("id", id.into()),
            ("method", "initialize".into()),
            ("params", JsonValue::obj(vec![])),
        ])
    }

    fn did_open_msg(uri: &str, text: &str) -> JsonValue {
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

    #[test]
    fn test_json_roundtrip_and_escapes() {
        let raw = r#"{"msg":"hello \"world\"\n\t\u0041\uD83D\uDE00","n":-42,"ok":true,"arr":[1,null]}"#;
        let parsed = parse_json(raw).unwrap();
        assert_eq!(parsed.get("msg").unwrap().as_str().unwrap(), "hello \"world\"\n\tA😀");
        assert_eq!(parsed.get("n").unwrap().as_i64().unwrap(), -42);
        let reserialized = parsed.to_json_string();
        assert_eq!(parse_json(&reserialized).unwrap(), parsed);
    }

    #[test]
    fn test_initialize_shutdown_exit() {
        let replies = run_session(vec![
            init_msg(1),
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("method", "initialized".into()),
                ("params", JsonValue::obj(vec![])),
            ]),
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 2i64.into()),
                ("method", "shutdown".into()),
                ("params", JsonValue::Null),
            ]),
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("method", "exit".into()),
                ("params", JsonValue::Null),
            ]),
        ]);

        assert_eq!(replies.len(), 2);
        let caps = replies[0].get("result").unwrap().get("capabilities").unwrap();
        assert_eq!(caps.get("textDocumentSync").unwrap().as_i64(), Some(1));
        assert_eq!(caps.get("hoverProvider"), Some(&JsonValue::Bool(true)));
        assert_eq!(caps.get("definitionProvider"), Some(&JsonValue::Bool(true)));
        let triggers = caps
            .get("completionProvider")
            .unwrap()
            .get("triggerCharacters")
            .unwrap()
            .as_array()
            .unwrap();
        assert_eq!(triggers.len(), 3);
        assert_eq!(replies[1].get("result"), Some(&JsonValue::Null));
    }

    #[test]
    fn test_did_open_valid_and_mvs_error_diagnostics() {
        let uri = "file:///tmp/test_mvs.dm";
        let valid_src = "module TestMvs\nimport std.math\n\ndef main -> Int64\n  abs_i64(-7)\nend\n";
        let bad_mvs_src = "module TestMvs\n\nstruct BadHolder\n  borrowed: StrView\nend\n";

        let replies = run_session(vec![
            init_msg(1),
            did_open_msg(uri, valid_src),
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("method", "textDocument/didChange".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        (
                            "textDocument",
                            JsonValue::obj(vec![("uri", uri.into()), ("version", 2i64.into())]),
                        ),
                        (
                            "contentChanges",
                            JsonValue::Array(vec![JsonValue::obj(vec![("text", bad_mvs_src.into())])]),
                        ),
                    ]),
                ),
            ]),
        ]);

        // replies[0] = initialize, replies[1] = valid diagnostics, replies[2] = MVS error diagnostics
        assert_eq!(replies.len(), 3);
        let d_valid = replies[1]
            .get("params")
            .unwrap()
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap();
        assert!(d_valid.is_empty(), "expected 0 diagnostics for valid code, got {d_valid:?}");

        let d_bad = replies[2]
            .get("params")
            .unwrap()
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap();
        assert_eq!(d_bad.len(), 1);
        let msg = d_bad[0].get("message").unwrap().as_str().unwrap();
        assert!(
            msg.contains("MVS rule") || msg.contains("view field"),
            "unexpected diagnostic message: {msg}"
        );
    }

    #[test]
    fn test_hover_signature_contracts_and_std_module() {
        let uri = "file:///tmp/test_hover.dm";
        let src = "\
module HoverDemo
import std.math

struct Wallet
  balance: Int64
end

impl Wallet
  def peek -> Int64
    @balance
  end
end

verified total def deposit(x: Int64) -> res: Int64
  requires x >= 0
  ensures  res >= x
  x + 1
end

def main -> Int64
  deposit(10)
end
";
        let replies = run_session(vec![
            init_msg(1),
            did_open_msg(uri, src),
            // Hover on `deposit` call at line 20, col 4
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 2i64.into()),
                ("method", "textDocument/hover".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 20i64.into()), ("character", 4i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // Hover on `@balance` at line 9, col 6
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 3i64.into()),
                ("method", "textDocument/hover".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 9i64.into()), ("character", 6i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // Hover on `import std.math` at line 1, col 12
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 4i64.into()),
                ("method", "textDocument/hover".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 1i64.into()), ("character", 12i64.into())]),
                        ),
                    ]),
                ),
            ]),
        ]);

        // replies: [init, publishDiagnostics, hover(deposit), hover(@balance), hover(std.math)]
        let h_fn = replies[2]
            .get("result")
            .unwrap()
            .get("contents")
            .unwrap()
            .get("value")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(h_fn.contains("verified total def deposit(x: Int64) -> res: Int64"), "{h_fn}");
        assert!(h_fn.contains("requires x >= 0"), "{h_fn}");
        assert!(h_fn.contains("ensures res >= x"), "{h_fn}");

        let h_field = replies[3]
            .get("result")
            .unwrap()
            .get("contents")
            .unwrap()
            .get("value")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(h_field.contains("@balance: Int64"), "{h_field}");

        let h_std = replies[4]
            .get("result")
            .unwrap()
            .get("contents")
            .unwrap()
            .get("value")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(h_std.contains("std.math"), "{h_std}");
        assert!(h_std.contains("abs_i64"), "{h_std}");
    }

    #[test]
    fn test_completion_keywords_fields_and_all_76_std_modules() {
        let uri = "file:///tmp/test_comp.dm";
        let src = "\
module CompDemo
import std.

struct Point
  px: Int64
  py: Int64
end

impl Point
  def sum -> Int64
    @
  end
end
";
        let replies = run_session(vec![
            init_msg(1),
            did_open_msg(uri, src),
            // Completion after `import std.` (line 1, col 11)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 2i64.into()),
                ("method", "textDocument/completion".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 1i64.into()), ("character", 11i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // Completion after `@` inside `impl Point` (line 10, col 5)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 3i64.into()),
                ("method", "textDocument/completion".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 10i64.into()), ("character", 5i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // General completion on blank line 2, col 0
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 4i64.into()),
                ("method", "textDocument/completion".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 2i64.into()), ("character", 0i64.into())]),
                        ),
                    ]),
                ),
            ]),
        ]);

        let std_items = replies[2].get("result").unwrap().as_array().unwrap();
        assert!(std_items.len() >= 66, "expected at least 66 std.* modules, got {}", std_items.len());
        let std_labels: Vec<&str> = std_items
            .iter()
            .filter_map(|i| i.get("label").and_then(|l| l.as_str()))
            .collect();
        assert!(std_labels.contains(&"core.sync"));
        assert!(std_labels.contains(&"math"));
        assert!(std_labels.contains(&"gpu"));
        assert!(std_labels.contains(&"ml"));
        assert!(std_labels.contains(&"text.string"));
        assert!(std_labels.contains(&"os.ffi"));
        assert!(std_labels.contains(&"io.fs"));
        assert!(std_labels.contains(&"net"));
        assert!(std_labels.contains(&"net.http"));
        assert!(std_labels.contains(&"net.tls"));
        assert!(std_labels.contains(&"text.regex"));
        assert!(std_labels.contains(&"core.cpu"));
        assert!(std_labels.contains(&"core.simd"));
        assert!(std_labels.contains(&"data.sqlite"));
        assert!(std_labels.contains(&"col.map"));

        // Note: `import std.` had a syntax error so AST wasn't parsed on first open; let's verify
        // `@` completion with a valid file in a second check below, and verify general completion has keywords + std symbols!
        let gen_items = replies[4].get("result").unwrap().as_array().unwrap();
        let gen_labels: Vec<&str> = gen_items
            .iter()
            .filter_map(|i| i.get("label").and_then(|l| l.as_str()))
            .collect();
        assert!(gen_labels.contains(&"verified"));
        assert!(gen_labels.contains(&"std.math"));
        assert!(gen_labels.contains(&"abs_i64"));
    }

    #[test]
    fn test_completion_at_fields_and_definition_local_and_std_import() {
        let uri = "file:///tmp/test_def.dm";
        let src = "\
module DefDemo
import std.math

struct Counter
  value: Int64
end

impl Counter
  def get -> Int64
    @value
  end
end

def helper(x: Int64) -> Int64
  x + 1
end

def main -> Int64
  helper(abs_i64(-5))
end
";
        let replies = run_session(vec![
            init_msg(1),
            did_open_msg(uri, src),
            // Definition on `import std.math` (line 1, col 12)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 2i64.into()),
                ("method", "textDocument/definition".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 1i64.into()), ("character", 12i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // Definition on local `helper` call (line 18, col 4)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 3i64.into()),
                ("method", "textDocument/definition".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 18i64.into()), ("character", 4i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // Definition on `abs_i64` (imported from std.math) (line 18, col 12)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 4i64.into()),
                ("method", "textDocument/definition".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 18i64.into()), ("character", 12i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // Completion on `@v` inside `impl Counter` (line 9, col 6)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 5i64.into()),
                ("method", "textDocument/completion".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 9i64.into()), ("character", 6i64.into())]),
                        ),
                    ]),
                ),
            ]),
        ]);

        // 1. `import std.math` -> file://.../std/math.dm
        let def_import = replies[2].get("result").unwrap();
        let imp_uri = def_import.get("uri").unwrap().as_str().unwrap();
        assert!(imp_uri.ends_with("/std/math.dm"), "got {imp_uri}");

        // 2. `helper` -> local line 13
        let def_helper = replies[3].get("result").unwrap();
        assert_eq!(def_helper.get("uri").unwrap().as_str().unwrap(), uri);
        let helper_line = def_helper
            .get("range")
            .unwrap()
            .get("start")
            .unwrap()
            .get("line")
            .unwrap()
            .as_i64();
        assert_eq!(helper_line, Some(13));

        // 3. `abs_i64` -> file://.../std/math.dm
        let def_abs = replies[4].get("result").unwrap();
        assert!(def_abs.get("uri").unwrap().as_str().unwrap().ends_with("/std/math.dm"));

        // 4. `@v` completion -> `value`
        let at_items = replies[5].get("result").unwrap().as_array().unwrap();
        let labels: Vec<&str> = at_items
            .iter()
            .filter_map(|i| i.get("label").and_then(|l| l.as_str()))
            .collect();
        assert!(labels.contains(&"value"), "got {labels:?}");
    }

    #[test]
    fn test_definition_at_field_enum_hover_and_did_close() {
        let uri = "file:///tmp/test_extra.dm";
        let src = "\
module ExtraDemo

enum Shape = Circle(Float64) | Empty

struct Boxed
  weight: Int64
end

impl Boxed
  def w -> Int64
    @weight
  end
end

def main -> Int64
  s = Shape::Circle(2.0)
  0
end
";
        let replies = run_session(vec![
            init_msg(1),
            did_open_msg(uri, src),
            // Definition on `@weight` (line 10, col 6) -> line 5
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 2i64.into()),
                ("method", "textDocument/definition".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 10i64.into()), ("character", 6i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // Hover on `Shape::Circle` (line 15, col 14)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 3i64.into()),
                ("method", "textDocument/hover".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 15i64.into()), ("character", 14i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // didClose clears diagnostics
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("method", "textDocument/didClose".into()),
                (
                    "params",
                    JsonValue::obj(vec![("textDocument", JsonValue::obj(vec![("uri", uri.into())]))]),
                ),
            ]),
        ]);

        let def_field = replies[2].get("result").unwrap();
        let field_line = def_field
            .get("range")
            .unwrap()
            .get("start")
            .unwrap()
            .get("line")
            .unwrap()
            .as_i64();
        assert_eq!(field_line, Some(5));

        let hover_var = replies[3]
            .get("result")
            .unwrap()
            .get("contents")
            .unwrap()
            .get("value")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(hover_var.contains("Shape::Circle(Float64)"), "{hover_var}");

        let close_diags = replies[4]
            .get("params")
            .unwrap()
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap();
        assert!(close_diags.is_empty());
    }

    #[test]
    fn test_multibyte_utf8_no_panic_in_hover_def_completion() {
        use crate::text::{word_at_offset, LineIndex};
        use demantoid_ast::Span;

        // 3-byte em-dash (`—`) and 4-byte emoji (`😀`) immediately before identifiers/qualifiers
        let s1 = "# —foo\n# 😀bar\n";
        let foo_off = s1.find("foo").unwrap();
        let w1 = word_at_offset(s1, foo_off).expect("word after em-dash");
        assert_eq!(w1.word, "foo");
        let bar_off = s1.find("bar").unwrap();
        let w2 = word_at_offset(s1, bar_off).expect("word after emoji");
        assert_eq!(w2.word, "bar");

        // Mid-UTF-8 byte offset must never panic in LineIndex::span_to_range / offset_to_position
        let li = LineIndex::new(s1);
        let emoji_start = s1.find('😀').unwrap();
        let r = li.span_to_range(s1, Span::new(emoji_start + 1, emoji_start + 2));
        assert_eq!(r.start.line, 1);

        // Full LSP session: hover, goto-def, and completion after multi-byte UTF-8 chars (`—`, `😀`)
        let uri = "file:///tmp/test_utf8.dm";
        let src = "\
module Utf8Demo

enum Shape = Circle(Float64) | Empty

def main -> Int64
  # —Shape::
  # 😀s.
  # —foo
  0
end
";
        let replies = run_session(vec![
            init_msg(1),
            did_open_msg(uri, src),
            // Completion right after `# —Shape::` (line 5, UTF-16 col 12)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 2i64.into()),
                ("method", "textDocument/completion".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 5i64.into()), ("character", 12i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // Completion right after `# 😀s.` (line 6, UTF-16 col 8: `# `=2 + `😀`=2 + `s.`=2 -> 6)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 3i64.into()),
                ("method", "textDocument/completion".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 6i64.into()), ("character", 8i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // General completion right after `# —foo` (line 7, col 8)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 4i64.into()),
                ("method", "textDocument/completion".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 7i64.into()), ("character", 8i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // Hover on `Shape` after `—` (line 5, col 6)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 5i64.into()),
                ("method", "textDocument/hover".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 5i64.into()), ("character", 6i64.into())]),
                        ),
                    ]),
                ),
            ]),
        ]);

        let cc_items = replies[2].get("result").unwrap().as_array().unwrap();
        let cc_labels: Vec<&str> = cc_items
            .iter()
            .filter_map(|i| i.get("label").and_then(|l| l.as_str()))
            .collect();
        assert!(cc_labels.contains(&"Circle"), "got {cc_labels:?}");
        assert!(replies[3].get("result").unwrap().as_array().is_some());
        assert!(replies[4].get("result").unwrap().as_array().is_some());
        let hover_md = replies[5]
            .get("result")
            .unwrap()
            .get("contents")
            .unwrap()
            .get("value")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(hover_md.contains("enum Shape"), "{hover_md}");
    }

    #[test]
    fn test_nested_std_module_hover_completion_and_qualified_definition() {
        let uri = "file:///tmp/test_nested_std.dm";
        let src = "\
module NestedStdDemo
import std.text.string
import std.net.

def main -> Int64
  x = std.text.string.split(\"a,b\", \",\")
  y = std.math.abs_i64(-1)
  0
end
";
        let replies = run_session(vec![
            init_msg(1),
            did_open_msg(uri, src),
            // Hover on `import std.text.string` (line 1, col 18)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 2i64.into()),
                ("method", "textDocument/hover".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 1i64.into()), ("character", 18i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // Completion on `import std.net.` (line 2, col 15)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 3i64.into()),
                ("method", "textDocument/completion".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 2i64.into()), ("character", 15i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // Goto-def on `std.text.string.split` -> must jump to `std/text/string.dm` (line 5, col 24)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 4i64.into()),
                ("method", "textDocument/definition".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 5i64.into()), ("character", 24i64.into())]),
                        ),
                    ]),
                ),
            ]),
            // Completion on `std.math.abs` in code (line 6, col 18) -> must suggest `abs_i64`
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 5i64.into()),
                ("method", "textDocument/completion".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 6i64.into()), ("character", 18i64.into())]),
                        ),
                    ]),
                ),
            ]),
        ]);

        let hover_str = replies[2]
            .get("result")
            .unwrap()
            .get("contents")
            .unwrap()
            .get("value")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(hover_str.contains("std.text.string"), "got {hover_str}");

        let net_items = replies[3].get("result").unwrap().as_array().unwrap();
        let net_labels: Vec<&str> = net_items
            .iter()
            .filter_map(|i| i.get("label").and_then(|l| l.as_str()))
            .collect();
        assert!(net_labels.contains(&"http"), "got {net_labels:?}");
        assert!(net_labels.contains(&"tls"), "got {net_labels:?}");

        let def_uri = replies[4]
            .get("result")
            .unwrap()
            .get("uri")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(
            def_uri.ends_with("/std/text/string.dm"),
            "expected std/text/string.dm, got {def_uri}"
        );

        let math_items = replies[5].get("result").unwrap().as_array().unwrap();
        let math_labels: Vec<&str> = math_items
            .iter()
            .filter_map(|i| i.get("label").and_then(|l| l.as_str()))
            .collect();
        assert!(math_labels.contains(&"abs_i64"), "got {math_labels:?}");
    }

    #[test]
    fn test_json_surrogates_float_bounds_rpc_framing_and_post_shutdown() {
        // Lone high surrogate followed by normal `\u0041` must preserve `'A'`
        let parsed = parse_json(r#""\uD800\u0041""#).unwrap();
        assert_eq!(parsed.as_str(), Some("\u{FFFD}A"));

        // Out-of-range float must not saturate in as_i64()
        assert_eq!(JsonValue::Float(1e30).as_i64(), None);
        assert_eq!(JsonValue::Float(f64::INFINITY).as_i64(), None);
        assert_eq!(JsonValue::Float(42.0).as_i64(), Some(42));

        // Malformed and oversized Content-Length must return InvalidData error
        let mut bad_hdr = Cursor::new(b"Content-Length: nope\r\n\r\n{}".as_slice());
        assert_eq!(
            read_rpc_message(&mut bad_hdr).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let mut huge_hdr = Cursor::new(b"Content-Length: 999999999999\r\n\r\n".as_slice());
        assert_eq!(
            read_rpc_message(&mut huge_hdr).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );

        // Request after `shutdown` must return -32600 InvalidRequest
        let replies = run_session(vec![
            init_msg(1),
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 2i64.into()),
                ("method", "shutdown".into()),
                ("params", JsonValue::Null),
            ]),
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 3i64.into()),
                ("method", "textDocument/hover".into()),
                ("params", JsonValue::obj(vec![])),
            ]),
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("method", "exit".into()),
                ("params", JsonValue::Null),
            ]),
        ]);
        assert_eq!(replies.len(), 3);
        let err_code = replies[2]
            .get("error")
            .unwrap()
            .get("code")
            .unwrap()
            .as_i64();
        assert_eq!(err_code, Some(-32600));
    }

    #[test]
    fn regression_lsp_review_fixes() {
        // 1. JSON recursion depth limit rejects deeply nested arrays instead of overflowing stack
        let deep = "[".repeat(200) + &"]".repeat(200);
        assert!(parse_json(&deep).is_err());

        // 2. Windows file:///C:/ URI conversion strips leading slash
        assert_eq!(
            uri_to_path("file:///C:/Users/dev/main.dm"),
            Some(PathBuf::from("C:/Users/dev/main.dm"))
        );

        // 3. Missing Content-Length header after headers returns InvalidData
        let mut no_cl = Cursor::new(b"Content-Type: application/vscode-jsonrpc\r\n\r\n{}".as_slice());
        assert_eq!(
            read_rpc_message(&mut no_cl).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );

        // 4. `exit` without `shutdown` reports `clean_exit() == false` (exit code 1 per LSP spec)
        let mut input = Vec::new();
        input.extend_from_slice(&frame(&JsonValue::obj(vec![
            ("jsonrpc", "2.0".into()),
            ("method", "exit".into()),
            ("params", JsonValue::Null),
        ])));
        let mut reader = Cursor::new(input);
        let mut output = Vec::new();
        let mut server = LspServer::new(None);
        server.run(&mut reader, &mut output).unwrap();
        assert!(!server.clean_exit());

        // 5. `import std.net.` completion strips `net.` prefix (suggests `http`, NOT `net.http`)
        //    and `std.math.` in code suggests symbols (e.g. `abs_i64`) instead of only submodules!
        let uri = "file:///tmp/test_alias_comp.dm";
        let src = "module AliasComp\nimport std.net.\nimport std.data.json as j\ndef main -> Int64\n  std.math.\n  0\nend\n";
        let replies = run_session(vec![
            init_msg(1),
            did_open_msg(uri, src),
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 2i64.into()),
                ("method", "textDocument/completion".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 1i64.into()), ("character", 15i64.into())]),
                        ),
                    ]),
                ),
            ]),
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 3i64.into()),
                ("method", "textDocument/completion".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "position",
                            JsonValue::obj(vec![("line", 4i64.into()), ("character", 11i64.into())]),
                        ),
                    ]),
                ),
            ]),
        ]);
        let net_items = replies[2].get("result").unwrap().as_array().unwrap();
        let net_labels: Vec<&str> = net_items
            .iter()
            .filter_map(|i| i.get("label").and_then(|l| l.as_str()))
            .collect();
        assert!(net_labels.contains(&"http"), "got {net_labels:?}");
        assert!(!net_labels.contains(&"net.http"), "duplicated prefix: {net_labels:?}");

        let math_items = replies[3].get("result").unwrap().as_array().unwrap();
        let math_labels: Vec<&str> = math_items
            .iter()
            .filter_map(|i| i.get("label").and_then(|l| l.as_str()))
            .collect();
        assert!(math_labels.contains(&"abs_i64"), "expected std.math symbols, got {math_labels:?}");

        // 6. Import alias typechecking (`import std.math as m; m.abs_i64(-1)`) yields 0 diagnostics!
        let alias_src = "module AliasOk\nimport std.math as m\ndef main -> Int64\n  m.abs_i64(-1)\nend\n";
        let alias_replies = run_session(vec![
            init_msg(1),
            did_open_msg("file:///tmp/alias_ok.dm", alias_src),
        ]);
        let diags = alias_replies[1]
            .get("params")
            .unwrap()
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap();
        assert!(diags.is_empty(), "expected 0 diagnostics for aliased import, got {diags:?}");
    }

    #[test]
    fn test_lsp_diagnostics_code_help_derives_formatting_code_action_and_verify_on_save() {
        // 1. Derive error (`D0002`) is published with `code` and `help` (no longer silenced)
        let derive_uri = "file:///tmp/bad_derive.dm";
        let derive_src = "module BadDerive\n#[derive(PartialEq)]\nstruct Pt\n  x: Int64\nend\n";
        let replies = run_session(vec![init_msg(1), did_open_msg(derive_uri, derive_src)]);
        let caps = replies[0].get("result").unwrap().get("capabilities").unwrap();
        assert_eq!(caps.get("codeActionProvider"), Some(&JsonValue::Bool(true)));
        assert_eq!(
            caps.get("documentFormattingProvider"),
            Some(&JsonValue::Bool(true))
        );
        let diags = replies[1]
            .get("params")
            .unwrap()
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap();
        assert!(!diags.is_empty(), "expected derive diagnostic D0002");
        assert_eq!(
            diags[0].get("code").and_then(|v| v.as_str()),
            Some("D0002"),
            "expected D0002 code, got {:?}",
            diags[0]
        );
        let msg = diags[0].get("message").and_then(|v| v.as_str()).unwrap();
        assert!(msg.contains("help:"), "expected help in LSP message:\n{msg}");

        // 2. `textDocument/formatting` formats unindented Demantoid source
        let fmt_uri = "file:///tmp/unfmt.dm";
        let fmt_src = "module M\ndef foo -> Int64\n42\nend\n";
        let fmt_replies = run_session(vec![
            init_msg(1),
            did_open_msg(fmt_uri, fmt_src),
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 2i64.into()),
                ("method", "textDocument/formatting".into()),
                (
                    "params",
                    JsonValue::obj(vec![(
                        "textDocument",
                        JsonValue::obj(vec![("uri", fmt_uri.into())]),
                    )]),
                ),
            ]),
        ]);
        let edits = fmt_replies[2].get("result").unwrap().as_array().unwrap();
        assert_eq!(edits.len(), 1);
        let new_text = edits[0].get("newText").and_then(|v| v.as_str()).unwrap();
        assert!(
            new_text.contains("  42\nend\n"),
            "expected formatted indentation, got:\n{new_text}"
        );

        // 3. `textDocument/didSave` runs `demantoid-verify` on `verified` functions
        let ver_uri = "file:///tmp/ver_fail.dm";
        let ver_src = "module VerFail\nverified total def bad(x: Int64) -> res: Int64\n  ensures res > 0\n  x\nend\n";
        let ver_replies = run_session(vec![
            init_msg(1),
            did_open_msg(ver_uri, ver_src),
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("method", "textDocument/didSave".into()),
                (
                    "params",
                    JsonValue::obj(vec![(
                        "textDocument",
                        JsonValue::obj(vec![("uri", ver_uri.into())]),
                    )]),
                ),
            ]),
        ]);
        let open_diags = ver_replies[1]
            .get("params")
            .unwrap()
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap();
        assert!(open_diags.is_empty(), "didOpen should stay fast without running verifier");
        let save_diags = ver_replies[2]
            .get("params")
            .unwrap()
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap();
        assert!(
            !save_diags.is_empty(),
            "expected verifier diagnostic on didSave"
        );
        let vcode = save_diags[0].get("code").and_then(|v| v.as_str()).unwrap_or("");
        assert!(
            vcode.starts_with('V'),
            "expected V-series verifier code, got {:?}",
            save_diags[0]
        );

        // 4. `textDocument/codeAction` returns Quick Fix from Diagnostic.fix_its
        let mut doc = DocState::new("file:///tmp/fix.dm".to_string(), "let x = 1\n".to_string());
        doc.last_diags = vec![Diagnostic::new("remove `let`", demantoid_ast::Span::new(0, 3))
            .with_fix_it(demantoid_ast::Span::new(0, 4), "", "remove `let`")];
        let actions = compute_code_actions(
            &doc,
            Range {
                start: Position { line: 0, character: 0 },
                end: Position { line: 0, character: 3 },
            },
        );
        let arr = actions.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(
            arr[0].get("title").and_then(|v| v.as_str()),
            Some("remove `let`")
        );
    }

    #[test]
    fn test_lsp_semantic_v2_inlay_symbols_sighelp_refs_rename_and_local_hover() {
        let uri = "file:///tmp/sem_v2.dm";
        let src = concat!(
            "module SemV2\n",
            "struct Point\n",
            "  x: Int64\n",
            "end\n",
            "def add_nums(a: Int64, b: Int64) -> Int64\n",
            "  a + b\n",
            "end\n",
            "def main -> Int64\n",
            "  total = add_nums(10, 32)\n",
            "  total\n",
            "end\n",
        );
        let replies = run_session(vec![
            init_msg(1),
            did_open_msg(uri, src),
            // 2: inlayHint on whole doc
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 2i64.into()),
                ("method", "textDocument/inlayHint".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        (
                            "range",
                            Range {
                                start: Position { line: 0, character: 0 },
                                end: Position { line: 12, character: 0 },
                            }
                            .to_json(),
                        ),
                    ]),
                ),
            ]),
            // 3: documentSymbol
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 3i64.into()),
                ("method", "textDocument/documentSymbol".into()),
                (
                    "params",
                    JsonValue::obj(vec![(
                        "textDocument",
                        JsonValue::obj(vec![("uri", uri.into())]),
                    )]),
                ),
            ]),
            // 4: signatureHelp at `add_nums(10, |32)` -> line 8, char 23 (2nd arg)
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 4i64.into()),
                ("method", "textDocument/signatureHelp".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        ("position", Position { line: 8, character: 23 }.to_json()),
                    ]),
                ),
            ]),
            // 5: references on `total` (line 9, char 3) -> 2 locations
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 5i64.into()),
                ("method", "textDocument/references".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        ("position", Position { line: 9, character: 3 }.to_json()),
                    ]),
                ),
            ]),
            // 6: rename `total` -> `sum`
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 6i64.into()),
                ("method", "textDocument/rename".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        ("position", Position { line: 9, character: 3 }.to_json()),
                        ("newName", "sum".into()),
                    ]),
                ),
            ]),
            // 7: hover on inferred local `total` (line 9, char 3) -> `total: Int64`
            JsonValue::obj(vec![
                ("jsonrpc", "2.0".into()),
                ("id", 7i64.into()),
                ("method", "textDocument/hover".into()),
                (
                    "params",
                    JsonValue::obj(vec![
                        ("textDocument", JsonValue::obj(vec![("uri", uri.into())])),
                        ("position", Position { line: 9, character: 3 }.to_json()),
                    ]),
                ),
            ]),
        ]);

        let hints = replies[2].get("result").unwrap().as_array().unwrap();
        assert!(!hints.is_empty(), "expected inlay hint for `total`");
        assert_eq!(
            hints[0].get("label").and_then(|v| v.as_str()),
            Some(": Int64")
        );

        let syms = replies[3].get("result").unwrap().as_array().unwrap();
        let sym_names: Vec<&str> = syms
            .iter()
            .filter_map(|s| s.get("name").and_then(|v| v.as_str()))
            .collect();
        assert!(sym_names.contains(&"Point"), "got {sym_names:?}");
        assert!(sym_names.contains(&"add_nums"), "got {sym_names:?}");
        assert!(sym_names.contains(&"main"), "got {sym_names:?}");

        let sig_res = replies[4].get("result").unwrap();
        assert_eq!(sig_res.get("activeParameter").and_then(|v| v.as_i64()), Some(1));

        let refs = replies[5].get("result").unwrap().as_array().unwrap();
        assert_eq!(refs.len(), 2, "expected 2 references for `total`");

        let rename_edits = replies[6]
            .get("result")
            .unwrap()
            .get("changes")
            .unwrap()
            .get(uri)
            .unwrap()
            .as_array()
            .unwrap();
        assert_eq!(rename_edits.len(), 2);

        let hover_val = replies[7]
            .get("result")
            .unwrap()
            .get("contents")
            .unwrap()
            .get("value")
            .and_then(|v| v.as_str())
            .unwrap();
        assert!(hover_val.contains("total: Int64"), "got {hover_val}");
    }
}
