use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use demantoid_ast::*;
use demantoid_parser::parse_str;
use demantoid_typeck::{check_with_imports_and_cfg, CheckedProgram};
use demantoid_verify::{verify_program, VerifyOptions};

use crate::json::JsonValue;
use crate::text::{path_to_uri, uri_to_path, word_at_offset, LineIndex, Position, Range};

/// Parsed standard library module entry cached by the LSP server.
#[derive(Debug, Clone)]
pub struct StdModuleInfo {
    pub mod_name: String, // e.g., "math" (from std/math.dm)
    pub path: PathBuf,
    pub uri: String,
    pub summary: String,
    pub source: String,
    pub line_index: LineIndex,
    pub program: Program,
}

/// Catalog of all `std/*.dm` modules discovered at `std_root`.
#[derive(Debug, Default, Clone)]
pub struct StdCatalog {
    pub std_root: Option<PathBuf>,
    pub modules: BTreeMap<String, StdModuleInfo>,
}

impl StdCatalog {
    pub fn load(std_root: Option<PathBuf>) -> Self {
        let mut catalog = Self {
            std_root: std_root.clone(),
            modules: BTreeMap::new(),
        };
        let Some(root) = std_root else {
            return catalog;
        };
        Self::scan_dir(&root, &root, &mut catalog.modules);
        catalog
    }

    fn scan_dir(root: &Path, dir: &Path, out: &mut BTreeMap<String, StdModuleInfo>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                Self::scan_dir(root, &path, out);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("dm") {
                continue;
            }
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let mut segs = Vec::new();
            for comp in rel.with_extension("").components() {
                if let Some(s) = comp.as_os_str().to_str() {
                    segs.push(s.to_string());
                }
            }
            if segs.is_empty() {
                continue;
            }
            let mod_name = segs.join(".");
            let Ok(source) = fs::read_to_string(&path) else {
                continue;
            };
            let summary = extract_header_summary(&source, &mod_name);
            if let Ok(program) = parse_str(&source) {
                let line_index = LineIndex::new(&source);
                let uri = path_to_uri(&path);
                out.insert(
                    mod_name.clone(),
                    StdModuleInfo {
                        mod_name,
                        path,
                        uri,
                        summary,
                        source,
                        line_index,
                        program,
                    },
                );
            }
        }
    }

    pub fn reload_if_needed(&mut self, candidate_root: Option<PathBuf>) {
        if self.std_root.is_none() && candidate_root.is_some() {
            *self = Self::load(candidate_root);
        }
    }
}

fn extract_header_summary(source: &str, stem: &str) -> String {
    for line in source.lines().take(5) {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('#') {
            let cleaned = rest.trim();
            if !cleaned.is_empty() {
                return cleaned.to_string();
            }
        } else if !trimmed.is_empty() {
            break;
        }
    }
    format!("Demantoid standard library module `std.{stem}`")
}

#[derive(Debug, Clone)]
pub struct ImportedFile {
    pub path: PathBuf,
    pub uri: String,
    pub source: String,
    pub line_index: LineIndex,
    pub program: Program,
}

#[derive(Debug, Clone)]
pub struct DocState {
    pub uri: String,
    pub path: Option<PathBuf>,
    pub text: String,
    pub line_index: LineIndex,
    pub ast: Option<Program>,
    pub ast_source: String,
    pub ast_line_index: LineIndex,
    pub imported: Vec<ImportedFile>,
    pub last_diags: Vec<Diagnostic>,
    pub checked: Option<CheckedProgram>,
}

impl DocState {
    pub fn new(uri: String, text: String) -> Self {
        let path = uri_to_path(&uri);
        let line_index = LineIndex::new(&text);
        Self {
            uri,
            path,
            ast_source: text.clone(),
            ast_line_index: line_index.clone(),
            text,
            line_index,
            ast: None,
            imported: Vec::new(),
            last_diags: Vec::new(),
            checked: None,
        }
    }

    pub fn update_text(&mut self, text: String) {
        self.line_index = LineIndex::new(&text);
        self.text = text;
    }

    /// Parse & typecheck this document in memory (resolving `std/` from cached `StdCatalog` and local imports).
    pub fn analyze(&mut self, catalog: &StdCatalog) -> Vec<Diagnostic> {
        let empty = HashMap::new();
        self.analyze_with_context(catalog, &empty, false)
    }

    /// Full analysis with open-editor buffers for local imports and optional formal verification on save.
    pub fn analyze_with_context(
        &mut self,
        catalog: &StdCatalog,
        open_buffers: &HashMap<PathBuf, String>,
        run_verifier: bool,
    ) -> Vec<Diagnostic> {
        let program = match parse_str(&self.text) {
            Ok(p) => p,
            Err(diags) => {
                self.last_diags = diags.clone();
                return diags;
            }
        };

        let mut expanded_ast = program.clone();
        let _ = expand_derives(&mut expanded_ast);
        self.ast = Some(expanded_ast);
        self.ast_source = self.text.clone();
        self.ast_line_index = self.line_index.clone();

        let base_dir = self
            .path
            .as_deref()
            .and_then(|p| p.parent())
            .unwrap_or_else(|| Path::new("."));

        let is_test_file = self
            .path
            .as_deref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.ends_with("_test.dm") || n.ends_with("_spec.dm"));
        let is_bench_file = self
            .path
            .as_deref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.ends_with("_bench.dm"));
        let cfg = CfgContext::host()
            .with_test(is_test_file)
            .with_bench(is_bench_file);

        let mut filtered_program = program.clone();
        filter_cfg(&mut filtered_program, &cfg);
        let mut all_diags = expand_derives(&mut filtered_program);

        let mut visited = HashSet::new();
        let mut imported_files = Vec::new();
        let mut import_aliases = HashMap::new();
        if let Err(diags) = collect_imports_for_lsp(
            &filtered_program,
            base_dir,
            catalog,
            open_buffers,
            &cfg,
            &mut visited,
            &mut imported_files,
            &mut import_aliases,
        ) {
            self.imported = imported_files;
            all_diags.extend(diags);
            self.last_diags = all_diags.clone();
            return all_diags;
        }

        let imported_programs: Vec<Program> =
            imported_files.iter().map(|f| f.program.clone()).collect();
        self.imported = imported_files;

        let has_verified_items = filtered_program.items.iter().any(item_has_verified);

        match check_with_imports_and_cfg(filtered_program, imported_programs, import_aliases, &cfg)
        {
            Ok(checked) => {
                if run_verifier && has_verified_items && all_diags.is_empty() {
                    if let Err(v_diags) = verify_program(&checked, &VerifyOptions::default()) {
                        all_diags.extend(v_diags);
                    }
                }
                self.checked = Some(checked);
            }
            Err(diags) => all_diags.extend(diags),
        }
        self.last_diags = all_diags.clone();
        all_diags
    }
}

