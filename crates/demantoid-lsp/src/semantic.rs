//! Semantic LSP v2 features:
//! - Inferred local types (for `inlayHint` and `hover`)
//! - `textDocument/documentSymbol`
//! - `textDocument/signatureHelp`
//! - `textDocument/references`
//! - `textDocument/rename`

use std::collections::HashMap;

use demantoid_ast::{
    AssignOp, AssignTarget, Expr, ExprKind, FnBody, FnDecl, Item, ItemKind, Param, Program, Span,
    Stmt, StmtKind,
};
use demantoid_typeck::CheckedProgram;

use crate::analysis::{format_fn_signature, format_type_expr, DocState, StdCatalog};
use crate::json::JsonValue;
use crate::text::{word_at_offset, Position, Range};

#[derive(Debug, Clone)]
pub struct InferredBinding {
    pub name: String,
    pub name_end_offset: usize,
    pub ty_name: String,
}

/// Collects inferred types for unannotated local bindings (`x = expr`) across the program.
pub fn collect_inferred_bindings(
    src: &str,
    prog: &Program,
    checked: Option<&CheckedProgram>,
) -> Vec<InferredBinding> {
    let mut fn_rets: HashMap<String, String> = HashMap::new();
    for item in &prog.items {
        if let ItemKind::Fn(f) = &item.kind {
            if let Some(ref rt) = f.ret {
                fn_rets.insert(f.name.clone(), format_type_expr(&rt.ty));
            }
        }
    }
    if let Some(cp) = checked {
        for (name, sig) in &cp.functions {
            fn_rets
                .entry(name.clone())
                .or_insert_with(|| sig.ret.display_name());
        }
    }

    let mut out = Vec::new();
    for item in &prog.items {
        match &item.kind {
            ItemKind::Fn(f) => collect_fn_bindings(src, f, &fn_rets, &mut out),
            ItemKind::Impl(imp) => {
                for m in &imp.methods {
                    collect_fn_bindings(src, m, &fn_rets, &mut out);
                }
            }
            ItemKind::Module(m) => {
                for sub in &m.items {
                    if let ItemKind::Fn(f) = &sub.kind {
                        collect_fn_bindings(src, f, &fn_rets, &mut out);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn collect_fn_bindings(
    src: &str,
    f: &FnDecl,
    fn_rets: &HashMap<String, String>,
    out: &mut Vec<InferredBinding>,
) {
    let mut locals: HashMap<String, String> = HashMap::new();
    for p in &f.params {
        if let Param::Regular { name, ty, .. } = p {
            locals.insert(name.clone(), format_type_expr(ty));
        }
    }
    if let Some(FnBody::Block(ref stmts)) = f.body {
        collect_block_bindings(src, stmts, fn_rets, &mut locals, out);
    }
}

fn collect_block_bindings(
    src: &str,
    stmts: &[Stmt],
    fn_rets: &HashMap<String, String>,
    locals: &mut HashMap<String, String>,
    out: &mut Vec<InferredBinding>,
) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::TypedLet { name, ty, .. } => {
                locals.insert(name.clone(), format_type_expr(ty));
            }
            StmtKind::Assign {
                target: AssignTarget::Expr(Expr {
                    kind: ExprKind::Ident(name),
                    ..
                }),
                op: AssignOp::Assign,
                value,
            } => {
                if !locals.contains_key(name) {
                    if let Some(inferred) = infer_expr_type(value, fn_rets, locals) {
                        locals.insert(name.clone(), inferred.clone());
                        if let Some(end_off) = find_binding_name_end(src, stmt.span, name) {
                            out.push(InferredBinding {
                                name: name.clone(),
                                name_end_offset: end_off,
                                ty_name: inferred,
                            });
                        }
                    }
                }
            }
            StmtKind::While { body, .. } | StmtKind::For { body, .. } => {
                collect_block_bindings(src, body, fn_rets, locals, out);
            }
            StmtKind::Expr(e) => collect_expr_blocks(src, e, fn_rets, locals, out),
            _ => {}
        }
    }
}

fn collect_expr_blocks(
    src: &str,
    expr: &Expr,
    fn_rets: &HashMap<String, String>,
    locals: &mut HashMap<String, String>,
    out: &mut Vec<InferredBinding>,
) {
    match &expr.kind {
        ExprKind::If {
            then_branch,
            elsifs,
            else_branch,
            ..
        } => {
            collect_block_bindings(src, then_branch, fn_rets, locals, out);
            for (_, b) in elsifs {
                collect_block_bindings(src, b, fn_rets, locals, out);
            }
            if let Some(b) = else_branch {
                collect_block_bindings(src, b, fn_rets, locals, out);
            }
        }
        ExprKind::TrustedBlock { body: b, .. } => {
            collect_block_bindings(src, b, fn_rets, locals, out);
        }
        _ => {}
    }
}

fn find_binding_name_end(src: &str, stmt_span: Span, name: &str) -> Option<usize> {
    let slice = src.get(stmt_span.start..stmt_span.end)?;
    let pos = slice.find(name)?;
    Some(stmt_span.start + pos + name.len())
}

fn infer_expr_type(
    expr: &Expr,
    fn_rets: &HashMap<String, String>,
    locals: &HashMap<String, String>,
) -> Option<String> {
    match &expr.kind {
        ExprKind::IntLit(raw) => {
            let ty = if raw.ends_with("_i8") {
                "Int8"
            } else if raw.ends_with("_i16") {
                "Int16"
            } else if raw.ends_with("_i32") {
                "Int32"
            } else if raw.ends_with("_u8") {
                "UInt8"
            } else if raw.ends_with("_u16") {
                "UInt16"
            } else if raw.ends_with("_u32") {
                "UInt32"
            } else if raw.ends_with("_u64") {
                "UInt64"
            } else {
                "Int64"
            };
            Some(ty.to_string())
        }
        ExprKind::FloatLit(raw) => {
            if raw.ends_with("_f32") {
                Some("Float32".to_string())
            } else {
                Some("Float64".to_string())
            }
        }
        ExprKind::BoolLit(_) => Some("Bool".to_string()),
        ExprKind::CharLit(_) => Some("Char".to_string()),
        ExprKind::StringLit(_) | ExprKind::InterpolatedString(_) => Some("String".to_string()),
        ExprKind::Ident(n) => locals.get(n).cloned(),
        ExprKind::Call { callee, .. } => match &callee.kind {
            ExprKind::Ident(name) => fn_rets.get(name).cloned(),
            ExprKind::FieldAccess { base, field, .. } if field == "new" => {
                if let ExprKind::Ident(ty_name) = &base.kind {
                    Some(ty_name.clone())
                } else {
                    None
                }
            }
            _ => None,
        },
        ExprKind::ArrayLit(elems) => {
            let first = elems.first()?;
            let elem_ty = infer_expr_type(first, fn_rets, locals)?;
            Some(format!("Array[{elem_ty}]"))
        }
        ExprKind::Binary { op, left, .. } => {
            use demantoid_ast::BinOp;
            match op {
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or => Some("Bool".to_string()),
                _ => infer_expr_type(left, fn_rets, locals),
            }
        }
        _ => None,
    }
}

/// Returns a Markdown hover snippet for an inferred local variable if present.
pub fn hover_inferred_local(doc: &DocState, name: &str) -> Option<String> {
    let prog = doc.ast.as_ref()?;
    let bindings = collect_inferred_bindings(&doc.ast_source, prog, doc.checked.as_ref());
    let b = bindings.into_iter().find(|b| b.name == name)?;
    Some(format!("```demantoid\n{}: {}\n```", b.name, b.ty_name))
}

/// Computes `textDocument/inlayHint` for unannotated local bindings in `range`.
pub fn compute_inlay_hints(doc: &DocState, range: Range) -> JsonValue {
    let Some(prog) = doc.ast.as_ref() else {
        return JsonValue::Array(Vec::new());
    };
    let bindings = collect_inferred_bindings(&doc.ast_source, prog, doc.checked.as_ref());
    let mut hints = Vec::new();
    for b in bindings {
        let pos = doc
            .ast_line_index
            .offset_to_position(&doc.ast_source, b.name_end_offset);
        if pos.line < range.start.line || pos.line > range.end.line {
            continue;
        }
        hints.push(JsonValue::obj(vec![
            ("position", pos.to_json()),
            ("label", format!(": {}", b.ty_name).into()),
            ("kind", 1i64.into()), // InlayHintKind::Type
            ("paddingLeft", false.into()),
            ("paddingRight", true.into()),
        ]));
    }
    JsonValue::Array(hints)
}

/// Computes `textDocument/documentSymbol` for the current document AST.
pub fn compute_document_symbols(doc: &DocState) -> JsonValue {
    let Some(prog) = doc.ast.as_ref() else {
        return JsonValue::Array(Vec::new());
    };
    let mut syms = Vec::new();
    collect_item_symbols(doc, &prog.items, &mut syms);
    JsonValue::Array(syms)
}

fn collect_item_symbols(doc: &DocState, items: &[Item], out: &mut Vec<JsonValue>) {
    for item in items {
        let range = doc.ast_line_index.span_to_range(&doc.ast_source, item.span);
        match &item.kind {
            ItemKind::Struct(s) => {
                out.push(make_doc_symbol(&s.name, 23, range, Vec::new())); // SymbolKind::Struct
            }
            ItemKind::Enum(e) => {
                out.push(make_doc_symbol(&e.name, 10, range, Vec::new())); // SymbolKind::Enum
            }
            ItemKind::Trait(t) => {
                out.push(make_doc_symbol(&t.name, 11, range, Vec::new())); // SymbolKind::Interface
            }
            ItemKind::Fn(f) => {
                out.push(make_doc_symbol(&f.name, 12, range, Vec::new())); // SymbolKind::Function
            }
            ItemKind::Const(c) => {
                out.push(make_doc_symbol(&c.name, 14, range, Vec::new())); // SymbolKind::Constant
            }
            ItemKind::TypeAlias(ta) => {
                out.push(make_doc_symbol(&ta.name, 26, range, Vec::new())); // SymbolKind::TypeParameter
            }
            ItemKind::Impl(imp) => {
                let mut children = Vec::new();
                for m in &imp.methods {
                    let mr = doc.ast_line_index.span_to_range(&doc.ast_source, m.span);
                    children.push(make_doc_symbol(&m.name, 6, mr, Vec::new())); // SymbolKind::Method
                }
                let target_str = format_type_expr(&imp.target_ty);
                let title = match &imp.trait_ty {
                    Some(tr) => format!("impl {} for {target_str}", format_type_expr(tr)),
                    None => format!("impl {target_str}"),
                };
                out.push(make_doc_symbol(&title, 5, range, children)); // SymbolKind::Class
            }
            ItemKind::Module(m) => {
                let mut children = Vec::new();
                collect_item_symbols(doc, &m.items, &mut children);
                out.push(make_doc_symbol(&m.name, 2, range, children)); // SymbolKind::Module
            }
            _ => {}
        }
    }
}

fn make_doc_symbol(
    name: &str,
    kind: i64,
    range: Range,
    children: Vec<JsonValue>,
) -> JsonValue {
    let mut fields = vec![
        ("name", name.into()),
        ("kind", kind.into()),
        ("range", range.to_json()),
        ("selectionRange", range.to_json()),
    ];
    if !children.is_empty() {
        fields.push(("children", JsonValue::Array(children)));
    }
    JsonValue::obj(fields)
}

/// Computes `textDocument/signatureHelp` for the call surrounding `pos`.
pub fn compute_signature_help(
    doc: &DocState,
    pos: Position,
    catalog: &StdCatalog,
) -> Option<JsonValue> {
    let offset = doc.line_index.position_to_offset(&doc.text, pos);
    let prefix = doc.text.get(..offset)?;
    let bytes = prefix.as_bytes();

    // Walk backward to find the enclosing unclosed `(` and count top-level commas
    let mut depth = 0usize;
    let mut commas = 0usize;
    let mut open_paren = None;
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        match bytes[i] {
            b')' => depth += 1,
            b'(' => {
                if depth == 0 {
                    open_paren = Some(i);
                    break;
                }
                depth -= 1;
            }
            b',' if depth == 0 => commas += 1,
            _ => {}
        }
    }
    let paren_idx = open_paren?;
    let before = prefix[..paren_idx].trim_end();
    let fn_name: String = before
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '?' | '!'))
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if fn_name.is_empty() {
        return None;
    }

    let found_fn = find_fn_decl(doc, catalog, &fn_name)?;
    let label = format_fn_signature(found_fn);
    let params_json: Vec<JsonValue> = found_fn
        .params
        .iter()
        .filter_map(|p| match p {
            Param::Regular { name, ty, .. } => Some(JsonValue::obj(vec![(
                "label",
                format!("{name}: {}", format_type_expr(ty)).into(),
            )])),
            Param::Uses { .. } => None,
        })
        .collect();
    let active_param = commas.min(params_json.len().saturating_sub(1)) as i64;
    let sig = JsonValue::obj(vec![
        ("label", label.into()),
        ("parameters", JsonValue::Array(params_json)),
    ]);
    Some(JsonValue::obj(vec![
        ("signatures", JsonValue::Array(vec![sig])),
        ("activeSignature", 0i64.into()),
        ("activeParameter", active_param.into()),
    ]))
}

