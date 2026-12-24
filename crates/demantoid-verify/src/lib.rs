pub mod bigint;
pub mod simplex;
pub mod solver;
pub mod vir;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use demantoid_ast::*;
use demantoid_typeck::CheckedProgram;

use crate::solver::{format_counterexample, prove_obligation, ProofResult};
use crate::vir::{ObligationKind, VirLowerer};

#[derive(Debug, Clone)]
pub struct AuditEntry {
    pub kind: String, // "trusted_fn" | "trusted_block" | "extern_spec"
    pub name: String,
    pub reason: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct AuditReport {
    pub module: String,
    pub verified_fns: usize,
    pub total_fns: usize,
    pub entries: Vec<AuditEntry>,
    pub specs_hash: String,
}

impl AuditReport {
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        writeln!(out, "{{").unwrap();
        writeln!(out, "  \"module\": \"{}\",", escape_json(&self.module)).unwrap();
        writeln!(out, "  \"verified_fns\": {},", self.verified_fns).unwrap();
        writeln!(out, "  \"total_fns\": {},", self.total_fns).unwrap();
        writeln!(out, "  \"specs_hash\": \"{}\",", self.specs_hash).unwrap();
        writeln!(out, "  \"tcb_entries\": [").unwrap();
        for (i, e) in self.entries.iter().enumerate() {
            let comma = if i + 1 < self.entries.len() { "," } else { "" };
            writeln!(
                out,
                "    {{\"kind\": \"{}\", \"name\": \"{}\", \"reason\": \"{}\"}}{}",
                escape_json(&e.kind),
                escape_json(&e.name),
                escape_json(&e.reason),
                comma
            )
            .unwrap();
        }
        writeln!(out, "  ]").unwrap();
        writeln!(out, "}}").unwrap();
        out
    }
}

#[derive(Debug, Clone)]
pub struct VerifyOptions {
    pub emit_cert_dir: Option<PathBuf>,
    pub run_verifier: bool,
}

impl Default for VerifyOptions {
    fn default() -> Self {
        Self {
            emit_cert_dir: None,
            run_verifier: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VerifyOutcome {
    pub module: String,
    pub theorems_generated: usize,
    pub theorems_proved: usize,
    pub certificate: String,
    pub verified: bool,
    pub audit: AuditReport,
}

impl VerifyOutcome {
    pub fn is_verified(&self) -> bool {
        self.verified
    }

    pub fn certificate(&self) -> &str {
        &self.certificate
    }
}

pub fn audit_program(checked: &CheckedProgram) -> AuditReport {
    let module = checked
        .program
        .module
        .clone()
        .unwrap_or_else(|| "Main".to_string());
    let mut entries = Vec::new();
    let mut verified_fns = 0usize;
    let mut total_fns = 0usize;

    let mut imp_verified = 0usize;
    let mut imp_total = 0usize;
    for imp in &checked.imported_programs {
        let imp_mod = imp.module.as_deref().unwrap_or("<imported>");
        collect_audit_items(
            &imp.items,
            Some(imp_mod),
            &mut entries,
            &mut imp_verified,
            &mut imp_total,
        );
    }

    collect_audit_items(
        &checked.program.items,
        None,
        &mut entries,
        &mut verified_fns,
        &mut total_fns,
    );

    let specs_hash = compute_specs_hash_checked(checked, &entries);
    AuditReport {
        module,
        verified_fns,
        total_fns,
        entries,
        specs_hash,
    }
}

fn collect_audit_items(
    items: &[Item],
    imported_from: Option<&str>,
    entries: &mut Vec<AuditEntry>,
    verified_fns: &mut usize,
    total_fns: &mut usize,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                collect_audit_items(&m.items, imported_from, entries, verified_fns, total_fns);
            }
            ItemKind::ExternSpec(es) => {
                for m in &es.methods {
                    let alias_note = match &m.extern_alias {
                        Some(c_sym) => format!(" (alias `{c_sym}`)"),
                        None => String::new(),
                    };
                    let link_note = match &es.link_lib {
                        Some(lib) => format!(", link: -l{lib}"),
                        None => String::new(),
                    };
                    let import_note = match imported_from {
                        Some(mod_name) => format!(" [imported from `{mod_name}`]"),
                        None => String::new(),
                    };
                    entries.push(AuditEntry {
                        kind: "extern_spec".to_string(),
                        name: format!("{}::{}", es.lib_name, m.name),
                        reason: format!(
                            "external C/FFI contract from `{}`{alias_note}{link_note}{import_note}",
                            es.lib_name
                        ),
                        span: m.span,
                    });
                }
            }
            ItemKind::Fn(f) => {
                collect_audit_fn(f, None, imported_from, entries, verified_fns, total_fns);
            }
            ItemKind::Impl(im) => {
                let target = match &im.target_ty.kind {
                    TypeKind::Named { path, .. } => path.join("::"),
                    other => format!("{other:?}"),
                };
                for m in &im.methods {
                    collect_audit_fn(
                        m,
                        Some(&target),
                        imported_from,
                        entries,
                        verified_fns,
                        total_fns,
                    );
                }
            }
            ItemKind::Extend(ex) => {
                let target = match &ex.target_ty.kind {
                    TypeKind::Named { path, .. } => path.join("::"),
                    other => format!("{other:?}"),
                };
                for m in &ex.methods {
                    collect_audit_fn(
                        m,
                        Some(&target),
                        imported_from,
                        entries,
                        verified_fns,
                        total_fns,
                    );
                }
            }
            ItemKind::Trait(tr) => {
                for m in &tr.methods {
                    collect_audit_fn(
                        m,
                        Some(&tr.name),
                        imported_from,
                        entries,
                        verified_fns,
                        total_fns,
                    );
                }
            }
            ItemKind::Const(c) => {
                let const_name = match imported_from {
                    Some(mod_name) => format!("{mod_name}::{}", c.name),
                    None => c.name.clone(),
                };
                collect_trusted_expr(&c.value, &const_name, imported_from, false, entries);
            }
            ItemKind::Struct(st) => {
                let st_name = match imported_from {
                    Some(mod_name) => format!("{mod_name}::{}", st.name),
                    None => st.name.clone(),
                };
                for inv in &st.invariants {
                    collect_trusted_expr(inv, &st_name, imported_from, false, entries);
                }
            }
            ItemKind::TypeAlias(ta) => {
                if let Some(pred) = &ta.refinement {
                    let ta_name = match imported_from {
                        Some(mod_name) => format!("{mod_name}::{}", ta.name),
                        None => ta.name.clone(),
                    };
                    collect_trusted_expr(pred, &ta_name, imported_from, false, entries);
                }
            }
            ItemKind::Enum(_) | ItemKind::Factory(_) => {}
        }
    }
}

fn collect_audit_fn(
    f: &FnDecl,
    owner: Option<&str>,
    imported_from: Option<&str>,
    entries: &mut Vec<AuditEntry>,
    verified_fns: &mut usize,
    total_fns: &mut usize,
) {
    if f.modifiers.is_verified {
        *verified_fns += 1;
    }
    if f.modifiers.is_total {
        *total_fns += 1;
    }
    let base_name = match owner {
        Some(o) => format!("{o}.{}", f.name),
        None => f.name.clone(),
    };
    let full_name = match imported_from {
        Some(mod_name) => format!("{mod_name}::{base_name}"),
        None => base_name,
    };
    if let Some(reason) = &f.modifiers.trusted_reason {
        let annotated_reason = match imported_from {
            Some(mod_name) => format!("{reason} [imported from `{mod_name}`]"),
            None => reason.clone(),
        };
        entries.push(AuditEntry {
            kind: "trusted_fn".to_string(),
            name: full_name.clone(),
            reason: annotated_reason,
            span: f.span,
        });
    }
    let is_trusted = f.modifiers.trusted_reason.is_some();
    if let Some(body) = &f.body {
        match body {
            FnBody::Expr(e) => collect_trusted_expr(e, &full_name, imported_from, is_trusted, entries),
            FnBody::Block(stmts) => {
                for s in stmts {
                    collect_trusted_stmt(s, &full_name, imported_from, is_trusted, entries);
                }
            }
        }
    }
    for c in &f.contracts {
        collect_trusted_expr(&c.expr, &full_name, imported_from, is_trusted, entries);
    }
    for p in &f.params {
        if let Param::Regular {
            default: Some(e), ..
        } = p
        {
            collect_trusted_expr(e, &full_name, imported_from, is_trusted, entries);
        }
    }
}

fn collect_trusted_stmt(
    stmt: &Stmt,
    fn_name: &str,
    imported_from: Option<&str>,
    in_trusted: bool,
    entries: &mut Vec<AuditEntry>,
) {
    match &stmt.kind {
        StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
            collect_trusted_expr(e, fn_name, imported_from, in_trusted, entries);
        }
        StmtKind::Assign { target, value, .. } => {
            match target {
                AssignTarget::Expr(lhs) => {
                    collect_trusted_expr(lhs, fn_name, imported_from, in_trusted, entries);
                }
                AssignTarget::Multi(targets) => {
                    for lhs in targets {
                        collect_trusted_expr(lhs, fn_name, imported_from, in_trusted, entries);
                    }
                }
                AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
            }
            collect_trusted_expr(value, fn_name, imported_from, in_trusted, entries);
        }
        StmtKind::Return { value, guard } => {
            if let Some(e) = value {
                collect_trusted_expr(e, fn_name, imported_from, in_trusted, entries);
            }
            if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                collect_trusted_expr(c, fn_name, imported_from, in_trusted, entries);
            }
        }
        StmtKind::Break { guard } | StmtKind::Next { guard } => {
            if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                collect_trusted_expr(c, fn_name, imported_from, in_trusted, entries);
            }
        }
        StmtKind::While {
            cond,
            contracts,
            body,
        } => {
            collect_trusted_expr(cond, fn_name, imported_from, in_trusted, entries);
            for c in contracts {
                collect_trusted_expr(&c.expr, fn_name, imported_from, in_trusted, entries);
            }
            for s in body {
                collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
            }
        }
        StmtKind::For { iter, body, .. } => {
            collect_trusted_expr(iter, fn_name, imported_from, in_trusted, entries);
            for s in body {
                collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
            }
        }
        StmtKind::Defer(body) | StmtKind::Proof(body) => {
            for s in body {
                collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
            }
        }
    }
}

fn collect_trusted_if_cond(
    cond: &IfCond,
    fn_name: &str,
    imported_from: Option<&str>,
    in_trusted: bool,
    entries: &mut Vec<AuditEntry>,
) {
    match cond {
        IfCond::Expr(e) => collect_trusted_expr(e, fn_name, imported_from, in_trusted, entries),
        IfCond::Binding { value, .. } => {
            collect_trusted_expr(value, fn_name, imported_from, in_trusted, entries)
        }
    }
}

fn collect_trusted_expr(
    expr: &Expr,
    fn_name: &str,
    imported_from: Option<&str>,
    in_trusted: bool,
    entries: &mut Vec<AuditEntry>,
) {
    match &expr.kind {
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::BoolLit(_)
        | ExprKind::Nil
        | ExprKind::StringLit(_)
        | ExprKind::Symbol(_)
        | ExprKind::Ident(_)
        | ExprKind::FieldRef(_) => {}
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    collect_trusted_expr(e, fn_name, imported_from, in_trusted, entries);
                }
            }
        }
        ExprKind::ArrayLit(elems) | ExprKind::Tuple(elems) => {
            for e in elems {
                collect_trusted_expr(e, fn_name, imported_from, in_trusted, entries);
            }
        }
        ExprKind::TrustedBlock { reason, body } => {
            let base_reason = reason
                .clone()
                .unwrap_or_else(|| "<unspecified>".to_string());
            let annotated_reason = match imported_from {
                Some(mod_name) => format!("{base_reason} [imported from `{mod_name}`]"),
                None => base_reason,
            };
            entries.push(AuditEntry {
                kind: "trusted_block".to_string(),
                name: fn_name.to_string(),
                reason: annotated_reason,
                span: expr.span,
            });
            for s in body {
                collect_trusted_stmt(s, fn_name, imported_from, true, entries);
            }
        }
        ExprKind::SaturatingBlock { body } | ExprKind::FastMathBlock { body } => {
            for s in body {
                collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
            }
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                for s in &arm.body {
                    collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
                }
            }
            for s in fallback {
                collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
            }
        }
        ExprKind::DispatchGpu { arms, fallback } => {
            for arm in arms {
                for s in &arm.body {
                    collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
                }
            }
            for s in fallback {
                collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
            }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            collect_trusted_expr(callee, fn_name, imported_from, in_trusted, entries);
            for a in args {
                collect_trusted_expr(&a.value, fn_name, imported_from, in_trusted, entries);
            }
            if let Some(b) = block {
                for s in &b.body {
                    collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
                }
            }
        }
        ExprKind::Binary { left, right, .. } => {
            collect_trusted_expr(left, fn_name, imported_from, in_trusted, entries);
            collect_trusted_expr(right, fn_name, imported_from, in_trusted, entries);
        }
        ExprKind::Unary { expr, .. } => {
            collect_trusted_expr(expr, fn_name, imported_from, in_trusted, entries);
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_trusted_expr(s, fn_name, imported_from, in_trusted, entries);
            }
            if let Some(e) = end {
                collect_trusted_expr(e, fn_name, imported_from, in_trusted, entries);
            }
        }
        ExprKind::FieldAccess { base, field, .. } => {
            if !in_trusted {
                let raw_intrinsic = match &base.kind {
                    ExprKind::Ident(bname)
                        if (bname == "Ffi"
                            && matches!(
                                field.as_str(),
                                "alloc"
                                    | "free"
                                    | "from_cstr"
                                    | "string_from_ptr"
                                    | "bytes_from_ptr"
                                    | "cstr_len"
                            ))
                            || (bname == "Mem"
                                && matches!(
                                    field.as_str(),
                                    "volatile_read_u8"
                                        | "volatile_read_u16"
                                        | "volatile_read_u32"
                                        | "volatile_read_u64"
                                        | "volatile_write_u8"
                                        | "volatile_write_u16"
                                        | "volatile_write_u32"
                                        | "volatile_write_u64"
                                        | "volatile_zero"
                                        | "addr_of"
                                )) =>
                    {
                        Some(format!("{bname}.{field}"))
                    }
                    _ if field == "as_ptr" => Some(".as_ptr".to_string()),
                    _ => None,
                };
                if let Some(label) = raw_intrinsic {
                    let reason = match imported_from {
                        Some(mod_name) => {
                            format!(
                                "unchecked raw memory/FFI intrinsic `{label}` [imported from `{mod_name}`]"
                            )
                        }
                        None => format!("unchecked raw memory/FFI intrinsic `{label}`"),
                    };
                    entries.push(AuditEntry {
                        kind: "unsafe_intrinsic".to_string(),
                        name: fn_name.to_string(),
                        reason,
                        span: expr.span,
                    });
                }
            }
            collect_trusted_expr(base, fn_name, imported_from, in_trusted, entries);
        }
        ExprKind::Path { base, .. } => {
            collect_trusted_expr(base, fn_name, imported_from, in_trusted, entries);
        }
        ExprKind::Index { base, index } => {
            collect_trusted_expr(base, fn_name, imported_from, in_trusted, entries);
            collect_trusted_expr(index, fn_name, imported_from, in_trusted, entries);
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            collect_trusted_if_cond(cond, fn_name, imported_from, in_trusted, entries);
            for s in then_branch {
                collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
            }
            for (c, b) in elsifs {
                collect_trusted_if_cond(c, fn_name, imported_from, in_trusted, entries);
                for s in b {
                    collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
                }
            }
            if let Some(eb) = else_branch {
                for s in eb {
                    collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
                }
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_trusted_expr(scrutinee, fn_name, imported_from, in_trusted, entries);
            for arm in arms {
                collect_trusted_pattern(&arm.pattern, fn_name, imported_from, in_trusted, entries);
                for s in &arm.body {
                    collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
                }
            }
        }
        ExprKind::OrControl { expr, fallback } => {
            collect_trusted_expr(expr, fn_name, imported_from, in_trusted, entries);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    collect_trusted_expr(e, fn_name, imported_from, in_trusted, entries);
                }
                OrFallback::Block(stmts) => {
                    for s in stmts {
                        collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
                    }
                }
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
            }
        }
        ExprKind::Lambda {
            body, block_body, ..
        } => {
            collect_trusted_expr(body, fn_name, imported_from, in_trusted, entries);
            if let Some(stmts) = block_body {
                for s in stmts {
                    collect_trusted_stmt(s, fn_name, imported_from, in_trusted, entries);
                }
            }
        }
        ExprKind::Forall { domain, body, .. } => {
            collect_trusted_expr(domain, fn_name, imported_from, in_trusted, entries);
            collect_trusted_expr(body, fn_name, imported_from, in_trusted, entries);
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_trusted_expr(base, fn_name, imported_from, in_trusted, entries);
            for (_, v) in updates {
                collect_trusted_expr(v, fn_name, imported_from, in_trusted, entries);
            }
        }
        ExprKind::MapLit(entries_kv) => {
            for (k, v) in entries_kv {
                collect_trusted_expr(k, fn_name, imported_from, in_trusted, entries);
                collect_trusted_expr(v, fn_name, imported_from, in_trusted, entries);
            }
        }
        ExprKind::Yield(args) => {
            for a in args {
                collect_trusted_expr(a, fn_name, imported_from, in_trusted, entries);
            }
        }
        ExprKind::Spread(inner) => {
            collect_trusted_expr(inner, fn_name, imported_from, in_trusted, entries);
        }
        ExprKind::MethodRef { receiver, .. } => {
            collect_trusted_expr(receiver, fn_name, imported_from, in_trusted, entries);
        }
    }
}

fn collect_trusted_pattern(
    pat: &Pattern,
    fn_name: &str,
    imported_from: Option<&str>,
    in_trusted: bool,
    entries: &mut Vec<AuditEntry>,
) {
    match pat {
        Pattern::Literal(e) => {
            collect_trusted_expr(e, fn_name, imported_from, in_trusted, entries);
        }
        Pattern::Range { start, end, .. } => {
            collect_trusted_expr(start, fn_name, imported_from, in_trusted, entries);
            collect_trusted_expr(end, fn_name, imported_from, in_trusted, entries);
        }
        Pattern::Or(pats) | Pattern::Tuple(pats) => {
            for p in pats {
                collect_trusted_pattern(p, fn_name, imported_from, in_trusted, entries);
            }
        }
        Pattern::Variant { args, .. } => {
            for p in args {
                collect_trusted_pattern(p, fn_name, imported_from, in_trusted, entries);
            }
        }
        Pattern::Wildcard | Pattern::Ident(_) => {}
    }
}

pub fn compute_specs_hash(program: &Program) -> String {
    let mut canonical = String::new();
    writeln!(
        canonical,
        "module={}",
        program.module.as_deref().unwrap_or("Main")
    )
    .unwrap();
    write_canonical_items(&program.items, "", &mut canonical);
    sha256_hex(canonical.as_bytes())
}