fn item_has_verified(item: &Item) -> bool {
    match &item.kind {
        ItemKind::Fn(f) => f.modifiers.is_verified || f.modifiers.is_total,
        ItemKind::Impl(imp) => imp
            .methods
            .iter()
            .any(|m| m.modifiers.is_verified || m.modifiers.is_total),
        ItemKind::Module(m) => m.items.iter().any(item_has_verified),
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_imports_for_lsp(
    program: &Program,
    base_dir: &Path,
    catalog: &StdCatalog,
    open_buffers: &HashMap<PathBuf, String>,
    cfg: &CfgContext,
    visited: &mut HashSet<PathBuf>,
    out: &mut Vec<ImportedFile>,
    aliases: &mut HashMap<String, String>,
) -> Result<(), Vec<Diagnostic>> {
    for dir in &program.directives {
        if let Directive::Import {
            path, alias, span, ..
        } = dir
        {
            // Fast path: reuse cached StdCatalog AST for `std.*` imports instead of re-reading/parsing disk
            let cached_std = if path.first().map(|s| s.as_str()) == Some("std") && path.len() >= 2 {
                let key = path[1..].join(".");
                catalog.modules.get(&key)
            } else {
                None
            };

            let file_path = if let Some(info) = cached_std {
                info.path.clone()
            } else {
                resolve_import_path(path, base_dir, catalog.std_root.as_deref()).ok_or_else(
                    || {
                        vec![Diagnostic::new(
                            format!("cannot resolve import `{}`", path.join(".")),
                            *span,
                        )]
                    },
                )?
            };

            let canon = file_path.canonicalize().unwrap_or_else(|_| file_path.clone());
            let canonical_mod_name: String;
            if visited.insert(canon.clone()) {
                let (src, line_index, uri, mut parsed) = if let Some(info) = cached_std {
                    (
                        info.source.clone(),
                        info.line_index.clone(),
                        info.uri.clone(),
                        info.program.clone(),
                    )
                } else {
                    let src = if let Some(buf) = open_buffers
                        .get(&canon)
                        .or_else(|| open_buffers.get(&file_path))
                    {
                        buf.clone()
                    } else {
                        fs::read_to_string(&file_path).map_err(|e| {
                            vec![Diagnostic::new(
                                format!("failed to read import `{}`: {e}", file_path.display()),
                                *span,
                            )]
                        })?
                    };
                    let parsed = parse_str(&src).map_err(|errs| {
                        errs.into_iter()
                            .map(|d| {
                                Diagnostic::new(
                                    format!("in import `{}`: {}", path.join("."), d.message),
                                    *span,
                                )
                            })
                            .collect::<Vec<_>>()
                    })?;
                    let line_index = LineIndex::new(&src);
                    let uri = path_to_uri(&file_path);
                    (src, line_index, uri, parsed)
                };
                filter_cfg(&mut parsed, cfg);
                let _ = expand_derives(&mut parsed);
                canonical_mod_name = parsed
                    .module
                    .clone()
                    .unwrap_or_else(|| path.last().cloned().unwrap_or_default());
                let sub_dir = file_path.parent().unwrap_or(base_dir);
                collect_imports_for_lsp(
                    &parsed,
                    sub_dir,
                    catalog,
                    open_buffers,
                    cfg,
                    visited,
                    out,
                    aliases,
                )?;
                out.push(ImportedFile {
                    path: file_path,
                    uri,
                    source: src,
                    line_index,
                    program: parsed,
                });
            } else {
                canonical_mod_name = cached_std
                    .and_then(|info| info.program.module.clone())
                    .or_else(|| {
                        out.iter()
                            .find(|f| {
                                f.path
                                    .canonicalize()
                                    .unwrap_or_else(|_| f.path.clone())
                                    == file_path.canonicalize().unwrap_or_else(|_| file_path.clone())
                            })
                            .and_then(|f| f.program.module.clone())
                    })
                    .unwrap_or_else(|| path.last().cloned().unwrap_or_default());
            }

            if let Some(a) = alias {
                aliases.insert(a.clone(), canonical_mod_name.clone());
            }
            if let Some(last) = path.last() {
                if last != &canonical_mod_name {
                    aliases.entry(last.clone()).or_insert(canonical_mod_name);
                }
            }
        }
    }
    Ok(())
}

pub fn resolve_import_path(
    segments: &[String],
    base_dir: &Path,
    std_root: Option<&Path>,
) -> Option<PathBuf> {
    demantoid_typeck::resolve_import_path(segments, base_dir, std_root)
}

// ============================================================================
// AST Pretty-Printers for Hover & Completion Details
// ============================================================================

pub fn format_type_expr(ty: &TypeExpr) -> String {
    match &ty.kind {
        TypeKind::Named { path, args } => {
            let mut s = path.join("::");
            if !args.is_empty() {
                let rendered: Vec<String> = args
                    .iter()
                    .map(|a| match a {
                        TypeArg::Type(t) => format_type_expr(t),
                        TypeArg::ConstExpr(e) => format_simple_expr(e),
                    })
                    .collect();
                s.push('[');
                s.push_str(&rendered.join(", "));
                s.push(']');
            }
            s
        }
        TypeKind::Tuple(elems) => {
            let inner: Vec<String> = elems.iter().map(format_type_expr).collect();
            format!("({})", inner.join(", "))
        }
        TypeKind::Optional(inner) => format!("{}?", format_type_expr(inner)),
        TypeKind::Indirect(inner) => format!("indirect {}", format_type_expr(inner)),
        TypeKind::Any(inner) => format!("any {}", format_type_expr(inner)),
        TypeKind::Mut(inner) => format!("mut {}", format_type_expr(inner)),
        TypeKind::Sum(parts) => parts
            .iter()
            .map(format_type_expr)
            .collect::<Vec<_>>()
            .join(" + "),
        TypeKind::Fn { params, ret } => {
            let ps: Vec<String> = params.iter().map(format_type_expr).collect();
            format!("Fn({}) -> {}", ps.join(", "), format_type_expr(ret))
        }
    }
}

fn format_simple_expr(e: &Expr) -> String {
    match &e.kind {
        ExprKind::IntLit(s) | ExprKind::FloatLit(s) | ExprKind::Ident(s) => s.clone(),
        ExprKind::BoolLit(b) => b.to_string(),
        ExprKind::StringLit(s) => format!("\"{s}\""),
        _ => "...".to_string(),
    }
}

fn format_generic_params(generics: &[GenericParam]) -> String {
    if generics.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = generics
        .iter()
        .map(|g| match g {
            GenericParam::Type { name, bounds, .. } => {
                if bounds.is_empty() {
                    name.clone()
                } else {
                    let bs: Vec<String> = bounds.iter().map(format_type_expr).collect();
                    format!("{name}: {}", bs.join(" + "))
                }
            }
            GenericParam::Const { name, ty, .. } => {
                format!("const {name}: {}", format_type_expr(ty))
            }
        })
        .collect();
    format!("[{}]", parts.join(", "))
}

pub fn format_fn_signature(f: &FnDecl) -> String {
    let mut parts = Vec::new();
    if f.modifiers.is_pub {
        parts.push("pub");
    }
    if f.modifiers.is_verified {
        parts.push("verified");
    }
    if f.modifiers.is_total {
        parts.push("total");
    }
    if f.modifiers.is_pure {
        parts.push("pure");
    }
    if f.modifiers.is_spec {
        parts.push("spec");
    }
    if f.modifiers.is_view {
        parts.push("view");
    }
    let mut sig = parts.join(" ");
    if !sig.is_empty() {
        sig.push(' ');
    }
    if let Some(reason) = &f.modifiers.trusted_reason {
        sig.push_str(&format!("trusted(\"{reason}\") "));
    }
    sig.push_str("def ");
    sig.push_str(&f.name);
    sig.push_str(&format_generic_params(&f.generics));
    if !f.params.is_empty() {
        let pstrs: Vec<String> = f
            .params
            .iter()
            .map(|p| match p {
                Param::Regular {
                    mode,
                    name,
                    ty,
                    default,
                    ..
                } => {
                    let prefix = match mode {
                        ParamMode::Borrow => "",
                        ParamMode::Mut => "mut ",
                        ParamMode::Take => "take ",
                        ParamMode::Using => "using ",
                    };
                    if let Some(def) = default {
                        format!(
                            "{prefix}{name}: {} = {}",
                            format_type_expr(ty),
                            format_simple_expr(def)
                        )
                    } else {
                        format!("{prefix}{name}: {}", format_type_expr(ty))
                    }
                }
                Param::Uses { items, .. } => {
                    let list: Vec<String> = items
                        .iter()
                        .map(|u| {
                            if u.is_mut {
                                format!("mut @{}", u.field)
                            } else {
                                format!("@{}", u.field)
                            }
                        })
                        .collect();
                    format!("uses({})", list.join(", "))
                }
            })
            .collect();
        sig.push('(');
        sig.push_str(&pstrs.join(", "));
        sig.push(')');
    }
    if let Some(ret) = &f.ret {
        sig.push_str(" -> ");
        if let Some(binding) = &ret.binding {
            sig.push_str(binding);
            sig.push_str(": ");
        }
        sig.push_str(&format_type_expr(&ret.ty));
    }
    if let Some(alias) = &f.extern_alias {
        sig.push_str(&format!(" as \"{alias}\""));
    }
    sig
}

fn format_fn_hover_markdown(f: &FnDecl, source: &str, owner: Option<&str>) -> String {
    let mut code = format_fn_signature(f);
    for c in &f.contracts {
        let kw = match c.kind {
            ContractKind::Requires => "requires",
            ContractKind::Ensures => "ensures",
            ContractKind::Invariant => "invariant",
            ContractKind::Decreases => "decreases",
        };
        let expr_txt = slice_span(source, c.expr.span)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "...".to_string());
        code.push_str(&format!("\n  {kw} {expr_txt}"));
    }

    let mut md = format!("```demantoid\n{code}\n```");
    let mut notes = Vec::new();
    if let Some(o) = owner {
        notes.push(format!("Defined in `{o}`"));
    }
    if f.modifiers.is_verified || f.modifiers.is_total {
        let mut badges = Vec::new();
        if f.modifiers.is_verified {
            badges.push("Formally `verified`");
        }
        if f.modifiers.is_total {
            badges.push("`total`");
        }
        notes.push(badges.join(" · "));
    }
    if !notes.is_empty() {
        md.push_str("\n\n");
        md.push_str(&notes.join(" — "));
    }
    md
}

fn format_struct_hover_markdown(st: &StructDecl, source: &str, owner: Option<&str>) -> String {
    let mut code = String::new();
    if st.is_pub {
        code.push_str("pub ");
    }
    if st.is_linear {
        code.push_str("linear ");
    }
    if st.is_view {
        code.push_str("view ");
    }
    code.push_str("struct ");
    code.push_str(&st.name);
    code.push_str(&format_generic_params(&st.generics));
    for f in &st.fields {
        code.push_str(&format!("\n  {}: {}", f.name, format_type_expr(&f.ty)));
    }
    for inv in &st.invariants {
        if let Some(txt) = slice_span(source, inv.span) {
            code.push_str(&format!("\n  invariant {}", txt.trim()));
        }
    }
    code.push_str("\nend");
    let mut md = format!("```demantoid\n{code}\n```");
    if let Some(o) = owner {
        md.push_str(&format!("\n\nDefined in `{o}`"));
    }
    md
}

fn format_enum_hover_markdown(en: &EnumDecl, owner: Option<&str>) -> String {
    let mut code = String::new();
    if en.is_pub {
        code.push_str("pub ");
    }
    code.push_str("enum ");
    code.push_str(&en.name);
    code.push_str(&format_generic_params(&en.generics));
    for v in &en.variants {
        if v.fields.is_empty() {
            code.push_str(&format!("\n  {}", v.name));
        } else {
            let tys: Vec<String> = v.fields.iter().map(format_type_expr).collect();
            code.push_str(&format!("\n  {}({})", v.name, tys.join(", ")));
        }
    }
    code.push_str("\nend");
    let mut md = format!("```demantoid\n{code}\n```");
    if let Some(o) = owner {
        md.push_str(&format!("\n\nDefined in `{o}`"));
    }
    md
}

fn format_trait_hover_markdown(tr: &TraitDecl, owner: Option<&str>) -> String {
    let mut code = String::new();
    if tr.is_pub {
        code.push_str("pub ");
    }
    code.push_str("trait ");
    code.push_str(&tr.name);
    code.push_str(&format_generic_params(&tr.generics));
    if let Some(alias) = &tr.alias_target {
        code.push_str(&format!(" = {}", format_type_expr(alias)));
    } else {
        for m in &tr.methods {
            code.push_str(&format!("\n  {}", format_fn_signature(m)));
        }
        code.push_str("\nend");
    }
    let mut md = format!("```demantoid\n{code}\n```");
    if let Some(o) = owner {
        md.push_str(&format!("\n\nDefined in `{o}`"));
    }
    md
}

fn slice_span(source: &str, span: Span) -> Option<&str> {
    if span.start <= span.end && span.end <= source.len() {
        source.get(span.start..span.end)
    } else {
        None
    }
}

fn type_head_name(ty: &TypeExpr) -> String {
    match &ty.kind {
        TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
        TypeKind::Any(i) | TypeKind::Mut(i) | TypeKind::Optional(i) | TypeKind::Indirect(i) => {
            type_head_name(i)
        }
        _ => String::new(),
    }
}

/// Find the target struct name if `offset` lies inside an `impl Target ... end` or `extend Target ... end`.
fn enclosing_impl_target(items: &[Item], offset: usize) -> Option<String> {
    for item in items {
        if offset >= item.span.start && offset <= item.span.end {
            match &item.kind {
                ItemKind::Module(m) => {
                    if let Some(t) = enclosing_impl_target(&m.items, offset) {
                        return Some(t);
                    }
                }
                ItemKind::Impl(im) => return Some(type_head_name(&im.target_ty)),
                ItemKind::Extend(ex) => return Some(type_head_name(&ex.target_ty)),
                _ => {}
            }
        }
    }
    None
}

fn enclosing_fn(items: &[Item], offset: usize) -> Option<&FnDecl> {
    for item in items {
        if offset >= item.span.start && offset <= item.span.end {
            match &item.kind {
                ItemKind::Module(m) => {
                    if let Some(f) = enclosing_fn(&m.items, offset) {
                        return Some(f);
                    }
                }
                ItemKind::Fn(f) => return Some(f),
                ItemKind::Impl(im) => {
                    for m in &im.methods {
                        if offset >= m.span.start && offset <= m.span.end {
                            return Some(m);
                        }
                    }
                }
                ItemKind::Extend(ex) => {
                    for m in &ex.methods {
                        if offset >= m.span.start && offset <= m.span.end {
                            return Some(m);
                        }
                    }
                }
                ItemKind::Trait(tr) => {
                    for m in &tr.methods {
                        if offset >= m.span.start && offset <= m.span.end {
                            return Some(m);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    None
}

// ============================================================================
// Hover Provider
// ============================================================================

pub fn compute_hover(doc: &DocState, pos: Position, catalog: &StdCatalog) -> Option<JsonValue> {
    let offset = doc.line_index.position_to_offset(&doc.text, pos);
    let line = doc.line_index.line_text(&doc.text, pos.line);

    // 1. Hover on `import std.<mod>` line
    if let Some(mod_name) = extract_std_import_on_line(line) {
        if let Some(info) = catalog.modules.get(&mod_name) {
            return Some(make_hover_json(format_std_module_hover(info), None));
        }
    }

    let cw = word_at_offset(&doc.text, offset)?;
    let hover_range = doc
        .line_index
        .span_to_range(&doc.text, Span::new(cw.start, cw.end));

    // 2. Hover on `std.<mod>` or nested `std.<dir>.<mod>`
    if let Some(ref qual) = cw.qualifier {
        let std_mod_key = if qual == "std" {
            Some(cw.word.clone())
        } else {
            qual.strip_prefix("std.")
                .map(|sub| format!("{sub}.{}", cw.word))
        };
        if let Some(mod_key) = std_mod_key {
            if let Some(info) = catalog.modules.get(&mod_key) {
                return Some(make_hover_json(
                    format_std_module_hover(info),
                    Some(hover_range),
                ));
            }
        }
    }

    // 3. Hover on `@field` inside an `impl`
    if cw.is_field {
        if let Some(ast) = &doc.ast {
            if let Some(target_struct) = enclosing_impl_target(&ast.items, offset) {
                if let Some((st, _)) = find_struct_in_doc_or_imports(doc, &target_struct) {
                    if let Some(field) = st.fields.iter().find(|f| f.name == cw.word) {
                        let md = format!(
                            "```demantoid\n@{}: {}\n```\n\nField of `struct {}`",
                            field.name,
                            format_type_expr(&field.ty),
                            st.name
                        );
                        return Some(make_hover_json(md, Some(hover_range)));
                    }
                }
            }
        }
    }

    // 4. Hover on `Enum::Variant`
    if let Some(ref qual) = cw.qualifier {
        if let Some((en, owner)) = find_enum_in_doc_or_imports(doc, qual) {
            if let Some(var) = en.variants.iter().find(|v| v.name == cw.word) {
                let sig = if var.fields.is_empty() {
                    format!("{}::{}", en.name, var.name)
                } else {
                    let tys: Vec<String> = var.fields.iter().map(format_type_expr).collect();
                    format!("{}::{}({})", en.name, var.name, tys.join(", "))
                };
                let mut md = format!("```demantoid\n{sig}\n```\n\nVariant of `enum {}`", en.name);
                if let Some(o) = owner {
                    md.push_str(&format!(" (`{o}`)"));
                }
                return Some(make_hover_json(md, Some(hover_range)));
            }
        }
    }

    // 5. Hover on local enclosing fn parameters
    if let Some(ast) = &doc.ast {
        if let Some(f) = enclosing_fn(&ast.items, offset) {
            for p in &f.params {
                if let Param::Regular { mode, name, ty, .. } = p {
                    if name == &cw.word {
                        let prefix = match mode {
                            ParamMode::Borrow => "",
                            ParamMode::Mut => "mut ",
                            ParamMode::Take => "take ",
                            ParamMode::Using => "using ",
                        };
                        let md = format!(
                            "```demantoid\n(param) {prefix}{name}: {}\n```",
                            format_type_expr(ty)
                        );
                        return Some(make_hover_json(md, Some(hover_range)));
                    }
                }
            }
        }

        // 6. Search local AST items (fn, struct, enum, trait, type alias, const, impl/extern methods)
        if let Some(md) = find_hover_in_items(&ast.items, &doc.ast_source, &cw.word, None) {
            return Some(make_hover_json(md, Some(hover_range)));
        }
        // 6b. Inferred local variable type hover (LSP v2)
        if let Some(md) = crate::semantic::hover_inferred_local(doc, &cw.word) {
            return Some(make_hover_json(md, Some(hover_range)));
        }
    }

    // 7. Search imported files
    for imp in &doc.imported {
        let label = imp
            .program
            .module
            .as_deref()
            .or_else(|| imp.path.file_stem().and_then(|s| s.to_str()));
        if let Some(md) = find_hover_in_items(&imp.program.items, &imp.source, &cw.word, label) {
            return Some(make_hover_json(md, Some(hover_range)));
        }
    }

    // 8. Search full `std/` catalog as fallback (e.g. `std.math.abs_i64` or unimported std symbol)
    if let Some(ref qual) = cw.qualifier {
        let mod_key = qual.strip_prefix("std.").unwrap_or(qual.as_str());
        if let Some(info) = catalog.modules.get(mod_key) {
            let label = format!("std.{}", info.mod_name);
            if let Some(md) =
                find_hover_in_items(&info.program.items, &info.source, &cw.word, Some(&label))
            {
                return Some(make_hover_json(md, Some(hover_range)));
            }
        }
    }
    for info in catalog.modules.values() {
        let label = format!("std.{}", info.mod_name);
        if let Some(md) =
            find_pub_hover_in_items(&info.program.items, &info.source, &cw.word, Some(&label))
        {
            return Some(make_hover_json(md, Some(hover_range)));
        }
    }

    None
}

fn format_std_module_hover(info: &StdModuleInfo) -> String {
    let mut pub_fns = Vec::new();
    let mut pub_types = Vec::new();
    collect_std_exports(&info.program.items, &mut pub_fns, &mut pub_types);

    let mut md = format!("### `std.{}`\n\n{}\n", info.mod_name, info.summary);
    if !pub_types.is_empty() {
        let preview: Vec<&str> = pub_types.iter().take(8).map(|s| s.as_str()).collect();
        md.push_str(&format!("\n**Types ({}):** `{}`", pub_types.len(), preview.join("`, `")));
    }
    if !pub_fns.is_empty() {
        md.push_str(&format!("\n\n**Exported functions ({}):**\n```demantoid\n", pub_fns.len()));
        for sig in pub_fns.iter().take(8) {
            md.push_str(sig);
            md.push('\n');
        }
        if pub_fns.len() > 8 {
            md.push_str(&format!("# ... and {} more\n", pub_fns.len() - 8));
        }
        md.push_str("```");
    }
    md
}

fn collect_std_exports(items: &[Item], pub_fns: &mut Vec<String>, pub_types: &mut Vec<String>) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => collect_std_exports(&m.items, pub_fns, pub_types),
            ItemKind::Fn(f) if f.modifiers.is_pub => pub_fns.push(format_fn_signature(f)),
            ItemKind::Struct(st) if st.is_pub => pub_types.push(st.name.clone()),
            ItemKind::Enum(en) if en.is_pub => pub_types.push(en.name.clone()),
            ItemKind::Trait(tr) if tr.is_pub => pub_types.push(tr.name.clone()),
            ItemKind::TypeAlias(ta) if ta.is_pub => pub_types.push(ta.name.clone()),
            _ => {}
        }
    }
}

fn find_hover_in_items(
    items: &[Item],
    source: &str,
    name: &str,
    owner: Option<&str>,
) -> Option<String> {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                if let Some(md) = find_hover_in_items(&m.items, source, name, owner) {
                    return Some(md);
                }
            }
            ItemKind::Fn(f) if f.name == name => {
                return Some(format_fn_hover_markdown(f, source, owner));
            }
            ItemKind::Struct(st) if st.name == name => {
                return Some(format_struct_hover_markdown(st, source, owner));
            }
            ItemKind::Enum(en) if en.name == name => {
                return Some(format_enum_hover_markdown(en, owner));
            }
            ItemKind::Trait(tr) if tr.name == name => {
                return Some(format_trait_hover_markdown(tr, owner));
            }
            ItemKind::TypeAlias(ta) if ta.name == name => {
                let mut code = format!(
                    "{}type {}{} = {}",
                    if ta.is_pub { "pub " } else { "" },
                    ta.name,
                    format_generic_params(&ta.generics),
                    format_type_expr(&ta.target)
                );
                if let Some(ref pred) = ta.refinement {
                    if let Some(txt) = slice_span(source, pred.span) {
                        code.push_str(&format!(" where {}", txt.trim()));
                    }
                }
                return Some(format!("```demantoid\n{code}\n```"));
            }
            ItemKind::Const(c) if c.name == name => {
                let code = format!(
                    "{}const {}: {}",
                    if c.is_pub { "pub " } else { "" },
                    c.name,
                    format_type_expr(&c.ty)
                );
                return Some(format!("```demantoid\n{code}\n```"));
            }
            ItemKind::Impl(im) => {
                let target = type_head_name(&im.target_ty);
                for m in &im.methods {
                    if m.name == name {
                        let label = format!("impl {target}");
                        return Some(format_fn_hover_markdown(m, source, Some(&label)));
                    }
                }
            }
            ItemKind::Extend(ex) => {
                let target = type_head_name(&ex.target_ty);
                for m in &ex.methods {
                    if m.name == name {
                        let label = format!("extend {target}");
                        return Some(format_fn_hover_markdown(m, source, Some(&label)));
                    }
                }
            }
            ItemKind::ExternSpec(es) => {
                for m in &es.methods {
                    if m.name == name {
                        let label = match &es.link_lib {
                            Some(lib) => format!("extern_spec(\"{}\", link: \"{lib}\")", es.lib_name),
                            None => format!("extern_spec(\"{}\")", es.lib_name),
                        };
                        return Some(format_fn_hover_markdown(m, source, Some(&label)));
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn find_pub_hover_in_items(
    items: &[Item],
    source: &str,
    name: &str,
    owner: Option<&str>,
) -> Option<String> {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                if let Some(md) = find_pub_hover_in_items(&m.items, source, name, owner) {
                    return Some(md);
                }
            }
            ItemKind::Fn(f) if f.modifiers.is_pub && f.name == name => {
                return Some(format_fn_hover_markdown(f, source, owner));
            }
            ItemKind::Struct(st) if st.is_pub && st.name == name => {
                return Some(format_struct_hover_markdown(st, source, owner));
            }
            ItemKind::Enum(en) if en.is_pub && en.name == name => {
                return Some(format_enum_hover_markdown(en, owner));
            }
            ItemKind::Trait(tr) if tr.is_pub && tr.name == name => {
                return Some(format_trait_hover_markdown(tr, owner));
            }
            ItemKind::TypeAlias(ta) if ta.is_pub && ta.name == name => {
                let code = format!("pub type {} = {}", ta.name, format_type_expr(&ta.target));
                return Some(format!("```demantoid\n{code}\n```"));
            }
            _ => {}
        }
    }
    None
}

fn find_struct_in_doc_or_imports<'a>(
    doc: &'a DocState,
    name: &str,
) -> Option<(&'a StructDecl, Option<&'a str>)> {
    if let Some(ast) = &doc.ast {
        if let Some(st) = find_struct_in_items(&ast.items, name) {
            return Some((st, None));
        }
    }
    for imp in &doc.imported {
        if let Some(st) = find_struct_in_items(&imp.program.items, name) {
            return Some((st, imp.program.module.as_deref()));
        }
    }
    None
}

fn find_struct_in_items<'a>(items: &'a [Item], name: &str) -> Option<&'a StructDecl> {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                if let Some(st) = find_struct_in_items(&m.items, name) {
                    return Some(st);
                }
            }
            ItemKind::Struct(st) if st.name == name => return Some(st),
            _ => {}
        }
    }
    None
}