fn find_fn_decl<'a>(doc: &'a DocState, catalog: &'a StdCatalog, name: &str) -> Option<&'a FnDecl> {
    if let Some(ref prog) = doc.ast {
        if let Some(f) = find_fn_in_items(&prog.items, name) {
            return Some(f);
        }
    }
    for imp in &doc.imported {
        if let Some(f) = find_fn_in_items(&imp.program.items, name) {
            return Some(f);
        }
    }
    for info in catalog.modules.values() {
        if let Some(f) = find_fn_in_items(&info.program.items, name) {
            return Some(f);
        }
    }
    None
}

fn find_fn_in_items<'a>(items: &'a [Item], name: &str) -> Option<&'a FnDecl> {
    for item in items {
        match &item.kind {
            ItemKind::Fn(f) if f.name == name => return Some(f),
            ItemKind::Impl(imp) => {
                if let Some(m) = imp.methods.iter().find(|m| m.name == name) {
                    return Some(m);
                }
            }
            ItemKind::Module(m) => {
                if let Some(f) = find_fn_in_items(&m.items, name) {
                    return Some(f);
                }
            }
            _ => {}
        }
    }
    None
}

/// Finds all identifier spans matching `target` in `src` (skipping comments and string literals).
fn find_ident_occurrences(src: &str, target: &str) -> Vec<Span> {
    if target.is_empty() {
        return Vec::new();
    }
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        // Skip `#` line comments (but not `#[...]`)
        if b == b'#' && bytes.get(i + 1) != Some(&b'[') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Skip double-quoted strings
        if b == b'"' {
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
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b'?' | b'!'))
            {
                i += 1;
            }
            if &src[start..i] == target {
                out.push(Span::new(start, i));
            }
            continue;
        }
        i += 1;
    }
    out
}