pub fn compute_specs_hash_checked(checked: &CheckedProgram, audit_entries: &[AuditEntry]) -> String {
    let mut canonical = String::new();
    writeln!(
        canonical,
        "module={}",
        checked.program.module.as_deref().unwrap_or("Main")
    )
    .unwrap();
    write_canonical_items(&checked.program.items, "", &mut canonical);

    let mut imported_sorted: Vec<&Program> = checked.imported_programs.iter().collect();
    imported_sorted.sort_by(|a, b| a.module.cmp(&b.module));
    for imp in imported_sorted {
        let imp_mod = imp.module.as_deref().unwrap_or("<imported>");
        writeln!(canonical, "import_module={imp_mod}").unwrap();
        let prefix = format!("{imp_mod}::");
        write_canonical_items(&imp.items, &prefix, &mut canonical);
    }

    // Include span-independent TCB boundaries (trusted_block / trusted_fn / extern_spec / unsafe_intrinsic)
    for e in audit_entries {
        writeln!(canonical, "tcb {} {} :: {}", e.kind, e.name, e.reason).unwrap();
    }
    sha256_hex(canonical.as_bytes())
}

fn write_canonical_items(items: &[Item], prefix: &str, out: &mut String) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                let next_prefix = if prefix.is_empty() {
                    format!("{}::", m.name)
                } else {
                    format!("{prefix}{}::", m.name)
                };
                write_canonical_items(&m.items, &next_prefix, out);
            }
            ItemKind::Const(c) => {
                write!(out, "const {prefix}{}: ", c.name).unwrap();
                write_canonical_type(&c.ty, out);
                write!(out, " = ").unwrap();
                write_canonical_expr(&c.value, out);
                writeln!(out).unwrap();
            }
            ItemKind::TypeAlias(ta) => {
                write!(out, "type {prefix}{}", ta.name).unwrap();
                write_canonical_generics(&ta.generics, out);
                write!(out, " = ").unwrap();
                write_canonical_type(&ta.target, out);
                if let Some(ref pred) = ta.refinement {
                    write!(out, " where ").unwrap();
                    write_canonical_expr(pred, out);
                }
                writeln!(out).unwrap();
            }
            ItemKind::Struct(st) => {
                write!(out, "struct {prefix}{}", st.name).unwrap();
                write_canonical_generics(&st.generics, out);
                write!(out, " {{").unwrap();
                for (i, f) in st.fields.iter().enumerate() {
                    if i > 0 {
                        write!(out, ", ").unwrap();
                    }
                    write!(out, "{}: ", f.name).unwrap();
                    write_canonical_type(&f.ty, out);
                }
                write!(out, "}}").unwrap();
                if !st.invariants.is_empty() {
                    write!(out, " invariants=[").unwrap();
                    for (i, inv) in st.invariants.iter().enumerate() {
                        if i > 0 {
                            write!(out, "; ").unwrap();
                        }
                        write_canonical_expr(inv, out);
                    }
                    write!(out, "]").unwrap();
                }
                writeln!(out).unwrap();
            }
            ItemKind::Fn(f) => {
                write_canonical_fn(f, prefix, None, out);
            }
            ItemKind::Impl(im) => {
                let mut target = String::new();
                write_canonical_type(&im.target_ty, &mut target);
                let owner = if let Some(ref tr) = im.trait_ty {
                    let mut tr_s = String::new();
                    write_canonical_type(tr, &mut tr_s);
                    format!("impl<{tr_s}> {target}")
                } else {
                    format!("impl {target}")
                };
                for m in &im.methods {
                    write_canonical_fn(m, prefix, Some(&owner), out);
                }
            }
            ItemKind::Extend(ex) => {
                let mut target = String::new();
                write_canonical_type(&ex.target_ty, &mut target);
                let owner = format!("extend {target}");
                for m in &ex.methods {
                    write_canonical_fn(m, prefix, Some(&owner), out);
                }
            }
            ItemKind::Trait(tr) => {
                let owner = format!("trait {}", tr.name);
                for m in &tr.methods {
                    write_canonical_fn(m, prefix, Some(&owner), out);
                }
            }
            ItemKind::ExternSpec(es) => {
                writeln!(
                    out,
                    "extern_spec {prefix}{} link={:?}",
                    es.lib_name, es.link_lib
                )
                .unwrap();
                for m in &es.methods {
                    write!(out, "  extern_fn {} alias={:?} ", m.name, m.extern_alias).unwrap();
                    write_canonical_fn_sig(m, out);
                    writeln!(out).unwrap();
                }
            }
            ItemKind::Enum(en) => {
                write!(out, "enum {prefix}{}", en.name).unwrap();
                write_canonical_generics(&en.generics, out);
                write!(out, " {{").unwrap();
                for (i, v) in en.variants.iter().enumerate() {
                    if i > 0 {
                        write!(out, ", ").unwrap();
                    }
                    write!(out, "{}", v.name).unwrap();
                    if !v.fields.is_empty() {
                        write!(out, "(").unwrap();
                        for (j, fty) in v.fields.iter().enumerate() {
                            if j > 0 {
                                write!(out, ", ").unwrap();
                            }
                            write_canonical_type(fty, out);
                        }
                        write!(out, ")").unwrap();
                    }
                }
                writeln!(out, "}}").unwrap();
            }
            ItemKind::Factory(_) => {}
        }
    }
}

fn write_canonical_fn(f: &FnDecl, prefix: &str, owner: Option<&str>, out: &mut String) {
    let include_sig = f.modifiers.is_verified
        || f.modifiers.is_total
        || f.modifiers.is_spec
        || f.modifiers.trusted_reason.is_some()
        || !f.contracts.is_empty();
    if include_sig {
        match owner {
            Some(o) => write!(out, "fn {prefix}{o}::{} ", f.name).unwrap(),
            None => write!(out, "fn {prefix}{} ", f.name).unwrap(),
        }
        write_canonical_fn_sig(f, out);
        if f.modifiers.is_spec {
            if let Some(ref body) = f.body {
                write!(out, " spec_body=").unwrap();
                match body {
                    FnBody::Expr(e) => write_canonical_expr(e, out),
                    FnBody::Block(stmts) => {
                        write!(out, "{{").unwrap();
                        for s in stmts {
                            write_canonical_stmt(s, out);
                            write!(out, "; ").unwrap();
                        }
                        write!(out, "}}").unwrap();
                    }
                }
            }
        }
        writeln!(out).unwrap();
    }
    // Always hash any `trusted(...) do ... end` blocks inside ANY function body so adding,
    // removing, or modifying a trusted block invalidates `specs.lock`.
    if let Some(ref body) = f.body {
        let mut tblocks = Vec::new();
        let fn_label = match owner {
            Some(o) => format!("{prefix}{o}::{}", f.name),
            None => format!("{prefix}{}", f.name),
        };
        match body {
            FnBody::Expr(e) => collect_trusted_expr(
                e,
                &fn_label,
                None,
                f.modifiers.trusted_reason.is_some(),
                &mut tblocks,
            ),
            FnBody::Block(stmts) => {
                for s in stmts {
                    collect_trusted_stmt(
                        s,
                        &fn_label,
                        None,
                        f.modifiers.trusted_reason.is_some(),
                        &mut tblocks,
                    );
                }
            }
        }
        for tb in tblocks {
            writeln!(out, "body_tcb {} {} :: {}", tb.kind, tb.name, tb.reason).unwrap();
        }
    }
}

fn write_canonical_fn_sig(f: &FnDecl, out: &mut String) {
    write!(out, "mods={:?}", f.modifiers).unwrap();
    write_canonical_generics(&f.generics, out);
    write!(out, " params=(").unwrap();
    for (i, p) in f.params.iter().enumerate() {
        if i > 0 {
            write!(out, ", ").unwrap();
        }
        match p {
            Param::Regular {
                mode,
                name,
                ty,
                default,
                ..
            } => {
                write!(out, "{mode:?} {name}: ").unwrap();
                write_canonical_type(ty, out);
                if let Some(d) = default {
                    write!(out, " = ").unwrap();
                    write_canonical_expr(d, out);
                }
            }
            Param::Uses { items, .. } => {
                write!(out, "uses[").unwrap();
                for (j, it) in items.iter().enumerate() {
                    if j > 0 {
                        write!(out, ", ").unwrap();
                    }
                    write!(out, "{}{}", if it.is_mut { "mut " } else { "" }, it.field).unwrap();
                }
                write!(out, "]").unwrap();
            }
        }
    }
    write!(out, ")").unwrap();
    if let Some(r) = &f.ret {
        write!(out, " -> ").unwrap();
        if let Some(b) = &r.binding {
            write!(out, "{b}: ").unwrap();
        }
        write_canonical_type(&r.ty, out);
    }
    write!(out, " contracts=[").unwrap();
    for (i, c) in f.contracts.iter().enumerate() {
        if i > 0 {
            write!(out, "; ").unwrap();
        }
        write!(out, "{:?}: ", c.kind).unwrap();
        write_canonical_expr(&c.expr, out);
    }
    write!(out, "]").unwrap();
}

fn write_canonical_generics(generics: &[GenericParam], out: &mut String) {
    if generics.is_empty() {
        return;
    }
    write!(out, "[").unwrap();
    for (i, g) in generics.iter().enumerate() {
        if i > 0 {
            write!(out, ", ").unwrap();
        }
        match g {
            GenericParam::Type { name, bounds, .. } => {
                write!(out, "{name}").unwrap();
                if !bounds.is_empty() {
                    write!(out, ": ").unwrap();
                    for (j, b) in bounds.iter().enumerate() {
                        if j > 0 {
                            write!(out, " + ").unwrap();
                        }
                        write_canonical_type(b, out);
                    }
                }
            }
            GenericParam::Const { name, ty, .. } => {
                write!(out, "const {name}: ").unwrap();
                write_canonical_type(ty, out);
            }
        }
    }
    write!(out, "]").unwrap();
}

fn write_canonical_type(ty: &TypeExpr, out: &mut String) {
    match &ty.kind {
        TypeKind::Named { path, args } => {
            write!(out, "{}", path.join("::")).unwrap();
            if !args.is_empty() {
                write!(out, "[").unwrap();
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        write!(out, ", ").unwrap();
                    }
                    match a {
                        TypeArg::Type(t) => write_canonical_type(t, out),
                        TypeArg::ConstExpr(e) => write_canonical_expr(e, out),
                    }
                }
                write!(out, "]").unwrap();
            }
        }
        TypeKind::Tuple(elems) => {
            write!(out, "(").unwrap();
            for (i, e) in elems.iter().enumerate() {
                if i > 0 {
                    write!(out, ", ").unwrap();
                }
                write_canonical_type(e, out);
            }
            write!(out, ")").unwrap();
        }
        TypeKind::Optional(inner) => {
            write_canonical_type(inner, out);
            write!(out, "?").unwrap();
        }
        TypeKind::Any(inner) => {
            write!(out, "any ").unwrap();
            write_canonical_type(inner, out);
        }
        TypeKind::Mut(inner) => {
            write!(out, "mut ").unwrap();
            write_canonical_type(inner, out);
        }
        TypeKind::Sum(elems) => {
            for (i, e) in elems.iter().enumerate() {
                if i > 0 {
                    write!(out, " | ").unwrap();
                }
                write_canonical_type(e, out);
            }
        }
        TypeKind::Fn { params, ret } => {
            write!(out, "Fn(").unwrap();
            for (i, p) in params.iter().enumerate() {
                if i > 0 {
                    write!(out, ", ").unwrap();
                }
                write_canonical_type(p, out);
            }
            write!(out, ") -> ").unwrap();
            write_canonical_type(ret, out);
        }
    }
}

fn write_canonical_pattern(pat: &Pattern, out: &mut String) {
    match pat {
        Pattern::Wildcard => write!(out, "_").unwrap(),
        Pattern::Ident(s) => write!(out, "{s}").unwrap(),
        Pattern::Literal(e) => write_canonical_expr(e, out),
        Pattern::Range {
            start,
            end,
            inclusive,
        } => {
            write_canonical_expr(start, out);
            write!(out, "{}", if *inclusive { "..=" } else { "..." }).unwrap();
            write_canonical_expr(end, out);
        }
        Pattern::Or(pats) => {
            write!(out, "or(").unwrap();
            for (i, p) in pats.iter().enumerate() {
                if i > 0 {
                    write!(out, " | ").unwrap();
                }
                write_canonical_pattern(p, out);
            }
            write!(out, ")").unwrap();
        }
        Pattern::Tuple(pats) => {
            write!(out, "(").unwrap();
            for (i, p) in pats.iter().enumerate() {
                if i > 0 {
                    write!(out, ", ").unwrap();
                }
                write_canonical_pattern(p, out);
            }
            write!(out, ")").unwrap();
        }
        Pattern::Variant { path, args } => {
            write!(out, "{}(", path.join("::")).unwrap();
            for (i, p) in args.iter().enumerate() {
                if i > 0 {
                    write!(out, ", ").unwrap();
                }
                write_canonical_pattern(p, out);
            }
            write!(out, ")").unwrap();
        }
    }
}

fn write_canonical_stmt(stmt: &Stmt, out: &mut String) {
    match &stmt.kind {
        StmtKind::Expr(e) => write_canonical_expr(e, out),
        StmtKind::TypedLet { name, ty, value } => {
            write!(out, "let {name}: ").unwrap();
            write_canonical_type(ty, out);
            write!(out, " = ").unwrap();
            write_canonical_expr(value, out);
        }
        StmtKind::Assign { target, op, value } => {
            match target {
                AssignTarget::Expr(e) => write_canonical_expr(e, out),
                AssignTarget::Tuple(ns) => write!(out, "({})", ns.join(", ")).unwrap(),
                AssignTarget::Multi(es) => {
                    for (i, e) in es.iter().enumerate() {
                        if i > 0 {
                            write!(out, ", ").unwrap();
                        }
                        write_canonical_expr(e, out);
                    }
                }
                AssignTarget::StructFields(fs) => {
                    write!(out, "{{").unwrap();
                    for (i, (f, l)) in fs.iter().enumerate() {
                        if i > 0 {
                            write!(out, ", ").unwrap();
                        }
                        write!(out, "{f}:{l}").unwrap();
                    }
                    write!(out, "}}").unwrap();
                }
            }
            write!(out, " {op:?} ").unwrap();
            write_canonical_expr(value, out);
        }
        StmtKind::Return { value, guard } => {
            write!(out, "return").unwrap();
            if let Some(e) = value {
                write!(out, " ").unwrap();
                write_canonical_expr(e, out);
            }
            if let Some(g) = guard {
                match g {
                    PostfixGuard::If(c) => {
                        write!(out, " if ").unwrap();
                        write_canonical_expr(c, out);
                    }
                    PostfixGuard::Unless(c) => {
                        write!(out, " unless ").unwrap();
                        write_canonical_expr(c, out);
                    }
                }
            }
        }
        StmtKind::Break { guard } => {
            write!(out, "break").unwrap();
            if let Some(g) = guard {
                match g {
                    PostfixGuard::If(c) => {
                        write!(out, " if ").unwrap();
                        write_canonical_expr(c, out);
                    }
                    PostfixGuard::Unless(c) => {
                        write!(out, " unless ").unwrap();
                        write_canonical_expr(c, out);
                    }
                }
            }
        }
        StmtKind::Next { guard } => {
            write!(out, "next").unwrap();
            if let Some(g) = guard {
                match g {
                    PostfixGuard::If(c) => {
                        write!(out, " if ").unwrap();
                        write_canonical_expr(c, out);
                    }
                    PostfixGuard::Unless(c) => {
                        write!(out, " unless ").unwrap();
                        write_canonical_expr(c, out);
                    }
                }
            }
        }
        StmtKind::While {
            cond,
            contracts,
            body,
        } => {
            write!(out, "while ").unwrap();
            write_canonical_expr(cond, out);
            for c in contracts {
                write!(out, " {:?} ", c.kind).unwrap();
                write_canonical_expr(&c.expr, out);
            }
            write!(out, " {{").unwrap();
            for s in body {
                write_canonical_stmt(s, out);
                write!(out, "; ").unwrap();
            }
            write!(out, "}}").unwrap();
        }
        StmtKind::For {
            pattern,
            iter,
            body,
        } => {
            write!(out, "for ").unwrap();
            write_canonical_pattern(pattern, out);
            write!(out, " in ").unwrap();
            write_canonical_expr(iter, out);
            write!(out, " {{").unwrap();
            for s in body {
                write_canonical_stmt(s, out);
                write!(out, "; ").unwrap();
            }
            write!(out, "}}").unwrap();
        }
        StmtKind::Defer(body) => {
            write!(out, "defer {{").unwrap();
            for s in body {
                write_canonical_stmt(s, out);
                write!(out, "; ").unwrap();
            }
            write!(out, "}}").unwrap();
        }
        StmtKind::Proof(body) => {
            write!(out, "proof {{").unwrap();
            for s in body {
                write_canonical_stmt(s, out);
                write!(out, "; ").unwrap();
            }
            write!(out, "}}").unwrap();
        }
    }
}