fn find_enum_in_doc_or_imports<'a>(
    doc: &'a DocState,
    name: &str,
) -> Option<(&'a EnumDecl, Option<&'a str>)> {
    if let Some(ast) = &doc.ast {
        if let Some(en) = find_enum_in_items(&ast.items, name) {
            return Some((en, None));
        }
    }
    for imp in &doc.imported {
        if let Some(en) = find_enum_in_items(&imp.program.items, name) {
            return Some((en, imp.program.module.as_deref()));
        }
    }
    None
}

fn find_enum_in_items<'a>(items: &'a [Item], name: &str) -> Option<&'a EnumDecl> {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                if let Some(en) = find_enum_in_items(&m.items, name) {
                    return Some(en);
                }
            }
            ItemKind::Enum(en) if en.name == name => return Some(en),
            _ => {}
        }
    }
    None
}

fn make_hover_json(markdown: String, range: Option<Range>) -> JsonValue {
    let mut fields = vec![(
        "contents",
        JsonValue::obj(vec![
            ("kind", "markdown".into()),
            ("value", markdown.into()),
        ]),
    )];
    if let Some(r) = range {
        fields.push(("range", r.to_json()));
    }
    JsonValue::obj(fields)
}

fn extract_std_import_on_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("import ")?.trim();
    let mod_part = rest.strip_prefix("std.")?;
    let name: String = mod_part
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(*c, '_' | '.'))
        .collect();
    let name = name.trim_end_matches('.').to_string();
    if name.is_empty() { None } else { Some(name) }
}