/// Computes `textDocument/references` within the current document.
pub fn compute_references(doc: &DocState, pos: Position) -> JsonValue {
    let offset = doc.line_index.position_to_offset(&doc.text, pos);
    let Some(cw) = word_at_offset(&doc.text, offset) else {
        return JsonValue::Array(Vec::new());
    };
    let clean = cw.word.strip_prefix('@').unwrap_or(&cw.word);
    let spans = find_ident_occurrences(&doc.text, clean);
    let locs: Vec<JsonValue> = spans
        .into_iter()
        .map(|sp| {
            let range = doc.line_index.span_to_range(&doc.text, sp);
            JsonValue::obj(vec![
                ("uri", doc.uri.clone().into()),
                ("range", range.to_json()),
            ])
        })
        .collect();
    JsonValue::Array(locs)
}

/// Computes `textDocument/rename` within the current document.
pub fn compute_rename(doc: &DocState, pos: Position, new_name: &str) -> Option<JsonValue> {
    if new_name.is_empty() {
        return None;
    }
    let offset = doc.line_index.position_to_offset(&doc.text, pos);
    let cw = word_at_offset(&doc.text, offset)?;
    let clean = cw.word.strip_prefix('@').unwrap_or(&cw.word);
    let spans = find_ident_occurrences(&doc.text, clean);
    if spans.is_empty() {
        return None;
    }
    let edits: Vec<JsonValue> = spans
        .into_iter()
        .map(|sp| {
            let range = doc.line_index.span_to_range(&doc.text, sp);
            JsonValue::obj(vec![
                ("range", range.to_json()),
                ("newText", new_name.into()),
            ])
        })
        .collect();
    let changes = JsonValue::obj(vec![(&doc.uri, JsonValue::Array(edits))]);
    Some(JsonValue::obj(vec![("changes", changes)]))
}