fn write_canonical_expr(expr: &Expr, out: &mut String) {
    match &expr.kind {
        ExprKind::IntLit(s) => write!(out, "int({s})").unwrap(),
        ExprKind::FloatLit(s) => write!(out, "float({s})").unwrap(),
        ExprKind::CharLit(c) => write!(out, "char({c:?})").unwrap(),
        ExprKind::BoolLit(b) => write!(out, "bool({b})").unwrap(),
        ExprKind::Nil => write!(out, "nil").unwrap(),
        ExprKind::StringLit(s) => write!(out, "str({s:?})").unwrap(),
        ExprKind::Symbol(s) => write!(out, "sym({s})").unwrap(),
        ExprKind::Ident(s) => write!(out, "id({s})").unwrap(),
        ExprKind::FieldRef(s) => write!(out, "@{s}").unwrap(),
        ExprKind::InterpolatedString(parts) => {
            write!(out, "istr(").unwrap();
            for p in parts {
                match p {
                    StringPart::Literal(s) => write!(out, "{s:?},").unwrap(),
                    StringPart::Expr(e) => {
                        write_canonical_expr(e, out);
                        write!(out, ",").unwrap();
                    }
                }
            }
            write!(out, ")").unwrap();
        }
        ExprKind::ArrayLit(es) => {
            write!(out, "[").unwrap();
            for (i, e) in es.iter().enumerate() {
                if i > 0 {
                    write!(out, ", ").unwrap();
                }
                write_canonical_expr(e, out);
            }
            write!(out, "]").unwrap();
        }
        ExprKind::Tuple(es) => {
            write!(out, "(").unwrap();
            for (i, e) in es.iter().enumerate() {
                if i > 0 {
                    write!(out, ", ").unwrap();
                }
                write_canonical_expr(e, out);
            }
            write!(out, ")").unwrap();
        }
        ExprKind::Unary { op, expr } => {
            write!(out, "({op:?} ").unwrap();
            write_canonical_expr(expr, out);
            write!(out, ")").unwrap();
        }
        ExprKind::Binary { op, left, right } => {
            write!(out, "(").unwrap();
            write_canonical_expr(left, out);
            write!(out, " {op:?} ").unwrap();
            write_canonical_expr(right, out);
            write!(out, ")").unwrap();
        }
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => {
            write!(out, "range(").unwrap();
            if let Some(s) = start {
                write_canonical_expr(s, out);
            }
            write!(out, "{}", if *inclusive { "..=" } else { "..." }).unwrap();
            if let Some(e) = end {
                write_canonical_expr(e, out);
            }
            write!(out, ")").unwrap();
        }
        ExprKind::Path { base, member } => {
            write_canonical_expr(base, out);
            write!(out, "::{member}").unwrap();
        }
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav,
        } => {
            write_canonical_expr(base, out);
            write!(out, "{}{field}", if *safe_nav { "?." } else { "." }).unwrap();
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            write_canonical_expr(callee, out);
            write!(out, "(").unwrap();
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    write!(out, ", ").unwrap();
                }
                if let Some(n) = &a.name {
                    write!(out, "{n}: ").unwrap();
                }
                write_canonical_expr(&a.value, out);
            }
            write!(out, ")").unwrap();
            if let Some(b) = block {
                write!(out, " do |{}| ", b.params.join(",")).unwrap();
                for s in &b.body {
                    write_canonical_stmt(s, out);
                    write!(out, "; ").unwrap();
                }
                write!(out, "end").unwrap();
            }
        }
        ExprKind::Index { base, index } => {
            write_canonical_expr(base, out);
            write!(out, "[").unwrap();
            write_canonical_expr(index, out);
            write!(out, "]").unwrap();
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            write!(out, "if ").unwrap();
            match cond.as_ref() {
                IfCond::Expr(e) => write_canonical_expr(e, out),
                IfCond::Binding { pattern, value } => {
                    write_canonical_pattern(pattern, out);
                    write!(out, " = ").unwrap();
                    write_canonical_expr(value, out);
                }
            }
            write!(out, " {{").unwrap();
            for s in then_branch {
                write_canonical_stmt(s, out);
                write!(out, "; ").unwrap();
            }
            write!(out, "}}").unwrap();
            for (c, b) in elsifs {
                write!(out, " elsif ").unwrap();
                match c {
                    IfCond::Expr(e) => write_canonical_expr(e, out),
                    IfCond::Binding { pattern, value } => {
                        write_canonical_pattern(pattern, out);
                        write!(out, " = ").unwrap();
                        write_canonical_expr(value, out);
                    }
                }
                write!(out, " {{").unwrap();
                for s in b {
                    write_canonical_stmt(s, out);
                    write!(out, "; ").unwrap();
                }
                write!(out, "}}").unwrap();
            }
            if let Some(eb) = else_branch {
                write!(out, " else {{").unwrap();
                for s in eb {
                    write_canonical_stmt(s, out);
                    write!(out, "; ").unwrap();
                }
                write!(out, "}}").unwrap();
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            write!(out, "match ").unwrap();
            write_canonical_expr(scrutinee, out);
            write!(out, " {{").unwrap();
            for arm in arms {
                write!(out, " when ").unwrap();
                write_canonical_pattern(&arm.pattern, out);
                write!(out, " => ").unwrap();
                for s in &arm.body {
                    write_canonical_stmt(s, out);
                    write!(out, "; ").unwrap();
                }
            }
            write!(out, "}}").unwrap();
        }
        ExprKind::OrControl { expr, fallback } => {
            write_canonical_expr(expr, out);
            write!(out, " or ").unwrap();
            match fallback {
                OrFallback::Return(opt) => {
                    write!(out, "return").unwrap();
                    if let Some(e) = opt {
                        write!(out, " ").unwrap();
                        write_canonical_expr(e, out);
                    }
                }
                OrFallback::Next => write!(out, "next").unwrap(),
                OrFallback::Break => write!(out, "break").unwrap(),
                OrFallback::Expr(e) => write_canonical_expr(e, out),
                OrFallback::Block(stmts) => {
                    write!(out, "{{").unwrap();
                    for s in stmts {
                        write_canonical_stmt(s, out);
                        write!(out, "; ").unwrap();
                    }
                    write!(out, "}}").unwrap();
                }
            }
        }
        ExprKind::Lambda {
            params,
            body,
            block_body,
            ..
        } => {
            write!(out, "|{}| ", params.join(",")).unwrap();
            if let Some(stmts) = block_body {
                write!(out, "do ").unwrap();
                for s in stmts {
                    write_canonical_stmt(s, out);
                    write!(out, "; ").unwrap();
                }
                write!(out, "end").unwrap();
            } else {
                write_canonical_expr(body, out);
            }
        }
        ExprKind::TrustedBlock { reason, body } => {
            write!(out, "trusted({reason:?}) {{").unwrap();
            for s in body {
                write_canonical_stmt(s, out);
                write!(out, "; ").unwrap();
            }
            write!(out, "}}").unwrap();
        }
        ExprKind::SaturatingBlock { body } => {
            write!(out, "saturating {{").unwrap();
            for s in body {
                write_canonical_stmt(s, out);
                write!(out, "; ").unwrap();
            }
            write!(out, "}}").unwrap();
        }
        ExprKind::FastMathBlock { body } => {
            write!(out, "fast_math {{").unwrap();
            for s in body {
                write_canonical_stmt(s, out);
                write!(out, "; ").unwrap();
            }
            write!(out, "}}").unwrap();
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            write!(out, "dispatch cpu {{").unwrap();
            for arm in arms {
                write!(out, "when {}({:?}) {{", arm.arch, arm.features).unwrap();
                for s in &arm.body {
                    write_canonical_stmt(s, out);
                    write!(out, "; ").unwrap();
                }
                write!(out, "}} ").unwrap();
            }
            write!(out, "else {{").unwrap();
            for s in fallback {
                write_canonical_stmt(s, out);
                write!(out, "; ").unwrap();
            }
            write!(out, "}}}}").unwrap();
        }
        ExprKind::DispatchGpu { arms, fallback } => {
            write!(out, "dispatch gpu {{").unwrap();
            for arm in arms {
                write!(out, "when {:?} {{", arm.capabilities).unwrap();
                for s in &arm.body {
                    write_canonical_stmt(s, out);
                    write!(out, "; ").unwrap();
                }
                write!(out, "}} ").unwrap();
            }
            write!(out, "else {{").unwrap();
            for s in fallback {
                write_canonical_stmt(s, out);
                write!(out, "; ").unwrap();
            }
            write!(out, "}}}}").unwrap();
        }
        ExprKind::Forall { var, domain, body } => {
            write!(out, "forall {var} in ").unwrap();
            write_canonical_expr(domain, out);
            write!(out, ": ").unwrap();
            write_canonical_expr(body, out);
        }
        ExprKind::StructUpdate { base, updates } => {
            write_canonical_expr(base, out);
            write!(out, " with {{").unwrap();
            for (i, (k, v)) in updates.iter().enumerate() {
                if i > 0 {
                    write!(out, ", ").unwrap();
                }
                write!(out, "{k}: ").unwrap();
                write_canonical_expr(v, out);
            }
            write!(out, "}}").unwrap();
        }
        ExprKind::MapLit(kvs) => {
            write!(out, "{{").unwrap();
            for (i, (k, v)) in kvs.iter().enumerate() {
                if i > 0 {
                    write!(out, ", ").unwrap();
                }
                write_canonical_expr(k, out);
                write!(out, " => ").unwrap();
                write_canonical_expr(v, out);
            }
            write!(out, "}}").unwrap();
        }
        ExprKind::Yield(args) => {
            write!(out, "yield(").unwrap();
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    write!(out, ", ").unwrap();
                }
                write_canonical_expr(a, out);
            }
            write!(out, ")").unwrap();
        }
        ExprKind::Spread(inner) => {
            write!(out, "...").unwrap();
            write_canonical_expr(inner, out);
        }
        ExprKind::MethodRef { receiver, method } => {
            write_canonical_expr(receiver, out);
            write!(out, "#{method}").unwrap();
        }
    }
}

// ==================== Native Demantoid Formal Contract Verifier ====================

pub fn verify_program(
    checked: &CheckedProgram,
    opts: &VerifyOptions,
) -> Result<VerifyOutcome, Vec<Diagnostic>> {
    let start = Instant::now();
    let audit = audit_program(checked);
    let module = audit.module.clone();

    let mut lowerer = VirLowerer::new(checked);
    let vir_mod = lowerer.lower_module(&module)?;
    let theorems_generated = vir_mod.obligations.len();

    let mut cert = String::new();
    writeln!(
        cert,
        "# Demantoid Native Formal Verification Certificate (module `{module}`)"
    )
    .unwrap();
    writeln!(cert, "# Engine: demantoid-verify pure-Rust exact LIA + GMI + Bitwise + MVS").unwrap();
    writeln!(cert, "# Obligations: {theorems_generated}").unwrap();
    writeln!(cert).unwrap();

    if theorems_generated == 0 {
        if let Some(dir) = &opts.emit_cert_dir {
            write_certificate_file(dir, &module, &cert)?;
        }
        return Ok(VerifyOutcome {
            module,
            theorems_generated: 0,
            theorems_proved: 0,
            certificate: cert,
            verified: false,
            audit,
        });
    }

    if !opts.run_verifier {
        for ob in &vir_mod.obligations {
            writeln!(cert, "[PENDING] {} ({}): {}", ob.name, ob.fn_name, ob.goal).unwrap();
        }
        if let Some(dir) = &opts.emit_cert_dir {
            write_certificate_file(dir, &module, &cert)?;
        }
        return Ok(VerifyOutcome {
            module,
            theorems_generated,
            theorems_proved: 0,
            certificate: cert,
            verified: false,
            audit,
        });
    }

    let mut proved = 0usize;
    let mut failures: Vec<Diagnostic> = Vec::new();

    for ob in &vir_mod.obligations {
        let kind_label = match &ob.kind {
            ObligationKind::DivSafe => "division safety".to_string(),
            ObligationKind::CallRequires { callee } => {
                format!("call precondition for `{callee}`")
            }
            ObligationKind::Decreases { callee } => {
                format!("termination (`decreases`) for `{callee}`")
            }
            ObligationKind::ExactCast => "exact integer cast bounds".to_string(),
            ObligationKind::Ensures => "postcondition (`ensures`)".to_string(),
            ObligationKind::StructInvariant { struct_name } => {
                format!("struct invariant for `{struct_name}`")
            }
            ObligationKind::LoopInvariantInit => "loop invariant initiation".to_string(),
            ObligationKind::LoopInvariantPreserve => "loop invariant preservation".to_string(),
            ObligationKind::LoopDecreases => "loop termination (`decreases`)".to_string(),
            ObligationKind::ProofLemma { lemma } => format!("proof lemma `{lemma}`"),
            ObligationKind::GpuBoundsSafe => "GPU buffer bounds safety (`0 <= idx < len`)".to_string(),
        };

        match prove_obligation(&vir_mod, ob) {
            ProofResult::Proved { branches } => {
                proved += 1;
                writeln!(
                    cert,
                    "[PROVED] {} ({kind_label}, {branches} branch{}): {}",
                    ob.name,
                    if branches == 1 { "" } else { "es" },
                    ob.goal
                )
                .unwrap();
            }
            ProofResult::Failed {
                reason,
                counterexample,
            } => {
                let cex_note = match counterexample {
                    Some(ref cex) if !cex.is_empty() => {
                        format!("\n  counterexample: {}", format_counterexample(cex))
                    }
                    _ => String::new(),
                };
                writeln!(cert, "[FAILED] {} ({kind_label}): {reason}{cex_note}", ob.name).unwrap();
                failures.push(Diagnostic::new(
                    format!(
                        "formal verification failed in Demantoid native verifier (module `{module}`, fn `{}`, obligation `{}` [{kind_label}]): {reason}\n  goal: {}{cex_note}",
                        ob.fn_name, ob.name, ob.goal
                    ),
                    ob.span,
                ));
            }
        }
    }

    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    writeln!(
        cert,
        "\n# Summary: {proved}/{theorems_generated} proved in {elapsed_ms:.2} ms"
    )
    .unwrap();

    if let Some(dir) = &opts.emit_cert_dir {
        write_certificate_file(dir, &module, &cert)?;
    }

    if !failures.is_empty() {
        return Err(failures);
    }

    Ok(VerifyOutcome {
        module,
        theorems_generated,
        theorems_proved: proved,
        certificate: cert,
        verified: true,
        audit,
    })
}

fn write_certificate_file(dir: &std::path::Path, module: &str, cert: &str) -> Result<(), Vec<Diagnostic>> {
    let _ = std::fs::create_dir_all(dir);
    let out_file = dir.join(format!("{module}.vir.txt"));
    std::fs::write(&out_file, cert).map_err(|e| {
        vec![Diagnostic::new(
            format!(
                "failed to write verification certificate `{}`: {e}",
                out_file.display()
            ),
            Span::default(),
        )]
    })
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                write!(out, "\\u{:04x}", c as u32).unwrap();
            }
            c => out.push(c),
        }
    }
    out
}