fn extract_any_import_segments(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("import ")?.trim();
    let path_str = rest.split_whitespace().next()?;
    let segs: Vec<String> = path_str
        .split(['.', ':'])
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();
    if segs.is_empty() { None } else { Some(segs) }
}

// ============================================================================
// Go-to-Definition Provider
// ============================================================================

pub fn compute_definition(doc: &DocState, pos: Position, catalog: &StdCatalog) -> Option<JsonValue> {
    let offset = doc.line_index.position_to_offset(&doc.text, pos);
    let line = doc.line_index.line_text(&doc.text, pos.line);

    // 1. `import std.<mod>` or local `import foo.bar` -> jump to target `.dm` file
    if let Some(segs) = extract_any_import_segments(line) {
        let base_dir = doc
            .path
            .as_deref()
            .and_then(|p| p.parent())
            .unwrap_or_else(|| Path::new("."));
        if let Some(target_path) = resolve_import_path(&segs, base_dir, catalog.std_root.as_deref())
        {
            return Some(make_location_json(
                path_to_uri(&target_path),
                Range {
                    start: Position {
                        line: 0,
                        character: 0,
                    },
                    end: Position {
                        line: 0,
                        character: 0,
                    },
                },
            ));
        }
    }

    let cw = word_at_offset(&doc.text, offset)?;

    // 2. `std.<mod>` or nested `std.<dir>.<mod>` anywhere in code -> jump to `std/<...>.dm`
    if let Some(ref qual) = cw.qualifier {
        let std_mod_key = if qual == "std" {
            Some(cw.word.clone())
        } else {
            qual.strip_prefix("std.")
                .map(|sub| format!("{sub}.{}", cw.word))
        };
        if let Some(mod_key) = std_mod_key {
            if let Some(info) = catalog.modules.get(&mod_key) {
                return Some(make_location_json(
                    info.uri.clone(),
                    Range {
                        start: Position {
                            line: 0,
                            character: 0,
                        },
                        end: Position {
                            line: 0,
                            character: 0,
                        },
                    },
                ));
            }
        }
    }

    // 3. `@field` -> jump to field declaration on enclosing `impl` target struct
    if cw.is_field {
        if let Some(ast) = &doc.ast {
            if let Some(target_struct) = enclosing_impl_target(&ast.items, offset) {
                if let Some(st) = find_struct_in_items(&ast.items, &target_struct) {
                    if let Some(field) = st.fields.iter().find(|f| f.name == cw.word) {
                        let range = doc.ast_line_index.span_to_range(&doc.ast_source, field.span);
                        return Some(make_location_json(doc.uri.clone(), range));
                    }
                }
                for imp in &doc.imported {
                    if let Some(st) = find_struct_in_items(&imp.program.items, &target_struct) {
                        if let Some(field) = st.fields.iter().find(|f| f.name == cw.word) {
                            let range = imp.line_index.span_to_range(&imp.source, field.span);
                            return Some(make_location_json(imp.uri.clone(), range));
                        }
                    }
                }
            }
        }
    }

    // 4. `Enum::Variant` -> jump to enum variant span
    if let Some(ref qual) = cw.qualifier {
        if let Some(ast) = &doc.ast {
            if let Some(en) = find_enum_in_items(&ast.items, qual) {
                if let Some(v) = en.variants.iter().find(|v| v.name == cw.word) {
                    let range = doc.ast_line_index.span_to_range(&doc.ast_source, v.span);
                    return Some(make_location_json(doc.uri.clone(), range));
                }
            }
        }
        for imp in &doc.imported {
            if let Some(en) = find_enum_in_items(&imp.program.items, qual) {
                if let Some(v) = en.variants.iter().find(|v| v.name == cw.word) {
                    let range = imp.line_index.span_to_range(&imp.source, v.span);
                    return Some(make_location_json(imp.uri.clone(), range));
                }
            }
        }
    }

    // 5. Local declarations in current document
    if let Some(ast) = &doc.ast {
        if let Some(span) = find_def_span_in_items(&ast.items, &cw.word) {
            let range = doc.ast_line_index.span_to_range(&doc.ast_source, span);
            return Some(make_location_json(doc.uri.clone(), range));
        }
        // Check enclosing function parameter
        if let Some(f) = enclosing_fn(&ast.items, offset) {
            for p in &f.params {
                if let Param::Regular { name, span, .. } = p {
                    if name == &cw.word {
                        let range = doc.ast_line_index.span_to_range(&doc.ast_source, *span);
                        return Some(make_location_json(doc.uri.clone(), range));
                    }
                }
            }
        }
    }

    // 5b. Qualified module lookup (e.g. `std.text.string.split` or `string.split`)
    if let Some(ref qual) = cw.qualifier {
        let mod_key = qual.strip_prefix("std.").unwrap_or(qual.as_str());
        if let Some(info) = catalog.modules.get(mod_key) {
            if let Some(span) = find_def_span_in_items(&info.program.items, &cw.word) {
                let range = info.line_index.span_to_range(&info.source, span);
                return Some(make_location_json(info.uri.clone(), range));
            }
        }
        for imp in &doc.imported {
            let matches_imp = imp.program.module.as_deref() == Some(qual.as_str())
                || imp.path.file_stem().and_then(|s| s.to_str()) == Some(mod_key);
            if matches_imp {
                if let Some(span) = find_def_span_in_items(&imp.program.items, &cw.word) {
                    let range = imp.line_index.span_to_range(&imp.source, span);
                    return Some(make_location_json(imp.uri.clone(), range));
                }
            }
        }
    }

    // 6. Imported documents (including imported `std.*` modules!)
    for imp in &doc.imported {
        if let Some(span) = find_def_span_in_items(&imp.program.items, &cw.word) {
            let range = imp.line_index.span_to_range(&imp.source, span);
            return Some(make_location_json(imp.uri.clone(), range));
        }
    }

    // 7. StdCatalog fallback
    for info in catalog.modules.values() {
        if let Some(span) = find_pub_def_span_in_items(&info.program.items, &cw.word) {
            let range = info.line_index.span_to_range(&info.source, span);
            return Some(make_location_json(info.uri.clone(), range));
        }
    }

    None
}

fn find_def_span_in_items(items: &[Item], name: &str) -> Option<Span> {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                if m.name == name {
                    return Some(item.span);
                }
                if let Some(sp) = find_def_span_in_items(&m.items, name) {
                    return Some(sp);
                }
            }
            ItemKind::Fn(f) if f.name == name => return Some(f.span),
            ItemKind::Struct(st) if st.name == name => return Some(item.span),
            ItemKind::Enum(en) if en.name == name => return Some(item.span),
            ItemKind::Trait(tr) if tr.name == name => return Some(item.span),
            ItemKind::TypeAlias(ta) if ta.name == name => return Some(item.span),
            ItemKind::Const(c) if c.name == name => return Some(item.span),
            ItemKind::Impl(im) => {
                for m in &im.methods {
                    if m.name == name {
                        return Some(m.span);
                    }
                }
            }
            ItemKind::Extend(ex) => {
                for m in &ex.methods {
                    if m.name == name {
                        return Some(m.span);
                    }
                }
            }
            ItemKind::ExternSpec(es) => {
                for m in &es.methods {
                    if m.name == name {
                        return Some(m.span);
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn find_pub_def_span_in_items(items: &[Item], name: &str) -> Option<Span> {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                if let Some(sp) = find_pub_def_span_in_items(&m.items, name) {
                    return Some(sp);
                }
            }
            ItemKind::Fn(f) if f.modifiers.is_pub && f.name == name => return Some(f.span),
            ItemKind::Struct(st) if st.is_pub && st.name == name => return Some(item.span),
            ItemKind::Enum(en) if en.is_pub && en.name == name => return Some(item.span),
            ItemKind::Trait(tr) if tr.is_pub && tr.name == name => return Some(item.span),
            ItemKind::TypeAlias(ta) if ta.is_pub && ta.name == name => return Some(item.span),
            _ => {}
        }
    }
    None
}