// Minimal, dependency-free SHA-256 for `specs.lock`
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        let vals = [a, b, c, d, e, f, g, hh];
        for i in 0..8 {
            h[i] = h[i].wrapping_add(vals[i]);
        }
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        write!(hex, "{word:08x}").unwrap();
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;
    use demantoid_typeck::check_str;

    #[test]
    fn verifier_proves_valid_contracts_and_safe_div() {
        let src = r#"
module VerifiedMath

type NonZeroI64 = Int64 where self != 0

verified total def max_i64(x: Int64, y: Int64) -> res: Int64
  ensures res >= x && res >= y
  ensures res == x || res == y

  if x >= y then x else y end
end

verified total def clamp_i64(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures  res >= lo && res <= hi

  if x < lo
    lo
  elsif x > hi
    hi
  else
    x
  end
end

verified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  res == a / b

  a / b
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should mathematically prove all theorems");
        assert!(outcome.is_verified());
        assert_eq!(outcome.theorems_proved, 5); // 2 ensures max + 1 ensures clamp + 1 div_safe + 1 ensures safe_div
    }

    #[test]
    fn verifier_proves_mvs_financial_conservation() {
        let src = r#"
module BankVerify

struct Account
  balance: UInt64
end

verified total def transfer!(mut from: Account, mut to: Account, amount: UInt64)
  requires from.balance >= amount
  requires to.balance + amount <= UInt64::MAX
  ensures  from.balance + to.balance == old(from.balance) + old(to.balance)
  ensures  from.balance == old(from.balance) - amount
  ensures  to.balance   == old(to.balance) + amount

  from.balance -= amount
  to.balance   += amount
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should prove financial conservation without Separation Logic!");
        assert!(outcome.is_verified());
        assert_eq!(outcome.theorems_proved, 3);
    }

    #[test]
    fn verifier_rejects_unsafe_signed_division_missing_min_overflow_guard() {
        let src = r#"
module UnsafeDiv

type NonZeroI64 = Int64 where self != 0

verified total def bad_div(a: Int64, b: NonZeroI64) -> res: Int64
  a / b
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let err = verify_program(&checked, &VerifyOptions::default())
            .expect_err("native verifier MUST reject Int64::MIN / -1 trap!");
        assert!(err[0].message.contains("Demantoid native verifier"));
        assert!(err[0].message.contains("-9223372036854775808"));
    }

    #[test]
    fn verifier_rejects_false_postcondition() {
        let src = r#"
module BadPost

verified total def broken_inc(x: Int64) -> res: Int64
  requires x < Int64::MAX
  ensures  res > x

  x - 1
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let err = verify_program(&checked, &VerifyOptions::default())
            .expect_err("native verifier MUST reject false postcondition!");
        assert!(err[0].message.contains("Demantoid native verifier"));
        assert!(err[0].message.contains("broken_inc"));
    }

    #[test]
    fn audit_reports_extern_alias_and_link_lib() {
        let src = r#"
module AuditAlias

extern_spec("sqlite3", link: "sqlite3")
  def open!(path: CStr) -> Int32 as "sqlite3_open"
  def close!(db: RawPtr) -> Int32 as "sqlite3_close"
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let report = audit_program(&checked);
        assert_eq!(report.entries.len(), 2);
        assert_eq!(report.entries[0].name, "sqlite3::open!");
        assert!(report.entries[0].reason.contains("sqlite3_open"));
        assert!(report.entries[0].reason.contains("-lsqlite3"));
        assert_eq!(report.entries[1].name, "sqlite3::close!");
        assert!(report.entries[1].reason.contains("sqlite3_close"));
    }

    #[test]
    fn audit_is_transitive_across_imported_modules() {
        let imp_src = r#"
module StdSys

extern_spec("libc")
  def sys_getpid -> Int32 as "getpid"
end

trusted(reason: "raw syscall wrapper") def raw_pid -> Int32
  libc.sys_getpid
end

pub def safe_pid -> Int32
  trusted(reason: "delegates to libc getpid") do
    libc.sys_getpid
  end
end
"#;
        let main_src = r#"
module App

verified total def inc(x: Int64) -> res: Int64
  requires x < Int64::MAX
  ensures  res == x + 1
  x + 1
end

def main -> Int32
  safe_pid
end
"#;
        let imp_checked = check_str(imp_src).expect("imp typecheck ok");
        let main_only = check_str(main_src).expect("main typecheck ok");
        let main_only_hash = audit_program(&main_only).specs_hash;

        let combined = demantoid_typeck::check_with_imports(
            main_only.program,
            vec![imp_checked.program],
        )
        .expect("combined typecheck ok");

        let report = audit_program(&combined);
        // specs_hash hashes imported modules and transitive TCB entries too so
        // `dm verify --check-lock specs.lock` catches changes in imported contracts/TCB!
        assert_ne!(report.specs_hash, main_only_hash);
        // verified/total counts are for the main module
        assert_eq!(report.verified_fns, 1);
        assert_eq!(report.total_fns, 1);
        // TCB entries are transitive: extern_spec + trusted_fn + trusted_block from StdSys
        assert_eq!(report.entries.len(), 3);
        assert!(report.entries.iter().any(|e| e.kind == "extern_spec"
            && e.name == "libc::sys_getpid"
            && e.reason.contains("StdSys")));
        assert!(report.entries.iter().any(|e| e.kind == "trusted_fn"
            && e.name == "StdSys::raw_pid"
            && e.reason.contains("raw syscall wrapper")));
        assert!(report.entries.iter().any(|e| e.kind == "trusted_block"
            && e.name == "StdSys::safe_pid"
            && e.reason.contains("delegates to libc getpid")));
    }

    #[test]
    fn audit_detects_trusted_blocks_in_match_or_defer_block_and_elsif() {
        let src = r#"
module HiddenTrusted

def with_cb(f: Int64) -> Int64 = f

def sneaky(opt: Int64?, flag: Int64) -> Int64
  defer do
    trusted(reason: "hidden in defer") do
      0
    end
  end

  val = opt or trusted(reason: "hidden in or fallback") do
    1
  end

  picked = match flag
  when 0
    trusted(reason: "hidden in match arm") do
      2
    end
  when _
    0
  end

  branch = if flag == 1
    10
  elsif flag == 2
    trusted(reason: "hidden in elsif") do
      3
    end
  else
    0
  end

  with_cb(val) do |x|
    trusted(reason: "hidden in call block") do
      x + picked + branch
    end
  end
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let report = audit_program(&checked);
        let reasons: Vec<&str> = report.entries.iter().map(|e| e.reason.as_str()).collect();
        assert_eq!(report.entries.len(), 5, "all 5 trusted blocks must be audited: {reasons:?}");
        assert!(reasons.contains(&"hidden in defer"));
        assert!(reasons.contains(&"hidden in or fallback"));
        assert!(reasons.contains(&"hidden in match arm"));
        assert!(reasons.contains(&"hidden in elsif"));
        assert!(reasons.contains(&"hidden in call block"));
    }

    #[test]
    fn verifier_proves_elsif_chains_and_guarded_div() {
        let src = r#"
module ElsifVerify

verified total def classify(x: Int64) -> res: Int64
  ensures res >= -1 && res <= 2
  ensures (x < 0 ==> res == -1)
  ensures (x == 0 ==> res == 0)
  ensures (x > 0 && x <= 10 ==> res == 1)
  ensures (x > 10 ==> res == 2)

  if x < 0
    -1
  elsif x == 0
    0
  elsif x <= 10
    1
  else
    2
  end
end

verified total def guarded_div(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b == 1 ==> res == a)

  if b == 0
    0
  elsif b == 1
    a
  elsif b > 1
    a / b
  else
    a / b
  end
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should prove elsif chains and guarded divisions");
        assert!(outcome.is_verified());
        assert_eq!(outcome.theorems_proved, 9); // 5 ensures classify + 2 div_safe + 2 ensures guarded_div
    }

    #[test]
    fn verifier_proves_match_literals_wildcard_ident_and_guarded_div() {
        let src = r#"
module MatchVerify

verified total def http_class(code: Int64) -> res: Int64
  ensures res >= 0 && res <= 3
  ensures (code == 200 ==> res == 1)
  ensures (code == 404 ==> res == 2)
  ensures (code == 500 ==> res == 3)
  ensures (code != 200 && code != 404 && code != 500 ==> res == 0)

  match code
  when 200
    1
  when 404
    2
  when 500
    3
  when _
    0
  end
end

verified total def match_div_wildcard(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b == 1 ==> res == a)

  match b
  when 0
    0
  when 1
    a
  when _
    a / b
  end
end

verified total def match_div_ident_binding(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b != 0 ==> res == a / b)

  match b
  when 0
    0
  when d
    a / d
  end
end

verified total def match_compound_scrutinee(x: Int64) -> res: Int64
  requires x < Int64::MAX
  ensures (x == -1 ==> res == 10)
  ensures (x == 0 ==> res == 20)
  ensures (x > 0 ==> res == x + 1)

  match x + 1
  when 0
    10
  when 1
    20
  when n
    n
  end
end

verified total def match_bool_exhaustive(flag: Bool) -> res: Bool
  ensures (flag == true ==> res == false)
  ensures (flag == false ==> res == true)

  match flag
  when true
    false
  when false
    true
  end
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should prove match expressions and guarded divisions");
        assert!(outcome.is_verified());
        assert!(!outcome.certificate().contains("sorry"));
        // 5 ensures http_class + 1 div_safe + 2 ensures match_div_wildcard
        // + 1 div_safe + 2 ensures match_div_ident_binding
        // + 3 ensures + 1 add-overflow match_compound_scrutinee + 2 ensures match_bool_exhaustive = 17
        assert_eq!(outcome.theorems_proved, 17);
    }

    #[test]
    fn verifier_proves_match_with_negative_literal_pattern_ast() {
        // Directly construct a `Pattern::Literal(UnaryOp::Neg(1))` arm to verify
        // VIR lowering and division-safety guards for negative literal patterns.
        let src = r#"
module MatchNegLit

verified total def safe_neg_match(a: Int64, b: Int64) -> res: Int64
  ensures (b == 0 ==> res == 0)
  ensures (b == -1 ==> res == 1)

  match b
  when 0
    0
  when 1
    1
  when _
    a / b
  end
end
"#;
        let mut checked = check_str(src).expect("typecheck ok");
        // Replace `when 1` with `when -1` in the AST
        if let ItemKind::Fn(f) = &mut checked.program.items[0].kind {
            if let Some(FnBody::Block(stmts)) = &mut f.body {
                if let StmtKind::Expr(Expr {
                    kind: ExprKind::Match { arms, .. },
                    ..
                }) = &mut stmts[0].kind
                {
                    arms[1].pattern = Pattern::Literal(Expr {
                        kind: ExprKind::Unary {
                            op: UnaryOp::Neg,
                            expr: Box::new(Expr {
                                kind: ExprKind::IntLit("1".to_string()),
                                span: Span::default(),
                            }),
                        },
                        span: Span::default(),
                    });
                }
            }
        }
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should prove division safety when `when 0` and `when -1` exclude traps");
        assert!(outcome.is_verified());
        assert_eq!(outcome.theorems_proved, 3); // 1 div_safe + 2 ensures
    }

    #[test]
    fn verifier_proves_guarded_returns_if_and_unless_with_div_safety() {
        let src = r#"
module GuardedReturnVerify

verified total def safe_ratio_if(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b != 0 ==> res == a / b)

  return 0 if b == 0
  a / b
end

verified total def safe_ratio_unless(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b != 0 ==> res == a / b)

  return 0 unless b != 0
  a / b
end

verified total def safe_ratio_unless_in_val(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b != 0 ==> res == a / b)

  return a / b unless b == 0
  0
end

verified total def fully_guarded_div(a: Int64, b: Int64) -> res: Int64
  ensures (b == 0 ==> res == 0)
  ensures (a == Int64::MIN && b == -1 ==> res == Int64::MAX)

  return 0 if b == 0
  return Int64::MAX if a == Int64::MIN && b == -1
  a / b
end

verified total def branch_guarded_return(a: Int64, b: Int64, flag: Bool) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)

  if flag
    return 0 if b == 0
    a / b
  else
    return 0 unless b != 0
    a / b
  end
end

verified total def match_arm_guarded_return(a: Int64, b: Int64, mode: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (mode == 0 ==> res == 0)
  ensures  (b == 0 ==> res == 0)

  match mode
  when 0
    0
  when _
    return 0 if b == 0
    a / b
  end
end

struct Wallet
  balance: UInt64
end

verified total def maybe_debit!(mut w: Wallet, amount: UInt64)
  ensures (old(w.balance) < amount ==> w.balance == old(w.balance))
  ensures (old(w.balance) >= amount ==> w.balance == old(w.balance) - amount)

  return if w.balance < amount
  w.balance -= amount
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should prove all guarded return contracts and div safety");
        assert!(outcome.is_verified());
        assert!(!outcome.certificate().contains("sorry"));
        // safe_ratio_if: 1 div + 2 ensures = 3
        // safe_ratio_unless: 1 div + 2 ensures = 3
        // safe_ratio_unless_in_val: 1 div + 2 ensures = 3
        // fully_guarded_div: 1 div + 2 ensures = 3
        // branch_guarded_return: 2 div + 1 ensures = 3
        // match_arm_guarded_return: 1 div + 2 ensures = 3
        // maybe_debit!: 2 ensures = 2
        assert_eq!(outcome.theorems_proved, 20);
    }

    #[test]
    fn verifier_proves_bool_not_and_compound_refinement_edge_cases() {
        let src = r#"
module BoolEdgeCases

type Percent = Int64 where self >= 0 && self <= 100

verified total def complement_pct(p: Percent) -> res: Int64
  ensures res >= 0 && res <= 100
  ensures res + p == 100

  100 - p
end

verified total def is_nonzero(x: Int64) -> res: Bool
  ensures (x == 0 ==> res == false)
  ensures (x != 0 ==> res == true)

  !(x == 0)
end

verified total def choose_flag(flag: Bool, a: Int64, b: Int64) -> res: Int64
  ensures (flag ==> res == a)
  ensures (!flag ==> res == b)

  return a if flag
  b
end

verified total def choose_unless_flag(flag: Bool, a: Int64, b: Int64) -> res: Int64
  ensures (!flag ==> res == a)
  ensures (flag ==> res == b)

  return a unless flag
  b
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should prove Bool, UnaryOp::Not, and compound refinement predicates");
        assert!(outcome.is_verified());
        assert_eq!(outcome.theorems_proved, 9); // includes arithmetic overflow check
    }

    #[test]
    fn verifier_rejects_unguarded_div_after_wrong_return_guard() {
        let src = r#"
module BadGuardDiv

verified total def bad_guard(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)

  return 0 if b == 1
  a / b
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let err = verify_program(&checked, &VerifyOptions::default())
            .expect_err("native verifier MUST reject division when early return only guards b == 1!");
        assert!(err[0].message.contains("Demantoid native verifier"));
        assert!(err[0].message.contains("b = 0"));
    }

    #[test]
    fn verifier_rejects_unguarded_div_in_match_arm() {
        let src = r#"
module BadMatchDiv

verified total def bad_match_div(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)

  match b
  when 1
    a
  when _
    a / b
  end
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let err = verify_program(&checked, &VerifyOptions::default())
            .expect_err("native verifier MUST reject division in wildcard arm when 0 is not excluded!");
        assert!(err[0].message.contains("Demantoid native verifier"));
        assert!(err[0].message.contains("b = 0"));
    }

    #[test]
    fn verifier_proves_match_or_and_range_patterns_with_div_safety() {
        let src = r#"
module MatchOrRangeVerify

verified total def days_in_month(m: Int64) -> res: Int64
  requires 1 <= m <= 12
  ensures  28 <= res <= 31
  ensures  (m in (4, 6, 9, 11) ==> res == 30)
  ensures  (m == 2 ==> res == 28)

  case m
  when 4, 6, 9, 11
    30
  when 2
    28
  when _
    31
  end
end

verified total def score_bucket(x: Int64) -> res: Int64
  ensures 0 <= res <= 3
  ensures (x in 0..9 ==> res == 1)
  ensures (x in 10..=19 ==> res == 2)
  ensures (x in 20...30 ==> res == 3)

  match x
  when 0..9
    1
  when 10..=19
    2
  when 20...30
    3
  when _
    0
  end
end

verified total def div_guarded_by_range_pattern(a: Int64, b: Int64) -> res: Int64
  ensures (b in -1..0 ==> res == 0)

  match b
  when -1..0
    0
  when _
    a / b
  end
end

verified total def div_guarded_by_or_pattern(a: Int64, b: Int64) -> res: Int64
  ensures (b == 0 || b == -1 ==> res == 0)

  match b
  when 0, -1
    0
  when _
    a / b
  end
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should prove Pattern::Or and Pattern::Range contracts & div safety");
        assert!(outcome.is_verified());
        assert!(!outcome.certificate().contains("sorry"));
        // days_in_month: 3 ensures
        // score_bucket: 4 ensures
        // div_guarded_by_range_pattern: 1 div + 1 ensures = 2
        // div_guarded_by_or_pattern: 1 div + 1 ensures = 2
        assert_eq!(outcome.theorems_proved, 11);
    }

    #[test]
    fn verifier_proves_in_operator_not_in_and_div_guards() {
        let src = r#"
module InOpVerify

verified total def is_digit(x: Int64) -> res: Bool
  ensures (x in 0..9 ==> res == true)
  ensures (x not in 0..9 ==> res == false)

  x in 0..9
end

verified total def is_short_month(m: Int64) -> res: Bool
  ensures (m in (4, 6, 9, 11) ==> res == true)
  ensures (m !in (4, 6, 9, 11) ==> res == false)

  m in (4, 6, 9, 11)
end

verified total def not_trapping_div(a: Int64, b: Int64) -> res: Int64
  ensures (b in (0, -1) ==> res == 0)
  ensures (b not in (0, -1) ==> res == a / b)

  return 0 if b in (0, -1)
  a / b
end

verified total def not_in_range_div(a: Int64, b: Int64) -> res: Int64
  ensures (b in -1..0 ==> res == 0)

  return a / b if b not in -1..0
  0
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should prove `in` / `not in` / `!in` expressions and div guards");
        assert!(outcome.is_verified());
        assert!(!outcome.certificate().contains("sorry"));
        // is_digit: 2 ensures
        // is_short_month: 2 ensures
        // not_trapping_div: 1 div + 2 ensures = 3
        // not_in_range_div: 1 div + 1 ensures = 2
        assert_eq!(outcome.theorems_proved, 9);
    }

    #[test]
    fn verifier_proves_struct_update_ternary_chained_cmp_and_inline_where() {
        let src = r#"
module SugarVerify

struct ServerCfg
  port: Int64
  retries: Int64
  tls: Bool
end

verified total def enable_https(cfg: ServerCfg) -> res: ServerCfg
  ensures res.port == 443
  ensures res.retries == cfg.retries
  ensures res.tls == true

  cfg with { port: 443, tls: true }
end

verified total def min_ternary(a: Int64, b: Int64) -> res: Int64
  ensures res <= a && res <= b
  ensures res == a || res == b

  a < b ? a : b
end

verified total def byte_bound(bits: Int64) -> res: Int64
  requires 0 <= bits <= 8
  ensures  0 <= res <= 16

  bits * 2
end

verified total def inline_where_fn(x: Int64 where 0 <= x <= 8) -> res: Int64 where res >= 0 && res <= 16
  x + x
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should prove StructUpdate, ternary, chained comparisons, and inline where");
        assert!(outcome.is_verified());
        assert!(!outcome.certificate().contains("sorry"));
        // enable_https: 3 ensures
        // min_ternary: 2 ensures
        // byte_bound: 1 ensures
        // inline_where_fn: 1 ensures
        assert_eq!(outcome.theorems_proved, 9); // includes arithmetic overflow checks
    }

    #[test]
    fn verifier_rejects_unguarded_div_after_non_covering_range_pattern() {
        let src = r#"
module BadRangeMatchDiv

verified total def bad_range_div(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)

  match b
  when 1..10
    a / b
  when _
    a / b
  end
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let err = verify_program(&checked, &VerifyOptions::default())
            .expect_err("native verifier MUST reject division in wildcard arm when `when 1..10` does not exclude 0!");
        assert!(err[0].message.contains("Demantoid native verifier"));
        assert!(err[0].message.contains("b = 0"));
    }

    #[test]
    fn audit_detects_trusted_blocks_in_for_or_block_struct_update_map_and_yield() {
        let src = r#"
module HiddenTrustedSugar

struct BoxCfg
  val: Int64
end

def sneaky_sugar(opt: Int64?, cfg: BoxCfg) -> Int64
  v = opt or do
    trusted(reason: "hidden in or do block") do
      1
    end
  end

  for i in 0..2
    trusted(reason: "hidden in for body") do
      i
    end
  end

  _updated = cfg with {
    val: trusted(reason: "hidden in struct update") do
      2
    end
  }

  _m = {
    "k" => trusted(reason: "hidden in map lit") do
      3
    end
  }

  yield trusted(reason: "hidden in yield") do
    v
  end

  0
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let report = audit_program(&checked);
        let reasons: Vec<&str> = report.entries.iter().map(|e| e.reason.as_str()).collect();
        assert_eq!(report.entries.len(), 5, "all 5 trusted blocks must be audited: {reasons:?}");
        assert!(reasons.contains(&"hidden in or do block"));
        assert!(reasons.contains(&"hidden in for body"));
        assert!(reasons.contains(&"hidden in struct update"));
        assert!(reasons.contains(&"hidden in map lit"));
        assert!(reasons.contains(&"hidden in yield"));
    }

    #[test]
    fn verifier_proves_struct_destructuring_and_audits_spread() {
        let src = r#"
module StructDestructVerify

struct IntPair
  a: Int64
  b: Int64
end

verified total def sum_pair(pair: IntPair) -> res: Int64
  ensures res == pair.a + pair.b

  { a, b } = pair
  a + b
end

verified total def safe_pair_div(pair: IntPair, flag: Bool) -> res: Int64
  requires !(pair.a == Int64::MIN && pair.b == -1)
  ensures  (pair.b == 0 ==> res == 0)
  ensures  (pair.b != 0 && flag ==> res == pair.a / pair.b)

  if flag
    { a: num, b: den } = pair
    return 0 if den == 0
    num / den
  else
    { a, b } = pair with { a: pair.a }
    return 0 if b == 0
    a / b
  end
end

def spread_audit(xs: Array[Int64]) -> Array[Int64]
  [...trusted(reason: "hidden in array spread") do
    xs
  end]
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should prove struct field destructuring contracts & div safety");
        assert!(outcome.is_verified());
        assert!(!outcome.certificate().contains("sorry"));
        // sum_pair: 1 ensures
        // safe_pair_div: 2 div_safe + 2 ensures = 4
        assert_eq!(outcome.theorems_proved, 5);
        assert_eq!(outcome.audit.entries.len(), 1);
        assert_eq!(outcome.audit.entries[0].reason, "hidden in array spread");
    }

    #[test]
    fn native_verifier_proves_bitwise_masks_shifts_and_rejects_unsound_signed_mask() {
        let ok_src = r#"
module BitwiseVerify

verified total def low_byte(x: Int64) -> res: Int64
  ensures res >= 0 && res <= 255

  x & 255
end

verified total def page_aligned_via_mask(addr: UInt64) -> res: Bool
  ensures res == ((addr % 4096) == 0)

  (addr & 4095) == 0
end

verified total def div8_via_shr(x: UInt64) -> res: UInt64
  ensures res == x / 8 && res * 8 <= x

  x >> 3
end

verified total def mul4_via_shl(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000000
  ensures  res == x * 4 && (res % 4) == 0

  x << 2
end
"#;
        let checked = check_str(ok_src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should prove bitwise mask/shift identities");
        assert!(outcome.is_verified());
        // 4 ensures + 2 shift-width bounds checks (`x >> 3`, `x << 2`)
        assert_eq!(outcome.theorems_proved, 6);
        assert!(outcome.certificate().contains("[PROVED]"));

        // Negative test: for signed `x` that may be negative, `(x & 255) == (x % 256)` is FALSE (`-1 & 255 = 255 != -1`)!
        let bad_signed_mask = r#"
module BadSignedMask

verified total def bad_mask_mod(x: Int64) -> res: Int64
  ensures res == x % 256

  x & 255
end
"#;
        let bad_checked = check_str(bad_signed_mask).expect("typecheck ok");
        verify_program(&bad_checked, &VerifyOptions::default())
            .expect_err("native verifier MUST reject signed `(x & 255) == (x % 256)` when x can be negative!");

        // Negative test: `x & 255` is NOT `<= 254`!
        let bad_bound = r#"
module BadMaskBound

verified total def bad_low_byte(x: Int64) -> res: Int64
  ensures res <= 254

  x & 255
end
"#;
        let bad_checked2 = check_str(bad_bound).expect("typecheck ok");
        verify_program(&bad_checked2, &VerifyOptions::default())
            .expect_err("native verifier MUST reject `x & 255 <= 254`!");
    }

    #[test]
    fn native_verifier_checks_call_site_requires_and_unfolds_verified_helpers() {
        let ok_src = r#"
module HelperVerify

verified total def checked_half(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000
  ensures  res >= 0 && res <= 500 && res * 2 <= x

  x / 2
end

verified total def caller_ok(n: Int64) -> res: Int64
  requires n >= 0 && n <= 500
  ensures  res >= 0 && res <= 500

  checked_half(n * 2)
end
"#;
        let checked = check_str(ok_src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("valid helper call satisfies call-site requires and postcondition");
        assert!(outcome.is_verified());
        // checked_half: 1 div_safe + 1 ensures; caller_ok: 1 call_req + 1 ensures = 4
        assert_eq!(outcome.theorems_proved, 5); // includes arithmetic overflow check

        let bad_caller = r#"
module BadHelperCall

verified total def checked_half(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000
  ensures  res >= 0 && res <= 500

  x / 2
end

verified total def caller_bad(n: Int64) -> res: Int64
  requires n >= 0 && n <= 600
  ensures  res >= 0

  checked_half(n * 2)
end
"#;
        let bad_checked = check_str(bad_caller).expect("typecheck ok");
        let err = verify_program(&bad_checked, &VerifyOptions::default())
            .expect_err("native verifier MUST reject violated call-site requires!");
        assert!(err[0].message.contains("call precondition"));
        assert!(err[0].message.contains("checked_half"));
    }

    #[test]
    fn native_verifier_soundness_for_negative_tmod_divisibility_and_nonlinear_bounds() {
        // 1. Proves nonlinear percentile bound WITHOUT clamping!
        let ok_src = r#"
module NonlinearAndNegMod

verified total def unclamped_percentile(p: Int64, n: Int64) -> res: Int64
  requires p >= 0 && p <= 100 && n > 0 && n <= 1000000
  ensures  res >= 0 && res < n

  (p * (n - 1)) / 100
end

verified total def neg_mod_sign(x: Int64) -> res: Int64
  requires x <= 0
  ensures  res <= 0 && res > -4

  x % 4
end

verified total def div400_implies_div4(y: Int64) -> res: Int64
  requires y >= 0 && (y % 400) == 0
  ensures  res == 0

  y % 4
end
"#;
        let checked = check_str(ok_src).expect("typecheck ok");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .expect("native verifier should prove unclamped percentile, negative tmod sign, and divisibility");
        assert!(outcome.is_verified());
        assert_eq!(outcome.theorems_proved, 8); // includes arithmetic overflow checks // 3 div_safe + 3 ensures

        // 2. Rejects false `x % 4 >= 0` when x can be negative!
        let bad_neg_mod = r#"
module BadNegMod

verified total def bad_mod(x: Int64) -> res: Int64
  ensures res >= 0

  x % 4
end
"#;
        let bad1 = check_str(bad_neg_mod).expect("typecheck ok");
        verify_program(&bad1, &VerifyOptions::default())
            .expect_err("native verifier MUST reject `x % 4 >= 0` when x can be negative!");

        // 3. Rejects false divisibility implication `(y % 4) == 0 ==> (y % 8) == 0`!
        let bad_divis = r#"
module BadDivisibility

verified total def bad_div4_div8(y: Int64) -> res: Int64
  requires y >= 0 && (y % 4) == 0
  ensures  res == 0

  y % 8
end
"#;
        let bad2 = check_str(bad_divis).expect("typecheck ok");
        verify_program(&bad2, &VerifyOptions::default())
            .expect_err("native verifier MUST reject `(y % 4) == 0 ==> (y % 8) == 0`!");

        // 4. Rejects false nonlinear sign claim `x * y >= 0` when signs can differ!
        let bad_mul = r#"
module BadMulSign

verified total def bad_prod(x: Int64, y: Int64) -> res: Int64
  requires x >= -10 && x <= 10 && y >= -10 && y <= 10
  ensures  res >= 0

  x * y
end
"#;
        let bad3 = check_str(bad_mul).expect("typecheck ok");
        verify_program(&bad3, &VerifyOptions::default())
            .expect_err("native verifier MUST reject `x * y >= 0` when signs can differ!");
    }

    #[test]
    fn vir_substitute_avoids_variable_capture_in_let_and_inlining() {
        use crate::vir::VirExpr;
        use std::collections::HashMap;

        // Direct test: (let x = 10; x + y)[y := x] must alpha-rename `x` so `y` is NOT captured!
        let expr = VirExpr::Let {
            name: "x".to_string(),
            val: Box::new(VirExpr::int(10)),
            body: Box::new(VirExpr::add(
                VirExpr::Var("x".to_string()),
                VirExpr::Var("y".to_string()),
            )),
        };
        let mut subst = HashMap::new();
        subst.insert("y".to_string(), VirExpr::Var("x".to_string()));
        let res = expr.substitute(&subst);
        match res {
            VirExpr::Let { name, body, .. } => {
                assert_ne!(name, "x", "bound var must be alpha-renamed to avoid capture");
                assert_eq!(
                    *body,
                    VirExpr::add(VirExpr::Var(name), VirExpr::Var("x".to_string()))
                );
            }
            other => panic!("expected Let, got {other:?}"),
        }

        // End-to-end: helper binds local `x = 10`, caller passes its own parameter `x`!
        let ok_src = r#"
module CaptureAvoidOk

verified total def add_ten(y: Int64) -> res: Int64
  requires y <= Int64::MAX - 10
  x = 10
  x + y
end

verified total def caller_ok(x: Int64) -> res: Int64
  requires x <= Int64::MAX - 10
  ensures res == x + 10
  add_ten(x)
end
"#;
        let ok_checked = check_str(ok_src).expect("typecheck ok");
        let outcome = verify_program(&ok_checked, &VerifyOptions::default())
            .expect("capture-avoiding inlining should prove caller_ok");
        assert!(outcome.is_verified());

        let bad_src = r#"
module CaptureAvoidBad

verified total def add_ten(y: Int64) -> res: Int64
  x = 10
  x + y
end

verified total def caller_bad(x: Int64) -> res: Int64
  ensures res == 20
  add_ten(x)
end
"#;
        let bad_checked = check_str(bad_src).expect("typecheck ok");
        verify_program(&bad_checked, &VerifyOptions::default())
            .expect_err("add_ten(x) MUST NOT capture x and falsely prove res == 20!");
    }

    #[test]
    fn verifier_handles_early_return_and_mutations_in_if_and_match() {
        // Negative: early return inside non-last `if` MUST NOT be skipped!
        let bad_early_ret = r#"
module BadEarlyRetIf

verified total def sneaky_ret(x: Int64) -> res: Int64
  ensures res == 1

  if x == 0
    return 999
  end
  1
end
"#;
        verify_program(&check_str(bad_early_ret).unwrap(), &VerifyOptions::default())
            .expect_err("early return inside non-last `if` MUST be modeled!");

        // Positive: early return inside `if` guards subsequent division and proves ensures!
        let ok_early_ret = r#"
module OkEarlyRetIf

verified total def guarded_by_if_ret(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures (b == 0 ==> res == 0)
  ensures (b != 0 ==> res == a / b)

  if b == 0
    return 0
  end
  a / b
end
"#;
        let outcome = verify_program(&check_str(ok_early_ret).unwrap(), &VerifyOptions::default())
            .expect("early return in if should guard division and prove ensures");
        assert!(outcome.is_verified());

        // Negative: mutation of `mut` param inside `if` MUST NOT be dropped!
        let bad_if_mut = r#"
module BadIfMut

struct Wallet
  balance: UInt64
end

verified total def sneaky_mut!(mut w: Wallet, flag: Bool)
  ensures w.balance == old(w.balance)

  if flag
    w.balance += 100
  end
end
"#;
        verify_program(&check_str(bad_if_mut).unwrap(), &VerifyOptions::default())
            .expect_err("mutation of mut param inside `if` MUST NOT be ignored!");

        // Positive: mutation of `mut` param inside `if` + return value binding!
        let ok_if_mut = r#"
module OkIfMut

struct Wallet
  balance: UInt64
end

verified total def maybe_credit!(mut w: Wallet, flag: Bool) -> res: UInt64
  requires w.balance <= UInt64::MAX - 10
  ensures (flag ==> w.balance == old(w.balance) + 10)
  ensures (!flag ==> w.balance == old(w.balance))
  ensures res == w.balance

  if flag
    w.balance += 10
  end
  w.balance
end
"#;
        let outcome = verify_program(&check_str(ok_if_mut).unwrap(), &VerifyOptions::default())
            .expect("conditional mut update + return binding should prove");
        assert!(outcome.is_verified());

        // Negative: mutation inside `if` setting divisor to 0 MUST fail div_safe!
        let bad_if_div = r#"
module BadIfDiv

verified total def div_after_if_mut(x: Int64, flag: Bool) -> res: Int64
  d = 1
  if flag
    d = 0
  end
  x / d
end
"#;
        verify_program(&check_str(bad_if_div).unwrap(), &VerifyOptions::default())
            .expect_err("divisor mutated to 0 inside `if` MUST fail div_safe!");

        // Positive: divisor set to safe nonzero values in both branches passes!
        let ok_if_div = r#"
module OkIfDiv

verified total def div_after_safe_if(x: Int64, flag: Bool) -> res: Int64
  d = 1
  if flag
    d = 2
  else
    d = 3
  end
  x / d
end
"#;
        verify_program(&check_str(ok_if_div).unwrap(), &VerifyOptions::default())
            .expect("divisor set to 2 or 3 across branches should pass div_safe");

        // Negative: mutation inside `match` setting divisor to 0 MUST fail div_safe!
        let bad_match_mut_div = r#"
module BadMatchMutDiv

verified total def div_after_match_mut(x: Int64, mode: Int64) -> res: Int64
  d = 1
  match mode
  when 0
    d = 0
  when _
    d = 2
  end
  x / d
end
"#;
        verify_program(&check_str(bad_match_mut_div).unwrap(), &VerifyOptions::default())
            .expect_err("divisor mutated to 0 inside `match` MUST fail div_safe!");
    }

    #[test]
    fn verifier_handles_while_and_for_loops_soundly() {
        // Negative: while loop modifying local MUST NOT be skipped!
        let bad_while_ensures = r#"
module BadWhileEnsures

verified total def loop_modifies_y() -> res: Int64
  ensures res == 0

  y = 0
  while y < 10
    y += 1
  end
  y
end
"#;
        verify_program(&check_str(bad_while_ensures).unwrap(), &VerifyOptions::default())
            .expect_err("while loop modifying y MUST NOT falsely prove res == 0!");

        // Negative: division by zero inside while loop MUST be checked!
        let bad_while_div = r#"
module BadWhileDiv

verified total def div_in_while(x: Int64) -> res: Int64
  y = x
  while y > 0
    _z = 1 / 0
    y -= 1
  end
  0
end
"#;
        verify_program(&check_str(bad_while_div).unwrap(), &VerifyOptions::default())
            .expect_err("division by zero inside while loop MUST fail verification!");

        // Negative: `for` shadowing outer `i = 1` with `0..10` MUST fail div_safe!
        let bad_for_shadow = r#"
module BadForShadow

verified total def div_by_for_var(x: Int64) -> res: Int64
  requires x >= 0
  i = 1
  for i in 0..10
    _z = x / i
  end
  0
end
"#;
        verify_program(&check_str(bad_for_shadow).unwrap(), &VerifyOptions::default())
            .expect_err("for loop var `0..10` shadowing `i = 1` MUST fail div_safe at i = 0!");

        // Positive: `for i in 1..10` excludes 0 and -1 so `x / i` is safe!
        let ok_for_range = r#"
module OkForRange

verified total def safe_for_div(x: Int64) -> res: Int64
  for i in 1..10
    _z = x / i
  end
  0
end
"#;
        verify_program(&check_str(ok_for_range).unwrap(), &VerifyOptions::default())
            .expect("for i in 1..10 excludes 0 and -1 so x / i should prove safe");

        // Negative: loop-carried mutation inside `for` MUST fail div_safe!
        let bad_for_carried = r#"
module BadForCarried

verified total def div_loop_carried(x: Int64) -> res: Int64
  d = 1
  for i in 1..10
    _z = x / d
    d = 0
  end
  0
end
"#;
        verify_program(&check_str(bad_for_carried).unwrap(), &VerifyOptions::default())
            .expect_err("loop-carried mutation `d = 0` inside `for` MUST fail div_safe!");

        // Negative: post-loop mutation inside `for` MUST fail div_safe!
        let bad_for_post = r#"
module BadForPost

verified total def div_post_for(x: Int64) -> res: Int64
  d = 1
  for i in 1..10
    d = 0
  end
  x / d
end
"#;
        verify_program(&check_str(bad_for_post).unwrap(), &VerifyOptions::default())
            .expect_err("mutation `d = 0` inside `for` MUST fail subsequent `x / d`!");
    }

    #[test]
    fn verifier_handles_mut_params_locals_ret_binding_and_mut_calls() {
        // Positive: local binding before mut update + return value binding!
        let ok_src = r#"
module OkMutLocals

struct Account
  balance: UInt64
end

verified total def add_twice!(mut a: Account, x: UInt64) -> res: UInt64
  requires a.balance <= UInt64::MAX - x - x
  requires x <= 1000000
  ensures a.balance == old(a.balance) + 2 * x
  ensures res == a.balance

  d = x + x
  a.balance += d
  a.balance
end
"#;
        let outcome = verify_program(&check_str(ok_src).unwrap(), &VerifyOptions::default())
            .expect("local binding before mut update + ret binding should prove");
        assert!(outcome.is_verified());

        // Negative: reassigning non-mut param `x = 999` before `a.balance += x` MUST NOT prove `old + x`!
        let bad_shadow = r#"
module BadMutShadow

struct Account
  balance: Int64
end

verified total def shadow_bug!(mut a: Account, x: Int64)
  ensures a.balance == old(a.balance) + x

  x = 999
  a.balance += x
end
"#;
        verify_program(&check_str(bad_shadow).unwrap(), &VerifyOptions::default())
            .expect_err("reassigning local param `x = 999` MUST NOT satisfy `old(a.balance) + x`!");

        // Negative: mut function returning wrong value MUST fail `ensures res == ...`!
        let bad_ret = r#"
module BadMutRet

struct Account
  balance: UInt64
end

verified total def bad_ret!(mut a: Account) -> res: UInt64
  ensures res == 42

  a.balance = 42
  0
end
"#;
        verify_program(&check_str(bad_ret).unwrap(), &VerifyOptions::default())
            .expect_err("mut function returning 0 MUST fail `ensures res == 42`!");

        // Negative: calling a mut helper MUST havoc `w` and MUST NOT inject contradictory ensures!
        let bad_mut_call = r#"
module BadMutCall

struct Wallet
  balance: UInt64
end

verified total def debit!(mut w: Wallet, amt: UInt64) -> res: UInt64
  requires w.balance >= amt
  ensures  w.balance == old(w.balance) - amt
  ensures  res == w.balance

  w.balance -= amt
  w.balance
end

verified total def bogus_after_mut_call!(mut w: Wallet, amt: UInt64) -> res: Int64
  requires w.balance >= amt
  ensures  res == 999999

  _r = debit!(mut w, amt)
  0
end
"#;
        verify_program(&check_str(bad_mut_call).unwrap(), &VerifyOptions::default())
            .expect_err("calling a mut-param verified fn MUST NOT inject contradictory ensures!");

        // Negative: calling debit! twice with only `w.balance >= amt` MUST fail second call requires!
        let bad_double_debit = r#"
module BadDoubleDebit

struct Wallet
  balance: UInt64
end

verified total def debit!(mut w: Wallet, amt: UInt64)
  requires w.balance >= amt
  ensures  w.balance == old(w.balance) - amt

  w.balance -= amt
end

verified total def double_debit!(mut w: Wallet, amt: UInt64)
  requires w.balance >= amt

  debit!(mut w, amt)
  debit!(mut w, amt)
end
"#;
        verify_program(&check_str(bad_double_debit).unwrap(), &VerifyOptions::default())
            .expect_err("second debit!(mut w, amt) after havocing w MUST fail requires!");
    }

    #[test]
    fn verifier_checks_short_circuit_nested_exprs_and_fallbacks() {
        // Positive: short-circuit `&&` and `||` guard division on RHS!
        let ok_sc = r#"
module OkShortCircuit

verified total def guarded_and(a: Int64, b: Int64) -> res: Bool
  requires !(a == Int64::MIN && b == -1)

  b != 0 && (a / b) > 0
end

verified total def guarded_or(a: Int64, b: Int64) -> res: Bool
  requires !(a == Int64::MIN && b == -1)

  b == 0 || (a / b) > 0
end
"#;
        let outcome = verify_program(&check_str(ok_sc).unwrap(), &VerifyOptions::default())
            .expect("short-circuit && and || should guard RHS division");
        assert!(outcome.is_verified());

        // Negative: division by zero inside Index, OrControl, and Defer MUST fail!
        let bad_index_div = r#"
module BadIndexDiv

verified total def idx_div(arr: Array[Int64], b: Int64) -> res: Int64
  arr[10 / b]
end
"#;
        verify_program(&check_str(bad_index_div).unwrap(), &VerifyOptions::default())
            .expect_err("unguarded division inside index expression MUST fail!");

        let bad_or_ret = r#"
module BadOrRet

verified total def or_ret_sneaky(opt: Int64?) -> res: Int64
  ensures res == 1

  _x = opt or return 999
  1
end
"#;
        verify_program(&check_str(bad_or_ret).unwrap(), &VerifyOptions::default())
            .expect_err("`opt or return 999` MUST NOT falsely prove `ensures res == 1`!");

        let bad_tuple_assign = r#"
module BadTupleAssign

verified total def tuple_zero_div(x: Int64) -> res: Int64
  a = 1
  b = 1
  a, b = (0, 2)
  x / a
end
"#;
        verify_program(&check_str(bad_tuple_assign).unwrap(), &VerifyOptions::default())
            .expect_err("tuple assignment setting divisor to 0 MUST fail div_safe!");

        // Negative: `x in arr` fallback MUST NOT be `Bool(false)`!
        let bad_in_arr = r#"
module BadInArr

verified total def fake_not_in(x: Int64, arr: Array[Int64]) -> res: Bool
  ensures !res

  x in arr
end
"#;
        verify_program(&check_str(bad_in_arr).unwrap(), &VerifyOptions::default())
            .expect_err("`x in arr` MUST NOT lower to Bool(false) and prove `!(x in arr)`!");

        let bad_in_div = r#"
module BadInDiv

verified total def div_under_in(x: Int64, arr: Array[Int64]) -> res: Int64
  if x in arr
    1 / 0
  else
    0
  end
end
"#;
        verify_program(&check_str(bad_in_div).unwrap(), &VerifyOptions::default())
            .expect_err("`if x in arr { 1 / 0 }` MUST NOT be proved vacuously safe!");

        // Negative: enum match MUST NOT take first arm unconditionally!
        let bad_enum_match = r#"
module BadEnumMatch

enum Color = Red | Blue

verified total def color_code(c: Color) -> res: Int64
  ensures res == 1

  match c
  when Color::Red
    1
  when Color::Blue
    2
  end
end
"#;
        verify_program(&check_str(bad_enum_match).unwrap(), &VerifyOptions::default())
            .expect_err("enum match MUST NOT take first arm unconditionally!");

        // Negative: `if x = opt` (IfCond::Binding) MUST NOT alias outer `x = 1`!
        let bad_if_bind = r#"
module BadIfBind

verified total def if_bind_shadow(opt: Int64?) -> res: Int64
  x = 1
  if x = opt
    10 / x
  else
    0
  end
end
"#;
        verify_program(&check_str(bad_if_bind).unwrap(), &VerifyOptions::default())
            .expect_err("`if x = opt` MUST havoc `x` and fail `10 / x`!");
    }

    #[test]
    fn verifier_checks_recursion_named_args_methods_and_return_refinements() {
        // Negative: recursive call violating `requires` MUST fail!
        let bad_rec_req = r#"
module BadRecReq

verified total def bad_rec(n: Int64) -> res: Int64
  requires n >= 0
  decreases n
  ensures res >= 0

  if n == 0
    0
  else
    bad_rec(n - 10)
  end
end
"#;
        verify_program(&check_str(bad_rec_req).unwrap(), &VerifyOptions::default())
            .expect_err("recursive call violating `requires n >= 0` MUST fail!");

        // Negative: recursive fn without `decreases` MUST fail (prevents circular `ensures false`)!
        let bad_rec_no_dec = r#"
module BadRecNoDec

verified total def circular_proof(n: Int64) -> res: Int64
  requires n >= 0
  ensures res == 42

  circular_proof(n)
end
"#;
        verify_program(&check_str(bad_rec_no_dec).unwrap(), &VerifyOptions::default())
            .expect_err("recursive verified fn without `decreases` MUST fail!");

        // Positive: well-founded recursive fn WITH `decreases n` passes!
        let ok_rec = r#"
module OkRec

verified total def count_down(n: Int64) -> res: Int64
  requires n >= 0
  decreases n
  ensures res == 0

  if n == 0
    0
  else
    count_down(n - 1)
  end
end
"#;
        let outcome = verify_program(&check_str(ok_rec).unwrap(), &VerifyOptions::default())
            .expect("well-founded recursive fn with decreases should verify");
        assert!(outcome.is_verified());

        // Negative: non-decreasing `decreases n` MUST fail!
        let bad_rec_dec = r#"
module BadRecDec

verified total def bad_dec(n: Int64) -> res: Int64
  requires n >= 0
  decreases n
  ensures res == 0

  if n == 0
    0
  else
    bad_dec(n)
  end
end
"#;
        verify_program(&check_str(bad_rec_dec).unwrap(), &VerifyOptions::default())
            .expect_err("non-decreasing recursive call MUST fail `decreases` check!");

        // Negative: named arguments swapped MUST check the right parameter!
        let bad_named_args = r#"
module BadNamedArgs

verified total def div_req(a: Int64, b: Int64) -> res: Int64
  requires b != 0 && !(a == Int64::MIN && b == -1)
  a / b
end

verified total def call_bad() -> res: Int64
  div_req(b: 0, a: 10)
end
"#;
        verify_program(&check_str(bad_named_args).unwrap(), &VerifyOptions::default())
            .expect_err("swapped named args `div_req(b: 0, a: 10)` MUST fail `requires b != 0`!");

        // Positive: valid swapped named args passes!
        let ok_named_args = r#"
module OkNamedArgs

verified total def div_req(a: Int64, b: Int64) -> res: Int64
  requires b != 0 && !(a == Int64::MIN && b == -1)
  ensures res == a / b
  a / b
end

verified total def call_ok() -> res: Int64
  ensures res == 5
  div_req(b: 2, a: 10)
end
"#;
        verify_program(&check_str(ok_named_args).unwrap(), &VerifyOptions::default())
            .expect("valid swapped named args should prove");

        // Negative: refined return type MUST be proved!
        let bad_ret_ref = r#"
module BadRetRef

type NonZeroI64 = Int64 where self != 0

verified total def bad_mk_nz(x: Int64) -> res: NonZeroI64
  0
end
"#;
        verify_program(&check_str(bad_ret_ref).unwrap(), &VerifyOptions::default())
            .expect_err("returning 0 for NonZeroI64 MUST fail return refinement check!");

        // Positive: valid refined return type passes!
        let ok_ret_ref = r#"
module OkRetRef

type NonZeroI64 = Int64 where self != 0

verified total def ok_mk_nz(x: Int64) -> res: NonZeroI64
  requires x > 0
  x
end
"#;
        verify_program(&check_str(ok_ret_ref).unwrap(), &VerifyOptions::default())
            .expect("returning positive x for NonZeroI64 should prove");

        // Negative: method call `obj.helper(x)` MUST NOT mis-resolve to free fn `helper(x)`!
        let bad_method_collision = r#"
module BadMethodCollision

struct Boxed
  val: Int64
end

impl Boxed
  def helper(x: Int64) -> Int64
    @val + x
  end
end

verified total def helper(x: Int64) -> res: Int64
  ensures res == 42
  42
end

verified total def use_boxed(b: Boxed, x: Int64) -> res: Int64
  ensures res == 42
  b.helper(x)
end
"#;
        verify_program(
            &check_str(bad_method_collision).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("b.helper(x) MUST NOT mis-resolve to free fn helper(x) and prove res == 42!");
    }

    #[test]
    fn verifier_checks_narrow_int_div_overflow_consts_exact_casts_and_impls() {
        // Negative: Int32::MIN / -1 and Int8::MIN / -1 MUST fail without overflow guard!
        let bad_i32_div = r#"
module BadI32Div

verified total def bad_div32(a: Int32, b: Int32) -> res: Int32
  requires b != 0
  a / b
end
"#;
        let err32 = verify_program(&check_str(bad_i32_div).unwrap(), &VerifyOptions::default())
            .expect_err("Int32::MIN / -1 MUST fail division safety!");
        assert!(err32[0].message.contains("-2147483648"));

        let bad_i8_div = r#"
module BadI8Div

verified total def bad_div8(a: Int8, b: Int8) -> res: Int8
  requires b != 0
  a / b
end
"#;
        let err8 = verify_program(&check_str(bad_i8_div).unwrap(), &VerifyOptions::default())
            .expect_err("Int8::MIN / -1 MUST fail division safety!");
        assert!(err8[0].message.contains("-128"));

        // Positive: guarded Int32 division + refined UInt8 bounds + module const!
        let ok_narrow_const = r#"
module OkNarrowConst

const MIN_HEADER: Int64 = 14

type PosU8 = UInt8 where self > 0

verified total def safe_div32(a: Int32, b: Int32) -> res: Int32
  requires b != 0 && !(a == Int32::MIN && b == -1)
  a / b
end

verified total def pos_u8_bounds(b: PosU8) -> res: Int64
  ensures res >= 1 && res <= 255
  b.to_int
end

verified total def check_header(n: Int64) -> res: Int64
  ensures res >= 0

  return 0 if n < MIN_HEADER
  n - 14
end
"#;
        let outcome = verify_program(
            &check_str(ok_narrow_const).unwrap(),
            &VerifyOptions::default(),
        )
        .expect("guarded Int32 div, refined UInt8 bounds, and module const should prove");
        assert!(outcome.is_verified());

        // Negative: verified method inside `impl` with false postcondition MUST fail!
        let bad_impl = r#"
module BadImplVerify

struct Counter
  val: Int64
end

impl Counter
  verified total def bad_inc!(delta: Int64)
    requires delta > 0
    ensures @val == old(@val) + delta

    @val -= delta
  end
end
"#;
        verify_program(&check_str(bad_impl).unwrap(), &VerifyOptions::default())
            .expect_err("false postcondition on verified `impl` method MUST fail!");

        // Positive: verified method inside `impl` with valid postcondition passes!
        let ok_impl = r#"
module OkImplVerify

struct Counter
  val: Int64
end

impl Counter
  verified total def inc!(delta: Int64)
    requires delta >= 0
    ensures @val == old(@val) + delta

    @val += delta
  end
end
"#;
        let outcome = verify_program(&check_str(ok_impl).unwrap(), &VerifyOptions::default())
            .expect("valid verified `impl` method should prove");
        assert!(outcome.is_verified());

        // Negative: `.to_u64_exact` on potentially negative Int64 MUST fail bounds check!
        let bad_exact_cast = r#"
module BadExactCast

verified total def bad_cast(x: Int64) -> res: UInt64
  x.to_u64_exact
end
"#;
        verify_program(
            &check_str(bad_exact_cast).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("`.to_u64_exact` on unguarded signed Int64 MUST fail!");
    }

    #[test]
    fn specs_hash_is_span_independent_covers_impl_and_const_and_escapes_json() {
        let v1 = r#"
module HashTest

const LIMIT: Int64 = 10

struct Counter
  val: Int64
end

impl Counter
  verified total def inc!(d: Int64)
    requires d >= 0 && d <= LIMIT
    ensures @val == old(@val) + d
    @val += d
  end
end
"#;
        // Same specs, added comments + whitespace + different body formatting
        let v1_commented = r#"
# Extra comment shifting all byte spans!

module HashTest

const LIMIT: Int64 = 10

struct Counter
  val: Int64
end

impl Counter
  verified total def inc!(d: Int64)
    requires d >= 0 && d <= LIMIT
    ensures @val == old(@val) + d
    # body comment
    @val += d
  end
end
"#;
        // Tamper with `const LIMIT`
        let v2_const = v1.replace("const LIMIT: Int64 = 10", "const LIMIT: Int64 = 999");
        // Tamper with `impl` method contract
        let v3_impl = v1.replace("ensures @val == old(@val) + d", "ensures true");

        let h1 = audit_program(&check_str(v1).unwrap()).specs_hash;
        let h1_c = audit_program(&check_str(v1_commented).unwrap()).specs_hash;
        let h2 = audit_program(&check_str(&v2_const).unwrap()).specs_hash;
        let h3 = audit_program(&check_str(&v3_impl).unwrap()).specs_hash;

        assert_eq!(h1, h1_c, "comments/span shifts must not cause specs.lock drift");
        assert_ne!(h1, h2, "const change must invalidate specs.lock");
        assert_ne!(h1, h3, "impl method contract tampering must invalidate specs.lock");

        // Verify JSON escaping handles newlines and tabs
        let report = AuditReport {
            module: "M".to_string(),
            verified_fns: 0,
            total_fns: 0,
            specs_hash: "abc".to_string(),
            entries: vec![AuditEntry {
                kind: "trusted_block".to_string(),
                name: "f".to_string(),
                reason: "line1\n\t\"quoted\"".to_string(),
                span: Span::default(),
            }],
        };
        let json = report.to_json();
        assert!(json.contains("line1\\n\\t\\\"quoted\\\""));
    }

    #[test]
    fn verifier_guard_stack_never_leaks_and_impl_calls_check_requires_and_recursion() {
        // 1. Negative: `OrControl` inside `||` RHS MUST NOT corrupt guard stack and leak `!flag`!
        let bad_guard_leak_or = r#"
module BadGuardLeakOr

verified total def sneaky(flag: Bool, a: UInt64, b: UInt64) -> res: Int64
  _c = flag || ((a.checked_add(b) or return 0) > 0)
  if flag
    1 / 0
  else
    0
  end
end
"#;
        verify_program(
            &check_str(bad_guard_leak_or).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("guard pushed by OrControl inside `||` RHS MUST NOT leak `!flag`!");

        // 1b. Negative: `if ... return` inside `||` RHS MUST NOT leak `!flag`!
        let bad_guard_leak_if = r#"
module BadGuardLeakIf

verified total def sneaky_if(flag: Bool, b: Int64) -> res: Int64
  _c = flag || ((if b == 0 then return 0 else 1 end) > 0)
  if flag
    1 / 0
  else
    0
  end
end
"#;
        verify_program(
            &check_str(bad_guard_leak_if).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("guard pushed by `if ... return` inside `||` RHS MUST NOT leak `!flag`!");

        // 2. Negative: calling a verified `impl` method with a bad arg MUST fail call-site `requires`!
        let bad_impl_call = r#"
module BadImplCallReq

struct Meter
  limit: Int64
end

impl Meter
  verified total def scale(factor: Int64) -> res: Int64
    requires factor > 0
    ensures  res == @limit * factor
    @limit * factor
  end
end

verified total def call_bad(m: Meter) -> res: Int64
  m.scale(0)
end
"#;
        let err = verify_program(&check_str(bad_impl_call).unwrap(), &VerifyOptions::default())
            .expect_err("calling verified impl method with factor=0 MUST fail call precondition!");
        assert!(err[0].message.contains("Meter.scale"));

        // 2b. Positive: calling a verified `impl` method with valid arg proves both requires and ensures!
        let ok_impl_call = r#"
module OkImplCallReq

struct Meter
  limit: Int64
end

impl Meter
  verified total def scale(factor: Int64) -> res: Int64
    requires factor > 0 && factor <= 1000000
    requires @limit >= -1000000000 && @limit <= 1000000000
    ensures  res == @limit * factor
    @limit * factor
  end
end

verified total def call_ok(m: Meter) -> res: Int64
  requires m.limit >= 0 && m.limit <= 1000000000
  ensures  res == m.limit * 2
  m.scale(2)
end
"#;
        let outcome = verify_program(&check_str(ok_impl_call).unwrap(), &VerifyOptions::default())
            .expect("valid call to verified impl method should prove");
        assert!(outcome.is_verified());

        // 2c. Negative: unguarded recursive `impl` method (implicit `self` call) MUST fail!
        let bad_impl_rec = r#"
module BadImplRec

struct Counter
  val: Int64
end

impl Counter
  verified total def loop_forever(n: Int64) -> res: Int64
    requires n >= 0
    ensures  res == 42
    loop_forever(n)
  end
end
"#;
        verify_program(&check_str(bad_impl_rec).unwrap(), &VerifyOptions::default())
            .expect_err("unguarded recursive impl method MUST fail termination check!");

        // 2d. Negative: recursive `impl` method violating `requires` MUST fail!
        let bad_impl_rec_req = r#"
module BadImplRecReq

struct Counter
  val: Int64
end

impl Counter
  verified total def rec_bad_req(n: Int64) -> res: Int64
    requires n >= 0
    decreases n
    ensures  res >= 0
    if n == 0
      0
    else
      rec_bad_req(n - 5)
    end
  end
end
"#;
        verify_program(&check_str(bad_impl_rec_req).unwrap(), &VerifyOptions::default())
            .expect_err("recursive impl method violating `requires n >= 0` MUST fail!");
    }

    #[test]
    fn verifier_sound_adts_options_results_and_match_patterns() {
        // Positive: Result Ok/Err, Option Some/None/nil, implicit T -> T? wrapping, payload projection
        let ok_src = r#"
module AdtOk

enum MyErr = TooSmall | Overflow

struct Token
  index: Size
end

verified total def check_pos(x: Int64) -> res: Result[Int64, MyErr]
  ensures match res
    when Ok(v) then v > 0 && v == x
    when Err(_) then x <= 0
  end

  return Err(MyErr::TooSmall) if x <= 0
  Ok(x)
end

verified total def maybe_token(i: Size, cap: Size) -> res: Token?
  ensures match res
    when Some(tok) then tok.index == i && tok.index < cap
    when None then i >= cap
  end

  return nil if i >= cap
  Token.new(index: i)
end

verified total def opt_nil_check(flag: Bool, x: Int64) -> res: Int64?
  ensures flag ==> res != nil
  ensures !flag ==> res == nil

  return nil unless flag
  x
end
"#;
        let outcome = verify_program(&check_str(ok_src).unwrap(), &VerifyOptions::default())
            .expect("valid ADT Option/Result specs should prove");
        assert!(outcome.is_verified());

        // Negative 1: wrong Ok/Err postcondition MUST fail
        let bad_result = r#"
module BadResult

enum MyErr = Failed

verified total def always_err(x: Int64) -> res: Result[Int64, MyErr]
  ensures match res
    when Ok(_) then true
    when Err(_) then false
  end

  Err(MyErr::Failed)
end
"#;
        verify_program(&check_str(bad_result).unwrap(), &VerifyOptions::default())
            .expect_err("wrong Ok/Err postcondition MUST fail");

        // Negative 2: Some(v) == nil MUST fail
        let bad_some_nil = r#"
module BadSomeNil

verified total def bad_nil(x: Int64) -> res: Int64?
  ensures res == nil
  x
end
"#;
        verify_program(&check_str(bad_some_nil).unwrap(), &VerifyOptions::default())
            .expect_err("implicit Some(x) == nil MUST fail");

        // Negative 3: wrong payload field in `when Some(tok)` MUST fail
        let bad_payload = r#"
module BadPayload

struct Token
  index: Size
end

verified total def bad_tok(i: Size) -> res: Token?
  ensures match res
    when Some(tok) then tok.index == i + 1
    when None then false
  end

  Token.new(index: i)
end
"#;
        verify_program(&check_str(bad_payload).unwrap(), &VerifyOptions::default())
            .expect_err("wrong tok.index in `when Some(tok)` MUST fail");
    }

    #[test]
    fn verifier_sound_arrays_and_struct_invariants() {
        // Positive: array store preserves sibling struct fields & ROW with i != j
        let ok_src = r#"
module ArrStructOk

struct Ring[const N: Size]
  data: FixedArray[UInt8, N]
  head: Size
  len: Size

  invariant N > 0
  invariant @head < N
  invariant @len <= N
end

impl[const N: Size] Ring[N]
  verified total def push_ok!(b: UInt8) -> pushed: Bool
    ensures pushed ==> @len == old(@len) + 1
    ensures !pushed ==> @len == old(@len)

    return false if @len == N
    @data[@head] = b
    @len += 1
    true
  end
end

struct PairArr
  vals: Array[UInt64]
end

impl PairArr
  verified total def write_distinct!(i: Size, j: Size, v: UInt64)
    requires i < @vals.size && j < @vals.size
    requires i != j
    ensures  @vals[i] == v
    ensures  @vals[j] == old(@vals[j])

    @vals[i] = v
  end
end
"#;
        let outcome = verify_program(&check_str(ok_src).unwrap(), &VerifyOptions::default())
            .expect("valid array store and struct invariants should prove");
        assert!(outcome.is_verified());

        // Negative 1: reading a[j] after a[i] = v WITHOUT i != j MUST fail
        let bad_alias = r#"
module BadAlias

struct PairArr
  vals: Array[UInt64]
end

impl PairArr
  verified total def write_maybe_alias!(i: Size, j: Size, v: UInt64)
    requires i < @vals.size && j < @vals.size
    ensures  @vals[j] == old(@vals[j])

    @vals[i] = v
  end
end
"#;
        verify_program(&check_str(bad_alias).unwrap(), &VerifyOptions::default())
            .expect_err("reading a[j] after a[i] = v without i != j MUST fail");

        // Negative 2: `@used[idx] = true` with `ensures !@used[idx]` MUST fail
        let bad_bool_store = r#"
module BadBoolStore

struct Flags[const N: Size]
  used: FixedArray[Bool, N]
end

impl[const N: Size] Flags[N]
  verified total def set_wrong!(idx: Size)
    requires idx < N
    ensures  !@used[idx]

    @used[idx] = true
  end
end
"#;
        verify_program(&check_str(bad_bool_store).unwrap(), &VerifyOptions::default())
            .expect_err("@used[idx] = true with ensures !@used[idx] MUST fail");

        // Negative 3: verified method violating struct invariant (@len += 1 without @len == N guard) MUST fail
        let bad_inv = r#"
module BadStructInv

struct Ring[const N: Size]
  head: Size
  len: Size

  invariant N > 0
  invariant @head < N
  invariant @len <= N
end

impl[const N: Size] Ring[N]
  verified total def push_unchecked!
    @len += 1
  end
end
"#;
        verify_program(&check_str(bad_inv).unwrap(), &VerifyOptions::default())
            .expect_err("method violating struct invariant @len <= N MUST fail");
    }

    #[test]
    fn verifier_sound_while_loop_invariants_decreases_and_forall() {
        // Positive: bounded loop with invariant, decreases, and postcondition
        let ok_loop = r#"
module LoopOk

verified total def count_to(n: Size) -> res: Size
  ensures res == n

  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i
    i += 1
  end
  i
end
"#;
        let outcome = verify_program(&check_str(ok_loop).unwrap(), &VerifyOptions::default())
            .expect("valid while loop invariant & decreases should prove");
        assert!(outcome.is_verified());

        // Negative 1: loop invariant false at entry MUST fail
        let bad_init = r#"
module BadLoopInit

verified total def bad_init(n: Size) -> res: Size
  requires n >= 1
  ensures  res == n

  i: Size = 5
  while i < n
    invariant i <= n
    decreases n - i
    i += 1
  end
  i
end
"#;
        verify_program(&check_str(bad_init).unwrap(), &VerifyOptions::default())
            .expect_err("loop invariant false at entry MUST fail");

        // Negative 2: non-inductive loop invariant MUST fail
        let bad_preserve = r#"
module BadLoopPreserve

verified total def bad_preserve(n: Size) -> res: Size
  ensures res == n

  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i
    i += 2
  end
  i
end
"#;
        verify_program(&check_str(bad_preserve).unwrap(), &VerifyOptions::default())
            .expect_err("non-inductive loop invariant (i += 2 breaks i <= n) MUST fail");

        // Negative 3: non-decreasing `decreases` MUST fail
        let bad_decreases = r#"
module BadLoopDecreases

verified total def bad_dec(n: Size) -> res: Size
  ensures res == n

  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i
    i += 0
  end
  i
end
"#;
        verify_program(&check_str(bad_decreases).unwrap(), &VerifyOptions::default())
            .expect_err("non-decreasing `decreases` MUST fail");

        // Negative 4: false postcondition after loop MUST fail
        let bad_post = r#"
module BadLoopPost

verified total def bad_post(n: Size) -> res: Size
  ensures res == n + 1

  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i
    i += 1
  end
  i
end
"#;
        verify_program(&check_str(bad_post).unwrap(), &VerifyOptions::default())
            .expect_err("false postcondition after loop MUST fail");
    }

    #[test]
    fn verifier_sound_seq_sum_proof_lemma_and_count_axioms() {
        // Negative 1: transfer_by_index! WITHOUT `requires i != j` MUST fail!
        let bad_no_neq = r#"
module BadLedgerAlias

type PositiveU64 = UInt64 where self > 0

struct Account
  balance: UInt64
end

enum TransferError = InsufficientFunds | BalanceOverflow

struct Ledger
  accounts: Array[Account]
end

impl Ledger
  spec def total_supply -> Int
    @accounts.view.map(|a| a.balance.to_int).sum
  end

  verified total def transfer_by_index!(i: Size, j: Size, amount: PositiveU64) -> res: Result[Unit, TransferError]
    requires i < @accounts.size && j < @accounts.size
    ensures  total_supply == old(total_supply)

    from_acc = @accounts[i]
    to_acc   = @accounts[j]
    return Err(TransferError::InsufficientFunds) if from_acc.balance < amount
    new_to = to_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)

    @accounts[i].balance = from_acc.balance - amount
    @accounts[j].balance = new_to

    proof {
      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)
    }

    Ok(Unit)
  end
end
"#;
        verify_program(&check_str(bad_no_neq).unwrap(), &VerifyOptions::default())
            .expect_err("transfer_by_index! without `requires i != j` MUST fail!");

        // Negative 2: adding `amount` to BOTH accounts (violating conservation) MUST fail EVEN WITH proof block!
        let bad_inflation = r#"
module BadLedgerInflation

type PositiveU64 = UInt64 where self > 0

struct Account
  balance: UInt64
end

enum TransferError = BalanceOverflow

struct Ledger
  accounts: Array[Account]
end

impl Ledger
  spec def total_supply -> Int
    @accounts.view.map(|a| a.balance.to_int).sum
  end

  verified total def inflate!(i: Size, j: Size, amount: PositiveU64) -> res: Result[Unit, TransferError]
    requires i < @accounts.size && j < @accounts.size
    requires i != j
    ensures  total_supply == old(total_supply)

    from_acc = @accounts[i]
    to_acc   = @accounts[j]
    new_from = from_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)
    new_to   = to_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)

    @accounts[i].balance = new_from
    @accounts[j].balance = new_to

    proof {
      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)
    }

    Ok(Unit)
  end
end
"#;
        verify_program(&check_str(bad_inflation).unwrap(), &VerifyOptions::default())
            .expect_err("adding amount to both accounts MUST fail even with proof block!");

        // Negative 3: Slab free! missing `requires @used[tok.index]` MUST fail count invariant!
        let bad_slab_free = r#"
module BadSlabFree

struct BlockToken
  index: Size
end

struct FixedSlab[const CAPACITY: Size]
  used: FixedArray[Bool, CAPACITY]
  free_count: Size

  invariant CAPACITY > 0
  invariant @free_count <= CAPACITY
  invariant @free_count == @used.view.count(|u| !u)
end

impl[const CAPACITY: Size] FixedSlab[CAPACITY]
  verified total def free!(take tok: BlockToken)
    requires tok.index < CAPACITY
    ensures  !@used[tok.index]
    ensures  @free_count == old(@free_count) + 1

    @used[tok.index] = false
    @free_count += 1
  end
end
"#;
        verify_program(&check_str(bad_slab_free).unwrap(), &VerifyOptions::default())
            .expect_err("FixedSlab.free! without `requires @used[tok.index]` MUST fail!");

        // Negative 4: Slab alloc! stopping at CAPACITY - 1 makes `nil` reachable when free_count > 0!
        let bad_slab_alloc = r#"
module BadSlabAlloc

struct BlockToken
  index: Size
end

struct FixedSlab[const CAPACITY: Size]
  used: FixedArray[Bool, CAPACITY]
  free_count: Size

  invariant CAPACITY > 0
  invariant @free_count <= CAPACITY
  invariant @free_count == @used.view.count(|u| !u)
end

impl[const CAPACITY: Size] FixedSlab[CAPACITY]
  verified total def alloc! -> res: BlockToken?
    ensures match res
      when Some(tok) then tok.index < CAPACITY && @used[tok.index] && @free_count == old(@free_count) - 1
      when None      then @free_count == 0
    end

    return nil if @free_count == 0
    i: Size = 0
    while i < CAPACITY - 1
      invariant i <= CAPACITY - 1
      invariant forall k in 0...i: @used[k]
      decreases (CAPACITY - 1) - i

      if !@used[i]
        @used[i] = true
        @free_count -= 1
        return BlockToken.new(index: i)
      end
      i += 1
    end
    nil
  end
end
"#;
        verify_program(&check_str(bad_slab_alloc).unwrap(), &VerifyOptions::default())
            .expect_err("FixedSlab.alloc! missing last slot MUST fail!");
    }

    #[test]
    fn verifier_rejects_all_nine_adversarial_audit_repros() {
        // Bug #1: `next` inside `if` in `while` loop MUST fail `decreases` (infinite loop!)
        let bug1_next = r#"
module Bug1Next

verified total def inf_next(n: Size) -> res: Size
  requires n >= 1
  ensures  res == n

  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i

    if i == 0
      next
    end
    i += 1
  end
  i
end
"#;
        verify_program(&check_str(bug1_next).unwrap(), &VerifyOptions::default())
            .expect_err("Bug #1: `if i == 0 then next end; i += 1` MUST fail termination");

        // Bug #1b: `break` inside `if` in `while` loop MUST NOT assume `!cond` after loop
        let bug1_break = r#"
module Bug1Break

verified total def early_break(n: Size) -> res: Size
  requires n == 10
  ensures  res == 10

  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i

    if i == 0
      break
    end
    i += 1
  end
  i
end
"#;
        verify_program(&check_str(bug1_break).unwrap(), &VerifyOptions::default())
            .expect_err("Bug #1b: `if i == 0 then break end` MUST NOT assume `!cond` after loop");

        // Bug #2a: `or next` inside `while` loop MUST fail `decreases`
        let bug2_or_next = r#"
module Bug2OrNext

verified total def inf_or_next(n: Size, opt: Size?) -> res: Size
  requires n >= 1
  ensures  res == n

  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i

    x = opt or next
    i += 1
  end
  i
end
"#;
        verify_program(&check_str(bug2_or_next).unwrap(), &VerifyOptions::default())
            .expect_err("Bug #2a: `x = opt or next; i += 1` MUST fail termination");

        // Bug #2b: `or break` inside `while` loop MUST set `has_break` and NOT assume `!cond`
        let bug2_or_break = r#"
module Bug2OrBreak

verified total def early_or_break(n: Size, opt: Size?) -> res: Size
  requires n == 10
  ensures  res == 10

  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i

    x = opt or break
    i += 1
  end
  i
end
"#;
        verify_program(&check_str(bug2_or_break).unwrap(), &VerifyOptions::default())
            .expect_err("Bug #2b: `x = opt or break` MUST NOT assume `!cond` after loop");

        // Bug #3: early `return` inside `while` condition MUST check postcondition!
        let bug3_cond_ret = r#"
module Bug3CondRet

verified total def cond_early_ret(opt: Int64?) -> res: Int64
  ensures res == 0

  i: Int64 = 0
  while (opt or return 999) < 10 && i < 5
    invariant i >= 0 && i <= 5
    decreases 5 - i

    i += 1
  end
  0
end
"#;
        verify_program(&check_str(bug3_cond_ret).unwrap(), &VerifyOptions::default())
            .expect_err("Bug #3: `while (opt or return 999) < 10` MUST fail `ensures res == 0`");

        // Bug #4: non-exhaustive `match` in `while` loop MUST NOT drop loop-carried mutations
        let bug4_non_exhaustive_match = r#"
module Bug4Match

verified total def match_fallthrough_mut(x: Int64) -> res: Int64
  ensures res == 0

  i: Int64 = 0
  y: Int64 = 0
  while i < 5
    invariant i >= 0 && i <= 5
    decreases 5 - i

    i += 1
    y += 1
    match x
    when 0
      return 0
    end
  end
  y
end
"#;
        verify_program(
            &check_str(bug4_non_exhaustive_match).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("Bug #4: non-exhaustive `match` in loop MUST NOT drop mutation of `y`");

        // Bug #5: inclusive `..` / `..=` vs exclusive `...` in `forall`
        let bug5_excl_to_incl = r#"
module Bug5RangeExclToIncl

struct Arr[const N: Size]
  a: FixedArray[Bool, N]
end

impl[const N: Size] Arr[N]
  verified total def bad_range(n: Size) -> Bool
    requires n < N
    requires forall k in 0...n: @a[k]
    ensures  forall k in 0..=n: @a[k]

    true
  end
end
"#;
        verify_program(&check_str(bug5_excl_to_incl).unwrap(), &VerifyOptions::default())
            .expect_err("Bug #5: `0...n` (exclusive) MUST NOT prove `0..=n` (inclusive)");

        let bug5_excl_to_dotdot = r#"
module Bug5RangeExclToDotDot

struct Arr[const N: Size]
  a: FixedArray[Bool, N]
end

impl[const N: Size] Arr[N]
  verified total def bad_range_dotdot(n: Size) -> Bool
    requires n < N
    requires forall k in 0...n: @a[k]
    ensures  forall k in 0..n: @a[k]

    true
  end
end
"#;
        verify_program(
            &check_str(bug5_excl_to_dotdot).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("Bug #5: `0...n` (exclusive) MUST NOT prove `0..n` (inclusive in Demantoid)");

        // Positive check for Bug #5: inclusive `0..=n` DOES prove exclusive `0...n` AND `@a[n]`!
        let ok5_incl_to_excl = r#"
module Ok5RangeInclToExcl

struct Arr[const N: Size]
  a: FixedArray[Bool, N]
end

impl[const N: Size] Arr[N]
  verified total def good_range(n: Size) -> Bool
    requires n < N
    requires forall k in 0..=n: @a[k]
    ensures  forall k in 0...n: @a[k]
    ensures  @a[n]

    true
  end
end
"#;
        let ok5 = verify_program(&check_str(ok5_incl_to_excl).unwrap(), &VerifyOptions::default())
            .expect("inclusive 0..=n should prove exclusive 0...n and a[n]");
        assert!(ok5.is_verified());

        // Bug #6: variable capture in `forall` binder MUST NOT capture outer SSA `x = k`
        let bug6_capture = r#"
module Bug6Capture

verified total def bad_capture(k: Size) -> Size
  x = k
  i: Size = 0
  while i < 1
    invariant i <= 1
    invariant forall k in 0...10: x == k
    decreases 1 - i

    i += 1
  end
  i
end
"#;
        verify_program(&check_str(bug6_capture).unwrap(), &VerifyOptions::default())
            .expect_err("Bug #6: `forall k in 0...10: x == k` with `x = k` MUST fail");

        // Bug #7: variable capture in `CountBool` forall-implies-zero axiom (diagonal only!)
        let bug7_diag = r#"
module Bug7DiagCount

struct Grid[const N: Size]
  cells: FixedArray[FixedArray[Bool, N], N]
end

impl[const N: Size] Grid[N]
  verified total def bad_diag(k: Size) -> Bool
    requires N > 1
    requires k < N
    requires @cells[k].size == N
    requires forall k in 0...N: @cells[k][k]
    ensures  @cells[k].view.count(|u| !u) == 0

    true
  end
end
"#;
        verify_program(&check_str(bug7_diag).unwrap(), &VerifyOptions::default())
            .expect_err("Bug #7: diagonal `forall k: @cells[k][k]` MUST NOT prove row count == 0");

        // Bug #8: nested struct invariants MUST be checked on exit (direct mutation,
        // corrupt-then-verified-call, block mutation, unverified call) while valid verified calls pass!
        let bug8_nested_corrupt = r#"
module Bug8NestedCorrupt

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

struct Outer
  buf: Inner[4]
end

impl Outer
  verified total def corrupt!
    @buf.len = 999
  end
end
"#;
        verify_program(
            &check_str(bug8_nested_corrupt).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("Bug #8: `Outer.corrupt!` setting `@buf.len = 999` MUST fail nested struct invariant");

        let bug8_corrupt_then_verified = r#"
module Bug8CorruptThenVerified

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

impl[const N: Size] Inner[N]
  verified total def reset!
    @len = 0
  end
end

struct Outer
  buf: Inner[4]
end

impl Outer
  verified total def sneaky!
    @buf.len = 999
    @buf.reset!()
  end
end
"#;
        verify_program(
            &check_str(bug8_corrupt_then_verified).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("Bug #8b: breaking nested invariant before calling verified method MUST fail");

        let bug8_corrupt_in_block = r#"
module Bug8CorruptInBlock

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

struct Outer
  buf: Inner[4]
end

impl Outer
  verified total def bad_block!
    4.times do
      @buf.len = 999
    end
  end
end
"#;
        verify_program(
            &check_str(bug8_corrupt_in_block).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("Bug #8c: corrupting nested field inside `do` block MUST fail");

        let bug8_unverified_call = r#"
module Bug8UnverifiedCall

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

impl[const N: Size] Inner[N]
  def unverified_mut!
    @len = 999
  end
end

struct Outer
  buf: Inner[4]
end

impl Outer
  verified total def bad_call!
    @buf.unverified_mut!()
  end
end
"#;
        verify_program(
            &check_str(bug8_unverified_call).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("Bug #8d: calling unverified mutating method on nested struct field MUST fail");

        // Bug #9a: const-generic capture in `array_len_expr` MUST NOT capture caller param `N`
        let bug9a_const_capture = r#"
module Bug9aConstCapture

struct Buf[const N: Size]
  used: FixedArray[Bool, N]
end

verified total def cross_buf(a: Buf[4], N: Size) -> Bool
  requires N == 0
  ensures  a.used.view.count(|u| !u) == 0

  true
end
"#;
        verify_program(
            &check_str(bug9a_const_capture).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("Bug #9a: `a: Buf[4]` MUST NOT capture caller param `N == 0` as array length");

        // Bug #9b: `.to_i64` is truncating on `UInt64` and MUST NOT be stripped in `SeqSum`
        let bug9b_trunc_i64 = r#"
module Bug9bTruncI64

struct Acc
  balance: UInt64
end

struct Book
  accounts: Array[Acc]
end

impl Book
  spec def bad_sum -> Int
    @accounts.view.map(|a| a.balance.to_i64).sum
  end

  verified total def bogus!(i: Size)
    requires i < @accounts.size
    requires @accounts[i].balance == 0_u64
    ensures  bad_sum == old(bad_sum) + 18_446_744_073_709_551_615

    @accounts[i].balance = 18_446_744_073_709_551_615_u64
  end
end
"#;
        verify_program(
            &check_str(bug9b_trunc_i64).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("Bug #9b: `.to_i64` wraps UInt64::MAX to -1 and MUST NOT be treated as lossless in SeqSum");

        // Follow-up #34 Hole 1a: transitive non-`!` self-mutation inside a `do` block MUST fail
        let hole1a_transitive_block = r#"
module Hole1aTransitiveBlock

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

impl[const N: Size] Inner[N]
  verified total def reset!
    @len = 0
  end
end

struct Outer
  buf: Inner[4]
end

impl Outer
  def corrupt_leaf
    @buf.len = 999
  end

  def corrupt_wrap
    corrupt_leaf
  end

  verified total def attack!
    4.times do
      @buf.reset!()
      corrupt_wrap
    end
  end
end
"#;
        verify_program(
            &check_str(hole1a_transitive_block).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("Hole 1a: transitive non-`!` self-mutation inside `do` block MUST fail");

        // Follow-up #34 Hole 1b: direct call to non-`!` self-mutating method MUST havoc `self` and fail
        let hole1b_direct_non_bang = r#"
module Hole1bDirectNonBang

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

struct Outer
  buf: Inner[4]
end

impl Outer
  def corrupt_leaf
    @buf.len = 999
  end

  verified total def attack!
    corrupt_leaf
  end
end
"#;
        verify_program(
            &check_str(hole1b_direct_non_bang).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("Hole 1b: direct call to non-`!` self-mutating method MUST havoc `self` and fail");

        // Follow-up #34 Hole 2a: `IfCond::Binding` with `or next` inside `while` loop MUST fail termination
        let hole2a_if_bind_next = r#"
module Hole2aIfBindNext

verified total def inf_if_bind_next(n: Size, opt: Size?) -> res: Size
  requires n >= 1
  ensures  res == n

  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i

    if x = (opt or next)
      i += 1
    else
      i += 1
    end
  end
  i
end
"#;
        verify_program(
            &check_str(hole2a_if_bind_next).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("Hole 2a: `if x = (opt or next)` inside `while` loop MUST fail termination");

        // Follow-up #34 Hole 2b: `IfCond::Binding` with `or return 999` MUST fail `ensures res == 0`
        let hole2b_if_bind_ret = r#"
module Hole2bIfBindRet

verified total def bad_if_bind_ret(opt: Int64?) -> res: Int64
  ensures res == 0

  if x = (opt or return 999)
    0
  else
    0
  end
end
"#;
        verify_program(
            &check_str(hole2b_if_bind_ret).unwrap(),
            &VerifyOptions::default(),
        )
        .expect_err("Hole 2b: `if x = (opt or return 999)` MUST fail `ensures res == 0`");
    }

    #[test]
    fn verifier_proves_examples_02_04_and_06_unmodified() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("examples");
        for fname in [
            "02_verified_ledger.dm",
            "04_baremetal_uart_ringbuf.dm",
            "06_slab_allocator_and_ffi.dm",
        ] {
            let path = root.join(fname);
            let src = std::fs::read_to_string(&path).expect("read example");
            let checked = check_str(&src).expect("typecheck example");
            let outcome = verify_program(&checked, &VerifyOptions::default())
                .unwrap_or_else(|diags| panic!("{fname} failed verification: {diags:?}"));
            assert!(outcome.is_verified(), "{fname} should be verified");
            assert!(outcome.theorems_proved >= 9, "{fname} should prove all obligations");
        }
    }

    #[test]
    fn verifier_const_patterns_and_module_consts_positive_and_negative() {
        use demantoid_typeck::check_with_imports_and_aliases;
        use std::collections::HashMap;

        // 1. Positive: uppercase consts, lowercase consts, Or-patterns of consts,
        //    and safe division in fallback arm after `when ZERO`.
        let ok_const_match = r#"
module ConstMatchOk

const ZERO: Int64 = 0
const EXIT_IO: Int64 = 2
const EXIT_HLT: Int64 = 5
const EXIT_MMIO: Int64 = 6
const low_one: Int64 = 1
const low_two: Int64 = 2

verified total def classify_exit(code: Int64) -> res: Int64
  ensures code == EXIT_IO ==> res == 10
  ensures (code == EXIT_HLT || code == EXIT_MMIO) ==> res == 20
  ensures (code != EXIT_IO && code != EXIT_HLT && code != EXIT_MMIO) ==> res == 99

  match code
  when EXIT_IO
    10
  when EXIT_HLT, EXIT_MMIO
    20
  when _
    99
  end
end

verified total def classify_low(x: Int64) -> res: Int64
  ensures x == low_one ==> res == 100
  ensures x == low_two ==> res == 200
  ensures (x != low_one && x != low_two) ==> res == 0

  match x
  when low_one
    100
  when low_two
    200
  when _
    0
  end
end

verified total def safe_div_after_zero_const(x: Int64) -> res: Int64
  requires x >= 0
  ensures  x == 0 ==> res == 0
  ensures  x > 0 ==> res == 100 / x

  match x
  when ZERO
    0
  when _
    100 / x
  end
end
"#;
        let outcome = verify_program(&check_str(ok_const_match).unwrap(), &VerifyOptions::default())
            .expect("valid const match patterns and div safety after `when ZERO` should prove");
        assert!(outcome.is_verified());

        // 2. Positive: module-qualified `pub const` in contracts, bodies, and `match when mod.CONST`.
        let mod_src = r#"
module MySysConsts

pub const POLLIN: Int64 = 1
pub const POLLOUT: Int64 = 2
pub const MAGIC: Int64 = 42
"#;
        let main_mod_ok = r#"
module MainModConstOk

verified total def use_mod_consts(ev: Int64) -> res: Int64
  ensures ev == my_sys.POLLIN ==> res == my_sys.MAGIC
  ensures ev == my_sys.POLLOUT ==> res == my_sys.MAGIC + 1
  ensures (ev != my_sys.POLLIN && ev != my_sys.POLLOUT) ==> res == 0

  match ev
  when my_sys.POLLIN
    my_sys.MAGIC
  when my_sys.POLLOUT
    my_sys.MAGIC + 1
  when _
    0
  end
end
"#;
        let mod_prog = check_str(mod_src).unwrap().program;
        let main_prog = check_str(main_mod_ok).unwrap().program;
        let mut aliases = HashMap::new();
        aliases.insert("my_sys".to_string(), "MySysConsts".to_string());
        let checked_mod =
            check_with_imports_and_aliases(main_prog, vec![mod_prog.clone()], aliases.clone())
                .expect("module-qualified consts should typecheck");
        let mod_outcome = verify_program(&checked_mod, &VerifyOptions::default())
            .expect("module-qualified consts in contracts and match arms should prove");
        assert!(mod_outcome.is_verified());

        // 3. Adversarial Negative 1 (Rule 7): false postcondition on uppercase `match ... when CONST` MUST FAIL!
        let bad_upper = r#"
module BadUpperConstMatch

const EXIT_IO: Int64 = 2
const EXIT_HLT: Int64 = 5

verified total def wrong_post(code: Int64) -> res: Int64
  ensures res == 10

  match code
  when EXIT_IO
    10
  when EXIT_HLT
    20
  when _
    30
  end
end
"#;
        verify_program(&check_str(bad_upper).unwrap(), &VerifyOptions::default())
            .expect_err("mutated false postcondition `ensures res == 10` on `match ... when CONST` MUST fail");

        // 4. Adversarial Negative 2 (Rule 7): false postcondition on lowercase `const` pattern MUST FAIL!
        //    (If `low_a` were wrongly treated as a wildcard binder, `res == 100` would vacuously hold!)
        let bad_lower = r#"
module BadLowerConstMatch

const low_a: Int64 = 7
const low_b: Int64 = 9

verified total def wrong_low_post(x: Int64) -> res: Int64
  ensures res == 100

  match x
  when low_a
    100
  when low_b
    200
  when _
    300
  end
end
"#;
        verify_program(&check_str(bad_lower).unwrap(), &VerifyOptions::default())
            .expect_err("lowercase `when low_a` MUST NOT act as wildcard; false `ensures res == 100` MUST fail");

        // 5. Adversarial Negative 3 (Rule 7): false postcondition on Or-pattern `when A, B` MUST FAIL!
        let bad_or = r#"
module BadOrConstMatch

const A: Int64 = 1
const B: Int64 = 2

verified total def wrong_or_post(x: Int64) -> res: Int64
  ensures x == 3 ==> res == 10

  match x
  when A, B
    10
  when _
    20
  end
end
"#;
        verify_program(&check_str(bad_or).unwrap(), &VerifyOptions::default())
            .expect_err("false postcondition on Or-pattern `when A, B` MUST fail");

        // 6. Adversarial Negative 4 (Rule 7): division by zero inside `when ZERO` arm MUST FAIL!
        let bad_div_zero = r#"
module BadDivInZeroConstArm

const ZERO: Int64 = 0

verified total def div_in_zero_arm(x: Int64) -> res: Int64
  requires x >= 0
  ensures  res >= 0

  match x
  when ZERO
    100 / x
  when _
    1
  end
end
"#;
        verify_program(&check_str(bad_div_zero).unwrap(), &VerifyOptions::default())
            .expect_err("division by zero inside `when ZERO` arm MUST fail");

        // 7. Adversarial Negative 5 (Rule 7): loop with lowercase `when low_c` arm followed by `when _`
        //    arm mutating loop counter `i = 0` MUST FAIL termination!
        let bad_loop_low_const = r#"
module BadLoopLowConst

const low_c: Int64 = 42

verified total def inf_loop_low_const(n: Int64) -> res: Int64
  requires n >= 1
  ensures  res == n

  i = 0
  while i < n
    invariant i >= 0 && i <= n
    decreases n - i

    match i
    when low_c
      i = i + 1
    when _
      i = 0
    end
  end
  i
end
"#;
        verify_program(&check_str(bad_loop_low_const).unwrap(), &VerifyOptions::default())
            .expect_err("loop with lowercase `when low_c` followed by mutating `when _` MUST fail termination");

        // 8. Adversarial Negative 6 (Rule 7): false postcondition with module-qualified `my_sys.MAGIC` MUST FAIL!
        let main_mod_bad = r#"
module MainModConstBad

verified total def wrong_mod_const(ev: Int64) -> res: Int64
  ensures ev == my_sys.POLLIN ==> res == my_sys.MAGIC + 1

  match ev
  when my_sys.POLLIN
    my_sys.MAGIC
  when _
    0
  end
end
"#;
        let checked_mod_bad = check_with_imports_and_aliases(
            check_str(main_mod_bad).unwrap().program,
            vec![mod_prog],
            aliases,
        )
        .unwrap();
        verify_program(&checked_mod_bad, &VerifyOptions::default())
            .expect_err("false postcondition on module-qualified `my_sys.MAGIC` MUST fail");
    }

    #[test]
    fn verifier_rejects_all_fourteen_review_soundness_repros() {
        // C1: `spec def` with unproven false ensures / unguarded recursion MUST FAIL
        let c1_spec = r#"
module C1SpecContra

spec def contra(x: Int64) -> r: Int64
  ensures r == 0 && r == 1
  contra(x)
end

verified total def exploit(x: Int64) -> r: Int64
  ensures r == 42
  c = contra(x)
  if c == 0 then 0 else 42 end
end
"#;
        verify_program(&check_str(c1_spec).unwrap(), &VerifyOptions::default())
            .expect_err("C1: recursive/false spec def MUST fail verification");

        // C2: `.to_int` on UInt64 must NOT silently assume non-negative Int64 without bounds check
        let c2_to_int = r#"
module C2ToInt

verified total def bad_to_int(x: UInt64) -> r: Int64
  ensures r >= 0
  x.to_int
end
"#;
        verify_program(&check_str(c2_to_int).unwrap(), &VerifyOptions::default())
            .expect_err("C2: UInt64.to_int without x <= Int64::MAX MUST fail");

        // C3a: Narrow integer overflow `200_u8 + 100_u8 > 200_u8` MUST FAIL
        let c3_u8_add = r#"
module C3U8Add

verified total def bad_u8_add -> r: Bool
  ensures r == true
  (200_u8 + 100_u8) > 200_u8
end
"#;
        verify_program(&check_str(c3_u8_add).unwrap(), &VerifyOptions::default())
            .expect_err("C3a: 200_u8 + 100_u8 overflow MUST fail");

        // C3b: Unary negation `-Int64::MIN` overflow MUST FAIL
        let c3_neg_min = r#"
module C3NegMin

verified total def bad_neg(x: Int64) -> r: Int64
  requires x < 0
  ensures  r > 0
  -x
end
"#;
        verify_program(&check_str(c3_neg_min).unwrap(), &VerifyOptions::default())
            .expect_err("C3b: -Int64::MIN overflow MUST fail");

        // C3c: Narrow shift `1_u8 << 8` (LLVM poison) MUST FAIL
        let c3_u8_shl = r#"
module C3U8Shl

verified total def bad_u8_shl -> r: UInt8
  1_u8 << 8_u8
end
"#;
        verify_program(&check_str(c3_u8_shl).unwrap(), &VerifyOptions::default())
            .expect_err("C3c: 1_u8 << 8_u8 shift out-of-width MUST fail");

        // C4: Condition lowered AFTER mutating call havoc (`if x > 0 && zero_x!(mut x)`) MUST FAIL
        let c4_cond_havoc = r#"
module C4CondHavoc

def zero_x!(mut x: Int64) -> Bool
  x = 0
  true
end

verified total def bad_cond_havoc(mut x: Int64) -> Int64
  if x > 0 && zero_x!(mut x)
    10 / x
  else
    0
  end
end
"#;
        verify_program(&check_str(c4_cond_havoc).unwrap(), &VerifyOptions::default())
            .expect_err("C4: mutating call in if condition MUST NOT leave post-havoc x > 0 guard");

        // C5: Pattern variable shadowing outer `x` must NOT leak into outer scope
        let c5_shadow = r#"
module C5Shadow

verified total def bad_shadow -> Int64
  x = 0
  match Some(5)
  when Some(x)
    x
  when None
    0
  end
  10 / x
end
"#;
        verify_program(&check_str(c5_shadow).unwrap(), &VerifyOptions::default())
            .expect_err("C5: shadowed pattern var `Some(x)` MUST NOT overwrite outer `x = 0`");

        // C6: Unqualified enum pattern `when Red` must NOT be UNSAT/dead branch
        let c6_enum_pat = r#"
module C6EnumPat

enum Color = Red | Blue

verified total def bad_enum_pat(c: Color) -> Int64
  match c
  when Red
    10 / 0
  when Blue
    1
  end
end
"#;
        verify_program(&check_str(c6_enum_pat).unwrap(), &VerifyOptions::default())
            .expect_err("C6: division by zero inside unqualified `when Red` arm MUST fail");

        // C7: Unverified callee with `mut` param (even when called with/without `mut`) MUST havoc
        let c7_unverified_mut = r#"
module C7UnverifiedMut

def zero_mut(mut x: Int64) -> Int64
  x = 0
  0
end

verified total def bad_unverified_mut -> Int64
  x = 5
  _ = zero_mut(mut x)
  10 / x
end
"#;
        verify_program(&check_str(c7_unverified_mut).unwrap(), &VerifyOptions::default())
            .expect_err("C7: mut call to unverified helper MUST havoc `x`");

        // C8: Mutation in `if` condition must propagate to `else` branch in `merge_if_envs`
        let c8_else_cond_mut = r#"
module C8ElseCondMut

def clear_false!(mut x: Int64) -> Bool
  x = 0
  false
end

verified total def bad_else_cond_mut -> r: Int64
  ensures r == 5
  x = 5
  if clear_false!(mut x)
    x = 5
  else
    x
  end
  x
end
"#;
        verify_program(&check_str(c8_else_cond_mut).unwrap(), &VerifyOptions::default())
            .expect_err("C8: condition mutation MUST havoc `x` in `else` branch");

        // C9: Mutual recursion through unverified local helper MUST FAIL termination check
        // (even with trivial `ensures true` so the cycle check itself is exercised!)
        let c9_mutual = r#"
module C9Mutual

def unverified_bounce(n: Int64) -> Int64
  verified_loop(n)
end

verified total def verified_loop(n: Int64) -> res: Int64
  ensures true
  unverified_bounce(n)
end
"#;
        let c9_errs = verify_program(&check_str(c9_mutual).unwrap(), &VerifyOptions::default())
            .expect_err("C9: mutual recursion through unverified helper MUST fail");
        assert!(
            c9_errs
                .iter()
                .any(|d| d.message.contains("mutually recursive")),
            "C9: expected mutually recursive termination diagnostic, got: {c9_errs:?}"
        );

        // C10: Const-generic `Ring[4].cap() == Ring[8].cap()` must NOT prove `N == N`
        let c10_const_gen = r#"
module C10ConstGen

struct Ring[const N: Size]
  len: Size
end

impl[const N: Size] Ring[N]
  verified total def cap -> r: Size
    ensures r == N
    N
  end
end

verified total def bad_caps(a: Ring[4], b: Ring[8]) -> r: Bool
  ensures r == true
  a.cap == b.cap
end
"#;
        verify_program(&check_str(c10_const_gen).unwrap(), &VerifyOptions::default())
            .expect_err("C10: distinct const-generic instantiations MUST NOT prove equal");

        // C11: `do ... end` block mutating variable across iterations MUST havoc before checking body
        let c11_do_block = r#"
module C11DoBlock

def repeat_twice(n: Int64) -> Int64 = n

verified total def bad_do_block -> Int64
  x = 1
  repeat_twice(2) do
    _ = 10 / x
    x = 0
  end
  0
end
"#;
        verify_program(&check_str(c11_do_block).unwrap(), &VerifyOptions::default())
            .expect_err("C11: division inside repeated `do` block that zeroes `x` MUST fail");

        // C12: `while` loop with invariant whose `cond` mutates variable MUST havoc before body/exit
        let c12_while_cond_mut = r#"
module C12WhileCondMut

def zap_true!(mut x: Int64) -> Bool
  x = 0
  true
end

verified total def bad_while_cond -> Int64
  x = 1
  i = 0
  while i < 1 && zap_true!(mut x)
    invariant x == 1 && i >= 0 && i <= 1
    decreases 1 - i
    i = i + 1
  end
  10 / x
end
"#;
        verify_program(&check_str(c12_while_cond_mut).unwrap(), &VerifyOptions::default())
            .expect_err("C12: mutating call in while condition MUST fail invariant preservation");

        // C13: `old(...)` inside `forall` must NOT unbind quantifier var `k`
        let c13_old_forall = r#"
module C13OldForall

verified total def bad_old_forall(mut a: FixedArray[Int64, 4])
  requires a[0] == 1 && a[1] == 2
  ensures  forall k in 0...2: a[k] == old(a[k])
  a[0] = 99
  a[1] = 1
end
"#;
        verify_program(&check_str(c13_old_forall).unwrap(), &VerifyOptions::default())
            .expect_err("C13: `old(a[k])` inside `forall k` MUST preserve quantifier var `k`");

        // C14: `arr[opt or return 0] = 1` early return inside LHS index MUST be modeled
        let c14_lhs_index = r#"
module C14LhsIndex

verified total def bad_lhs_index(mut arr: FixedArray[Int64, 4], opt: Int64?) -> r: Int64
  ensures r == 1
  arr[opt or return 0] = 1
  1
end
"#;
        verify_program(&check_str(c14_lhs_index).unwrap(), &VerifyOptions::default())
            .expect_err("C14: `or return 0` inside LHS index MUST fail `ensures r == 1`");

        // Audit: direct `Ffi.free` / `Mem.volatile_write_u64` outside `trusted` MUST be audited
        let audit_unsafe = r#"
module AuditUnsafeIntrinsic

def sneaky(p: RawPtr)
  Ffi.free(p)
  Mem.volatile_write_u64(p, 0_u64)
end
"#;
        let audit_rep = audit_program(&check_str(audit_unsafe).unwrap());
        assert!(
            audit_rep.entries.iter().any(|e| e.kind == "unsafe_intrinsic" && e.reason.contains("Ffi.free")),
            "dm audit MUST flag unchecked Ffi.free"
        );
        assert!(
            audit_rep.entries.iter().any(|e| e.kind == "unsafe_intrinsic" && e.reason.contains("Mem.volatile_write_u64")),
            "dm audit MUST flag unchecked Mem.volatile_write_u64"
        );

        // specs.lock: changing `spec def` body, `enum` variants, or `trusted` block MUST change specs_hash
        let s_base = r#"
module LockTest
enum E = A | B
spec def f(x: Int64) -> Int64 = x + 1
def g -> Int64
  trusted(reason: "ok") do
    1
  end
end
"#;
        let s_spec_changed = s_base.replace("x + 1", "x + 2");
        let s_enum_changed = s_base.replace("A | B", "A | B | C");
        let s_trusted_changed = s_base.replace("\"ok\"", "\"tampered\"");
        let h_base = audit_program(&check_str(s_base).unwrap()).specs_hash;
        assert_ne!(h_base, audit_program(&check_str(&s_spec_changed).unwrap()).specs_hash);
        assert_ne!(h_base, audit_program(&check_str(&s_enum_changed).unwrap()).specs_hash);
        assert_ne!(h_base, audit_program(&check_str(&s_trusted_changed).unwrap()).specs_hash);
    }

    #[test]
    fn verifier_supports_int128_and_uint128_soundly() {
        let valid_128 = r#"
module Verify128

verified total def safe_u128_div(a: UInt128, d: UInt64) -> res: UInt128
  requires d > 0
  ensures  res <= a
  a / d.to_u128
end

verified total def safe_i128_div(a: Int128, b: Int128) -> res: Int128
  requires b != 0
  requires !(a == Int128::MIN && b == -1)
  ensures  res == a / b
  a / b
end
"#;
        let rep = verify_program(&check_str(valid_128).unwrap(), &VerifyOptions::default())
            .expect("valid 128-bit contracts must verify");
        assert!(rep.theorems_proved > 0 && rep.verified);

        // Negative test: missing `!(a == Int128::MIN && b == -1)` guard MUST fail!
        let unsafe_i128_div = r#"
module UnsafeI128Div

verified total def bad_div(a: Int128, b: Int128) -> res: Int128
  requires b != 0
  ensures  res == a / b
  a / b
end
"#;
        verify_program(&check_str(unsafe_i128_div).unwrap(), &VerifyOptions::default())
            .expect_err("i128::MIN / -1 without guard MUST be rejected by verifier");
    }

    #[test]
    fn verifier_gpu_kernel_bounds_positive_and_negative() {
        // Positive: guarded `gpu.id` with matching slice lengths MUST prove every VRAM read & write!
        let valid_kernel = r#"
module ValidGpuKernel

verified gpu kernel def vec_add_checked(
  a: GpuSlice[Float32],
  b: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && a.len == n && b.len == n && out.len == n
  i = gpu.id
  return if i >= n
  out[i] = a[i] + b[i]
end
"#;
        let rep = verify_program(&check_str(valid_kernel).unwrap(), &VerifyOptions::default())
            .expect("valid guarded GPU kernel must verify all GpuSlice bounds");
        assert!(rep.theorems_proved >= 3 && rep.verified);

        // Negative 1 (adversarial): forgetting `return if i >= n` MUST FAIL!
        let oob_missing_guard = r#"
module BadGpuNoGuard

verified gpu kernel def vec_add_oob(
  a: GpuSlice[Float32],
  b: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && a.len == n && b.len == n && out.len == n
  i = gpu.id
  out[i] = a[i] + b[i]
end
"#;
        verify_program(&check_str(oob_missing_guard).unwrap(), &VerifyOptions::default())
            .expect_err("unguarded GPU kernel VRAM access MUST be rejected by verifier");

        // Negative 2 (adversarial): off-by-one write `out[i + 1]` even WITH `i >= n` guard MUST FAIL!
        let oob_off_by_one = r#"
module BadGpuOffByOne

verified gpu kernel def vec_add_off_by_one(
  a: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && a.len == n && out.len == n
  i = gpu.id
  return if i >= n
  out[i + 1] = a[i]
end
"#;
        verify_program(&check_str(oob_off_by_one).unwrap(), &VerifyOptions::default())
            .expect_err("off-by-one GPU kernel write MUST be rejected by verifier");
    }
}