fn make_location_json(uri: String, range: Range) -> JsonValue {
    JsonValue::obj(vec![("uri", uri.into()), ("range", range.to_json())])
}

// ============================================================================
// Completion Provider
// ============================================================================

const DEMANTOID_KEYWORDS: &[&str] = &[
    "def",
    "end",
    "struct",
    "view",
    "enum",
    "trait",
    "impl",
    "for",
    "via",
    "delegate",
    "extend",
    "module",
    "import",
    "using",
    "no_alloc",
    "pub",
    "const",
    "type",
    "where",
    "verified",
    "total",
    "pure",
    "spec",
    "requires",
    "ensures",
    "invariant",
    "decreases",
    "proof",
    "old",
    "forall",
    "in",
    "trusted",
    "extern_spec",
    "as",
    "mut",
    "take",
    "uses",
    "if",
    "elsif",
    "else",
    "unless",
    "then",
    "while",
    "match",
    "case",
    "when",
    "do",
    "return",
    "break",
    "next",
    "yield",
    "with",
    "not",
    "defer",
    "region",
    "task_scope",
    "try",
    "or",
    "true",
    "false",
    "nil",
    "assert",
    "puts",
    "print",
];

const BUILTIN_TYPES: &[&str] = &[
    "Int64",
    "Int32",
    "Int16",
    "Int8",
    "UInt64",
    "UInt32",
    "UInt16",
    "UInt8",
    "Float64",
    "Float32",
    "Bool",
    "Char",
    "Unit",
    "String",
    "StrView",
    "Bytes",
    "Array",
    "FixedArray",
    "Pool",
    "Handle",
    "Option",
    "Result",
    "RawPtr",
    "CStr",
    "Region",
    "Size",
];

const BUILTIN_METHODS: &[(&str, &str)] = &[
    ("size", "-> Int64"),
    ("len", "-> Int64"),
    ("byte_len", "-> Int64"),
    ("empty?", "-> Bool"),
    ("trim", "-> StrView"),
    ("slice", "(start: Int64, end: Int64) -> StrView"),
    ("slice_bytes", "(start: Int64, end: Int64) -> StrView"),
    ("find", "(needle: StrView) -> Option[Int64]"),
    ("rfind", "(needle: StrView) -> Option[Int64]"),
    ("find_char", "(ch: Char) -> Option[Int64]"),
    ("rfind_char", "(ch: Char) -> Option[Int64]"),
    ("index_of", "(ch: Char) -> Int64"),
    ("contains?", "(sub: StrView) -> Bool"),
    ("starts_with?", "(prefix: StrView) -> Bool"),
    ("ends_with?", "(suffix: StrView) -> Bool"),
    ("push!", "(val: T)"),
    ("push_str!", "(v: StrView)"),
    ("push_byte!", "(b: UInt8)"),
    ("push_char!", "(c: Char)"),
    ("reserve!", "(extra: Int64)"),
    ("truncate!", "(new_len: Int64)"),
    ("pop!", "-> Option[T]"),
    ("clear!", "()"),
    ("with_capacity", "(cap: Int64) -> Self"),
    ("as_cstr", "-> ffi.CStr"),
    ("to_s", "-> String"),
    ("some?", "-> Bool"),
    ("none?", "-> Bool"),
    ("ok?", "-> Bool"),
    ("err?", "-> Bool"),
    ("unwrap", "-> T"),
    ("unwrap_or", "(default: T) -> T"),
    ("unwrap_err", "-> E"),
    ("times", "do |i| ... end"),
    ("each", "do |x| ... end"),
    ("spawn", "{ ... } -> Task[T]"),
    ("join", "-> T"),
    ("new", "(...) -> Self"),
];

pub fn compute_completion(doc: &DocState, pos: Position, catalog: &StdCatalog) -> JsonValue {
    let offset = doc.line_index.position_to_offset(&doc.text, pos);
    let line = doc.line_index.line_text(&doc.text, pos.line);
    let line_prefix = prefix_before_col(line, pos.character);

    let mut items = Vec::new();
    let mut seen = HashSet::new();

    // Context 1: `import std.` or `std.` -> suggest matching `std.*` modules
    if let Some(after_std_dot) = extract_std_dot_prefix(line_prefix) {
        let is_import_line = line_prefix.trim_start().starts_with("import ");
        // If outside `import`, check if the prefix before the last `.` is already a concrete module
        // (e.g., `std.math.` or `std.io.`) so Context 4 can show that module's public symbols!
        let exact_mod_member_access = !is_import_line
            && after_std_dot
                .rsplit_once('.')
                .is_some_and(|(m, _)| catalog.modules.contains_key(m));
        if !exact_mod_member_access {
            // Strip already-typed parent segment (e.g., after `import std.net.` suggest `http`, not `net.http`)
            let segment_prefix = after_std_dot
                .rfind('.')
                .map(|idx| &after_std_dot[..=idx])
                .unwrap_or("");
            for info in catalog.modules.values() {
                if info.mod_name.starts_with(after_std_dot) {
                    let label = info
                        .mod_name
                        .strip_prefix(segment_prefix)
                        .unwrap_or(&info.mod_name);
                    if seen.insert(label.to_string()) {
                        items.push(completion_item(
                            label,
                            9, // Module
                            Some(&format!("std.{}", info.mod_name)),
                            Some(&info.summary),
                        ));
                    }
                }
            }
            if !items.is_empty() || is_import_line {
                return JsonValue::Array(items);
            }
        }
    }

    // Context 2: `@` -> fields of enclosing `impl` target struct
    if let Some(field_prefix) = extract_at_prefix(line_prefix) {
        if let Some(ast) = &doc.ast {
            if let Some(target_struct) = enclosing_impl_target(&ast.items, offset) {
                if let Some((st, _)) = find_struct_in_doc_or_imports(doc, &target_struct) {
                    for f in &st.fields {
                        if f.name.starts_with(field_prefix) && seen.insert(f.name.clone()) {
                            let detail = format!("@{}: {}", f.name, format_type_expr(&f.ty));
                            items.push(completion_item(
                                &f.name,
                                5, // Field
                                Some(&detail),
                                Some(&format!("Field of `struct {}`", st.name)),
                            ));
                        }
                    }
                }
            }
            // Fallback: if outside impl or struct not yet resolved, list fields from local structs
            if items.is_empty() {
                collect_all_struct_fields(&ast.items, field_prefix, &mut seen, &mut items);
            }
        }
        return JsonValue::Array(items);
    }

    // Context 3: `EnumName::` -> enum variants
    if let Some((enum_name, var_prefix)) = extract_colon_colon_prefix(line_prefix) {
        if let Some((en, _)) = find_enum_in_doc_or_imports(doc, enum_name) {
            for v in &en.variants {
                if v.name.starts_with(var_prefix) {
                    let detail = if v.fields.is_empty() {
                        format!("{}::{}", en.name, v.name)
                    } else {
                        let tys: Vec<String> = v.fields.iter().map(format_type_expr).collect();
                        format!("{}::{}({})", en.name, v.name, tys.join(", "))
                    };
                    items.push(completion_item(&v.name, 20, Some(&detail), None));
                }
            }
            return JsonValue::Array(items);
        }
    }

    // Context 4: `<receiver>.` -> methods (or `std.<mod>.` symbols)
    if let Some((recv, mem_prefix)) = extract_dot_prefix(line_prefix) {
        // Check if `recv` is a `std` module name (`std.math.` or `math.`)
        let mod_key = recv.strip_prefix("std.").unwrap_or(recv);
        if let Some(info) = catalog.modules.get(mod_key) {
            collect_pub_completions(&info.program.items, &info.mod_name, mem_prefix, &mut seen, &mut items);
            if !items.is_empty() {
                return JsonValue::Array(items);
            }
        }

        // Local & imported methods (`impl` / `extend` / `extern_spec`)
        if let Some(ast) = &doc.ast {
            collect_method_completions(&ast.items, mem_prefix, &mut seen, &mut items);
        }
        for imp in &doc.imported {
            collect_method_completions(&imp.program.items, mem_prefix, &mut seen, &mut items);
        }
        for (name, sig) in BUILTIN_METHODS {
            if name.starts_with(mem_prefix) && seen.insert((*name).to_string()) {
                items.push(completion_item(name, 2, Some(sig), None));
            }
        }
        return JsonValue::Array(items);
    }

    // Context 5: General completion (keywords, types, @fields, local/imported items, std.* modules & pub defs)
    let word_prefix = extract_trailing_word(line_prefix);

    // 5a. Enclosing impl `@fields`
    if let Some(ast) = &doc.ast {
        if let Some(target_struct) = enclosing_impl_target(&ast.items, offset) {
            if let Some((st, _)) = find_struct_in_doc_or_imports(doc, &target_struct) {
                for f in &st.fields {
                    let label = format!("@{}", f.name);
                    if label.starts_with(word_prefix) && seen.insert(label.clone()) {
                        items.push(completion_item(
                            &label,
                            5,
                            Some(&format_type_expr(&f.ty)),
                            Some(&format!("Field of `struct {}`", st.name)),
                        ));
                    }
                }
            }
        }
        // 5b. Local symbols (fns, structs, enums, traits, aliases, consts)
        collect_item_completions(&ast.items, None, word_prefix, &mut seen, &mut items);
    }

    // 5c. Imported file symbols
    for imp in &doc.imported {
        let mod_label = imp.program.module.as_deref();
        collect_item_completions(&imp.program.items, mod_label, word_prefix, &mut seen, &mut items);
    }

    // 5d. Keywords
    for kw in DEMANTOID_KEYWORDS {
        if kw.starts_with(word_prefix) && seen.insert((*kw).to_string()) {
            items.push(completion_item(kw, 14, Some("keyword"), None));
        }
    }

    // 5e. Built-in types
    for ty in BUILTIN_TYPES {
        if ty.starts_with(word_prefix) && seen.insert((*ty).to_string()) {
            items.push(completion_item(ty, 22, Some("builtin type"), None));
        }
    }

    // 5f. All `std.*` modules (`std.math`, `std.string`, ...) + their `pub def` symbols
    for info in catalog.modules.values() {
        let mod_label = format!("std.{}", info.mod_name);
        if mod_label.starts_with(word_prefix) && seen.insert(mod_label.clone()) {
            items.push(completion_item(
                &mod_label,
                9,
                Some("standard library module"),
                Some(&info.summary),
            ));
        }
        collect_pub_completions(&info.program.items, &info.mod_name, word_prefix, &mut seen, &mut items);
    }

    JsonValue::Array(items)
}

fn collect_all_struct_fields(
    items: &[Item],
    prefix: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<JsonValue>,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => collect_all_struct_fields(&m.items, prefix, seen, out),
            ItemKind::Struct(st) => {
                for f in &st.fields {
                    if f.name.starts_with(prefix) && seen.insert(f.name.clone()) {
                        out.push(completion_item(
                            &f.name,
                            5,
                            Some(&format!("@{}: {}", f.name, format_type_expr(&f.ty))),
                            Some(&format!("Field of `struct {}`", st.name)),
                        ));
                    }
                }
            }
            _ => {}
        }
    }
}

fn collect_method_completions(
    items: &[Item],
    prefix: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<JsonValue>,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => collect_method_completions(&m.items, prefix, seen, out),
            ItemKind::Impl(im) => {
                let target = type_head_name(&im.target_ty);
                for m in &im.methods {
                    if m.name.starts_with(prefix) && seen.insert(m.name.clone()) {
                        out.push(completion_item(
                            &m.name,
                            2,
                            Some(&format_fn_signature(m)),
                            Some(&format!("Method on `{target}`")),
                        ));
                    }
                }
            }
            ItemKind::Extend(ex) => {
                let target = type_head_name(&ex.target_ty);
                for m in &ex.methods {
                    if m.name.starts_with(prefix) && seen.insert(m.name.clone()) {
                        out.push(completion_item(
                            &m.name,
                            2,
                            Some(&format_fn_signature(m)),
                            Some(&format!("Extension method on `{target}`")),
                        ));
                    }
                }
            }
            ItemKind::ExternSpec(es) => {
                for m in &es.methods {
                    if m.name.starts_with(prefix) && seen.insert(m.name.clone()) {
                        out.push(completion_item(
                            &m.name,
                            3,
                            Some(&format_fn_signature(m)),
                            Some(&format!("Extern C function in `{}`", es.lib_name)),
                        ));
                    }
                }
            }
            _ => {}
        }
    }
}

fn collect_item_completions(
    items: &[Item],
    owner: Option<&str>,
    prefix: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<JsonValue>,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => collect_item_completions(&m.items, owner, prefix, seen, out),
            ItemKind::Fn(f) => {
                if f.name.starts_with(prefix) && seen.insert(f.name.clone()) {
                    out.push(completion_item(
                        &f.name,
                        3, // Function
                        Some(&format_fn_signature(f)),
                        owner,
                    ));
                }
            }
            ItemKind::Struct(st) => {
                if st.name.starts_with(prefix) && seen.insert(st.name.clone()) {
                    let detail = if st.is_linear {
                        format!("linear view struct {}", st.name)
                    } else if st.is_view {
                        format!("view struct {}", st.name)
                    } else {
                        format!("struct {}", st.name)
                    };
                    out.push(completion_item(&st.name, 22, Some(&detail), owner));
                }
            }
            ItemKind::Enum(en) => {
                if en.name.starts_with(prefix) && seen.insert(en.name.clone()) {
                    out.push(completion_item(
                        &en.name,
                        13,
                        Some(&format!("enum {}", en.name)),
                        owner,
                    ));
                }
            }
            ItemKind::Trait(tr) => {
                if tr.name.starts_with(prefix) && seen.insert(tr.name.clone()) {
                    out.push(completion_item(
                        &tr.name,
                        8,
                        Some(&format!("trait {}", tr.name)),
                        owner,
                    ));
                }
            }
            ItemKind::TypeAlias(ta) => {
                if ta.name.starts_with(prefix) && seen.insert(ta.name.clone()) {
                    out.push(completion_item(
                        &ta.name,
                        7,
                        Some(&format!("type {} = {}", ta.name, format_type_expr(&ta.target))),
                        owner,
                    ));
                }
            }
            ItemKind::Const(c) if c.name.starts_with(prefix) && seen.insert(c.name.clone()) => {
                out.push(completion_item(
                    &c.name,
                    21,
                    Some(&format!("const {}: {}", c.name, format_type_expr(&c.ty))),
                    owner,
                ));
            }
            _ => {}
        }
    }
}

fn collect_pub_completions(
    items: &[Item],
    mod_name: &str,
    prefix: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<JsonValue>,
) {
    let doc_label = format!("std.{mod_name}");
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                collect_pub_completions(&m.items, mod_name, prefix, seen, out)
            }
            ItemKind::Fn(f) if f.modifiers.is_pub => {
                if f.name.starts_with(prefix) && seen.insert(f.name.clone()) {
                    out.push(completion_item(
                        &f.name,
                        3,
                        Some(&format_fn_signature(f)),
                        Some(&doc_label),
                    ));
                }
            }
            ItemKind::Struct(st) if st.is_pub => {
                if st.name.starts_with(prefix) && seen.insert(st.name.clone()) {
                    out.push(completion_item(
                        &st.name,
                        22,
                        Some(&format!("struct {} (std.{mod_name})", st.name)),
                        Some(&doc_label),
                    ));
                }
            }
            ItemKind::Enum(en) if en.is_pub => {
                if en.name.starts_with(prefix) && seen.insert(en.name.clone()) {
                    out.push(completion_item(
                        &en.name,
                        13,
                        Some(&format!("enum {} (std.{mod_name})", en.name)),
                        Some(&doc_label),
                    ));
                }
            }
            ItemKind::Trait(tr)
                if tr.is_pub && tr.name.starts_with(prefix) && seen.insert(tr.name.clone()) =>
            {
                out.push(completion_item(
                    &tr.name,
                    8,
                    Some(&format!("trait {} (std.{mod_name})", tr.name)),
                    Some(&doc_label),
                ));
            }
            _ => {}
        }
    }
}

fn completion_item(
    label: &str,
    kind: i64,
    detail: Option<&str>,
    documentation: Option<&str>,
) -> JsonValue {
    let mut fields = vec![("label", label.into()), ("kind", kind.into())];
    if let Some(d) = detail {
        fields.push(("detail", d.into()));
    }
    if let Some(doc) = documentation {
        fields.push((
            "documentation",
            JsonValue::obj(vec![("kind", "markdown".into()), ("value", doc.into())]),
        ));
    }
    JsonValue::obj(fields)
}

fn prefix_before_col(line: &str, utf16_col: usize) -> &str {
    let mut col = 0usize;
    for (idx, ch) in line.char_indices() {
        if col >= utf16_col {
            return &line[..idx];
        }
        col += ch.len_utf16();
    }
    line
}

fn extract_std_dot_prefix(prefix: &str) -> Option<&str> {
    let trimmed = prefix.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'));
    let rest = &prefix[trimmed.len()..];
    if let Some(after_std) = rest.strip_prefix("std.") {
        return Some(after_std);
    }
    None
}

fn extract_at_prefix(prefix: &str) -> Option<&str> {
    let rest = prefix.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    if rest.ends_with('@') {
        Some(&prefix[rest.len()..])
    } else {
        None
    }
}

fn extract_colon_colon_prefix(prefix: &str) -> Option<(&str, &str)> {
    let before_word = prefix.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let word = &prefix[before_word.len()..];
    let before_cc = before_word.strip_suffix("::")?;
    let qual_start = before_cc
        .char_indices()
        .rev()
        .find(|&(_, c)| !c.is_ascii_alphanumeric() && c != '_')
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    let qual = &before_cc[qual_start..];
    if qual.is_empty() {
        None
    } else {
        Some((qual, word))
    }
}

fn extract_dot_prefix(prefix: &str) -> Option<(&str, &str)> {
    let before_word =
        prefix.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '?' | '!'));
    let word = &prefix[before_word.len()..];
    let before_dot = before_word.strip_suffix('.')?;
    let recv_start = before_dot
        .char_indices()
        .rev()
        .find(|&(_, c)| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '.' | '@'))
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    let recv = &before_dot[recv_start..];
    if recv.is_empty() {
        None
    } else {
        Some((recv, word))
    }
}

fn extract_trailing_word(prefix: &str) -> &str {
    let start = prefix
        .char_indices()
        .rev()
        .find(|&(_, c)| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '?' | '!' | '@' | '.'))
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    &prefix[start..]
}
