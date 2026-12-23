use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static LEAN_TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

use demantoid_ast::*;
use demantoid_typeck::{CheckedProgram, Ty};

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
    pub emit_lean_dir: Option<PathBuf>,
    pub run_lean: bool,
    pub lean_bin: Option<PathBuf>,
}

impl Default for VerifyOptions {
    fn default() -> Self {
        Self {
            emit_lean_dir: None,
            run_lean: true,
            lean_bin: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VerifyOutcome {
    pub module: String,
    pub theorems_generated: usize,
    pub theorems_proved: usize,
    pub lean_source: String,
    pub lean_checked: bool,
    pub audit: AuditReport,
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

    let specs_hash = compute_specs_hash(&checked.program);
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
                collect_trusted_expr(&c.value, &const_name, imported_from, entries);
            }
            ItemKind::TypeAlias(_) | ItemKind::Struct(_) | ItemKind::Enum(_) => {}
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
    if let Some(body) = &f.body {
        match body {
            FnBody::Expr(e) => collect_trusted_expr(e, &full_name, imported_from, entries),
            FnBody::Block(stmts) => {
                for s in stmts {
                    collect_trusted_stmt(s, &full_name, imported_from, entries);
                }
            }
        }
    }
    for p in &f.params {
        if let Param::Regular {
            default: Some(e), ..
        } = p
        {
            collect_trusted_expr(e, &full_name, imported_from, entries);
        }
    }
}

fn collect_trusted_stmt(
    stmt: &Stmt,
    fn_name: &str,
    imported_from: Option<&str>,
    entries: &mut Vec<AuditEntry>,
) {
    match &stmt.kind {
        StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
            collect_trusted_expr(e, fn_name, imported_from, entries);
        }
        StmtKind::Assign { target, value, .. } => {
            match target {
                AssignTarget::Expr(lhs) => {
                    collect_trusted_expr(lhs, fn_name, imported_from, entries);
                }
                AssignTarget::Multi(targets) => {
                    for lhs in targets {
                        collect_trusted_expr(lhs, fn_name, imported_from, entries);
                    }
                }
                AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
            }
            collect_trusted_expr(value, fn_name, imported_from, entries);
        }
        StmtKind::Return { value, guard } => {
            if let Some(e) = value {
                collect_trusted_expr(e, fn_name, imported_from, entries);
            }
            if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                collect_trusted_expr(c, fn_name, imported_from, entries);
            }
        }
        StmtKind::Break { guard } | StmtKind::Next { guard } => {
            if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                collect_trusted_expr(c, fn_name, imported_from, entries);
            }
        }
        StmtKind::While {
            cond,
            contracts,
            body,
        } => {
            collect_trusted_expr(cond, fn_name, imported_from, entries);
            for c in contracts {
                collect_trusted_expr(&c.expr, fn_name, imported_from, entries);
            }
            for s in body {
                collect_trusted_stmt(s, fn_name, imported_from, entries);
            }
        }
        StmtKind::For { iter, body, .. } => {
            collect_trusted_expr(iter, fn_name, imported_from, entries);
            for s in body {
                collect_trusted_stmt(s, fn_name, imported_from, entries);
            }
        }
        StmtKind::Defer(body) | StmtKind::Proof(body) => {
            for s in body {
                collect_trusted_stmt(s, fn_name, imported_from, entries);
            }
        }
    }
}

fn collect_trusted_if_cond(
    cond: &IfCond,
    fn_name: &str,
    imported_from: Option<&str>,
    entries: &mut Vec<AuditEntry>,
) {
    match cond {
        IfCond::Expr(e) => collect_trusted_expr(e, fn_name, imported_from, entries),
        IfCond::Binding { value, .. } => {
            collect_trusted_expr(value, fn_name, imported_from, entries)
        }
    }
}

fn collect_trusted_expr(
    expr: &Expr,
    fn_name: &str,
    imported_from: Option<&str>,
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
                    collect_trusted_expr(e, fn_name, imported_from, entries);
                }
            }
        }
        ExprKind::ArrayLit(elems) | ExprKind::Tuple(elems) => {
            for e in elems {
                collect_trusted_expr(e, fn_name, imported_from, entries);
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
                collect_trusted_stmt(s, fn_name, imported_from, entries);
            }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            collect_trusted_expr(callee, fn_name, imported_from, entries);
            for a in args {
                collect_trusted_expr(&a.value, fn_name, imported_from, entries);
            }
            if let Some(b) = block {
                for s in &b.body {
                    collect_trusted_stmt(s, fn_name, imported_from, entries);
                }
            }
        }
        ExprKind::Binary { left, right, .. } => {
            collect_trusted_expr(left, fn_name, imported_from, entries);
            collect_trusted_expr(right, fn_name, imported_from, entries);
        }
        ExprKind::Unary { expr, .. } => {
            collect_trusted_expr(expr, fn_name, imported_from, entries);
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_trusted_expr(s, fn_name, imported_from, entries);
            }
            if let Some(e) = end {
                collect_trusted_expr(e, fn_name, imported_from, entries);
            }
        }
        ExprKind::Path { base, .. } | ExprKind::FieldAccess { base, .. } => {
            collect_trusted_expr(base, fn_name, imported_from, entries);
        }
        ExprKind::Index { base, index } => {
            collect_trusted_expr(base, fn_name, imported_from, entries);
            collect_trusted_expr(index, fn_name, imported_from, entries);
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            collect_trusted_if_cond(cond, fn_name, imported_from, entries);
            for s in then_branch {
                collect_trusted_stmt(s, fn_name, imported_from, entries);
            }
            for (c, b) in elsifs {
                collect_trusted_if_cond(c, fn_name, imported_from, entries);
                for s in b {
                    collect_trusted_stmt(s, fn_name, imported_from, entries);
                }
            }
            if let Some(eb) = else_branch {
                for s in eb {
                    collect_trusted_stmt(s, fn_name, imported_from, entries);
                }
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_trusted_expr(scrutinee, fn_name, imported_from, entries);
            for arm in arms {
                for s in &arm.body {
                    collect_trusted_stmt(s, fn_name, imported_from, entries);
                }
            }
        }
        ExprKind::OrControl { expr, fallback } => {
            collect_trusted_expr(expr, fn_name, imported_from, entries);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    collect_trusted_expr(e, fn_name, imported_from, entries);
                }
                OrFallback::Block(stmts) => {
                    for s in stmts {
                        collect_trusted_stmt(s, fn_name, imported_from, entries);
                    }
                }
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
            }
        }
        ExprKind::Lambda { body, .. } => {
            collect_trusted_expr(body, fn_name, imported_from, entries);
        }
        ExprKind::Forall { domain, body, .. } => {
            collect_trusted_expr(domain, fn_name, imported_from, entries);
            collect_trusted_expr(body, fn_name, imported_from, entries);
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_trusted_expr(base, fn_name, imported_from, entries);
            for (_, v) in updates {
                collect_trusted_expr(v, fn_name, imported_from, entries);
            }
        }
        ExprKind::MapLit(entries_kv) => {
            for (k, v) in entries_kv {
                collect_trusted_expr(k, fn_name, imported_from, entries);
                collect_trusted_expr(v, fn_name, imported_from, entries);
            }
        }
        ExprKind::Yield(args) => {
            for a in args {
                collect_trusted_expr(a, fn_name, imported_from, entries);
            }
        }
        ExprKind::Spread(inner) => {
            collect_trusted_expr(inner, fn_name, imported_from, entries);
        }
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
    for item in &program.items {
        match &item.kind {
            ItemKind::TypeAlias(ta) if ta.refinement.is_some() => {
                writeln!(canonical, "type {} = {:?} where {:?}", ta.name, ta.target.kind, ta.refinement).unwrap();
            }
            ItemKind::Struct(st) if !st.invariants.is_empty() => {
                writeln!(canonical, "struct {} invariants={:?}", st.name, st.invariants).unwrap();
            }
            ItemKind::Fn(f)
                if f.modifiers.is_verified
                    || f.modifiers.is_total
                    || f.modifiers.trusted_reason.is_some()
                    || !f.contracts.is_empty() =>
            {
                writeln!(
                    canonical,
                    "fn {} mods={:?} params={:?} ret={:?} contracts={:?}",
                    f.name, f.modifiers, f.params, f.ret, f.contracts
                )
                .unwrap();
            }
            ItemKind::ExternSpec(es) => {
                writeln!(canonical, "extern_spec {} methods={:?}", es.lib_name, es.methods).unwrap();
            }
            _ => {}
        }
    }
    sha256_hex(canonical.as_bytes())
}

// ==================== Functional VIR -> Lean 4 Emitter & Checker ====================

pub fn verify_program(
    checked: &CheckedProgram,
    opts: &VerifyOptions,
) -> Result<VerifyOutcome, Vec<Diagnostic>> {
    let audit = audit_program(checked);
    let module = audit.module.clone();

    let mut emitter = LeanEmitter::new(checked);
    let (lean_source, theorems_generated) = emitter.emit_module(&module)?;

    if let Some(dir) = &opts.emit_lean_dir {
        let _ = std::fs::create_dir_all(dir);
        let out_file = dir.join(format!("{module}.lean"));
        std::fs::write(&out_file, &lean_source).map_err(|e| {
            vec![Diagnostic::new(
                format!("failed to write Lean file `{}`: {e}", out_file.display()),
                Span::default(),
            )]
        })?;
    }

    if theorems_generated == 0 {
        return Ok(VerifyOutcome {
            module,
            theorems_generated: 0,
            theorems_proved: 0,
            lean_source,
            lean_checked: false,
            audit,
        });
    }

    if !opts.run_lean {
        return Ok(VerifyOutcome {
            module,
            theorems_generated,
            theorems_proved: 0,
            lean_source,
            lean_checked: false,
            audit,
        });
    }

    let lean_bin = find_lean_binary(opts.lean_bin.as_deref()).ok_or_else(|| {
        vec![Diagnostic::new(
            "Lean 4 binary not found in PATH or ~/.elan/bin/lean; install Lean 4 to run formal verification",
            Span::default(),
        )]
    })?;

    // Check with real Lean 4 kernel!
    let seq = LEAN_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = std::env::temp_dir().join(format!(
        "demantoid_verify_{}_{}_{}.lean",
        module,
        std::process::id(),
        seq
    ));
    std::fs::write(&tmp_path, &lean_source).map_err(|e| {
        vec![Diagnostic::new(
            format!("failed to write temp Lean file: {e}"),
            Span::default(),
        )]
    })?;

    let output = Command::new(&lean_bin)
        .arg(&tmp_path)
        .output()
        .map_err(|e| {
            vec![Diagnostic::new(
                format!("failed to execute Lean 4 `{}`: {e}", lean_bin.display()),
                Span::default(),
            )]
        })?;

    let _ = std::fs::remove_file(&tmp_path);

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    // Reject `sorry` or non-zero exit status from Lean 4 kernel!
    if !output.status.success() || stdout.contains("declaration uses 'sorry'") {
        let details = if !stderr.trim().is_empty() {
            format!("{stdout}\n{stderr}")
        } else {
            stdout.to_string()
        };
        return Err(vec![Diagnostic::new(
            format!(
                "formal verification failed in Lean 4 kernel (module `{module}`):\n{}",
                details.trim()
            ),
            Span::default(),
        )]);
    }

    Ok(VerifyOutcome {
        module,
        theorems_generated,
        theorems_proved: theorems_generated,
        lean_source,
        lean_checked: true,
        audit,
    })
}

fn find_lean_binary(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if p.exists() {
            return Some(p.to_path_buf());
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let elan = PathBuf::from(home).join(".elan/bin/lean");
        if elan.exists() {
            return Some(elan);
        }
    }
    if Command::new("lean").arg("--version").output().is_ok() {
        return Some(PathBuf::from("lean"));
    }
    None
}

struct LeanEmitter<'a> {
    checked: &'a CheckedProgram,
    refinements: HashMap<String, Expr>,
    structs: HashMap<String, StructDecl>,
    scrut_counter: Cell<usize>,
}

impl<'a> LeanEmitter<'a> {
    fn new(checked: &'a CheckedProgram) -> Self {
        let mut refinements = HashMap::new();
        let mut structs = HashMap::new();
        for item in checked
            .imported_programs
            .iter()
            .flat_map(|p| p.items.iter())
            .chain(checked.program.items.iter())
        {
            match &item.kind {
                ItemKind::TypeAlias(ta) => {
                    if let Some(pred) = &ta.refinement {
                        refinements.insert(ta.name.clone(), pred.clone());
                    }
                }
                ItemKind::Struct(st) => {
                    structs.insert(st.name.clone(), st.clone());
                }
                _ => {}
            }
        }
        Self {
            checked,
            refinements,
            structs,
            scrut_counter: Cell::new(0),
        }
    }

    fn emit_module(&mut self, module: &str) -> Result<(String, usize), Vec<Diagnostic>> {
        let mut out = String::new();
        let mut theorem_count = 0usize;

        writeln!(
            out,
            "-- Auto-generated Functional VIR & Lean 4 Verification Obligations for Demantoid module `{module}`"
        )
        .unwrap();
        writeln!(out, "namespace Demantoid_{module}").unwrap();
        writeln!(out).unwrap();
        writeln!(out, "def I64_MIN : Int := -9223372036854775808").unwrap();
        writeln!(out, "def I64_MAX : Int := 9223372036854775807").unwrap();
        writeln!(out, "def U64_MAX : Int := 18446744073709551615").unwrap();
        writeln!(out).unwrap();

        // Emit simple structs used in verified functions
        for st in self.structs.values() {
            if st.is_view || !st.generics.is_empty() {
                continue;
            }
            if st
                .fields
                .iter()
                .all(|f| self.is_lean_scalar_type(&f.ty))
            {
                writeln!(out, "structure {} where", st.name).unwrap();
                for f in &st.fields {
                    writeln!(out, "  {} : {}", f.name, self.lean_type(&f.ty)).unwrap();
                }
                writeln!(out, "  deriving DecidableEq, Repr").unwrap();
                writeln!(out).unwrap();
            }
        }

        for item in &self.checked.program.items {
            if let ItemKind::Fn(f) = &item.kind {
                if (f.modifiers.is_verified || f.modifiers.is_total)
                    && f.modifiers.trusted_reason.is_none()
                    && f.body.is_some()
                {
                    theorem_count += self.emit_fn_obligations(f, &mut out)?;
                }
            }
        }

        writeln!(out, "end Demantoid_{module}").unwrap();
        Ok((out, theorem_count))
    }

    fn is_lean_scalar_type(&self, ty: &TypeExpr) -> bool {
        let r = self.resolve_type_name(ty);
        matches!(
            r.as_str(),
            "Int" | "Int64" | "Int32" | "Int16" | "Int8"
                | "UInt" | "UInt64" | "UInt32" | "UInt16" | "UInt8" | "Size" | "USize"
                | "Bool"
        ) || self.refinements.contains_key(&r)
    }

    fn resolve_type_name(&self, ty: &TypeExpr) -> String {
        match &ty.kind {
            TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn lean_type(&self, ty: &TypeExpr) -> String {
        let name = self.resolve_type_name(ty);
        match name.as_str() {
            "Bool" => "Bool".to_string(),
            "Unit" => "Unit".to_string(),
            _ if self.structs.contains_key(&name) => name,
            _ => "Int".to_string(),
        }
    }

    fn emit_fn_obligations(
        &self,
        f: &FnDecl,
        out: &mut String,
    ) -> Result<usize, Vec<Diagnostic>> {
        let mut count = 0usize;

        // Collect parameters & hypotheses (refinement predicates + machine bounds + requires)
        let mut param_decls = Vec::new();
        let mut hyps: Vec<(String, String)> = Vec::new();
        let mut mut_params: Vec<(String, String)> = Vec::new();
        let mut hyp_idx = 0usize;

        for p in &f.params {
            if let Param::Regular { mode, name, ty, .. } = p {
                let lname = sanitize_lean_ident(name);
                let ltype = self.lean_type(ty);
                param_decls.push(format!("({lname} : {ltype})"));
                if *mode == ParamMode::Mut {
                    mut_params.push((name.clone(), ltype.clone()));
                }
                let raw_name = self.resolve_type_name(ty);
                // Add integer machine bounds for signed/unsigned types
                if matches!(raw_name.as_str(), "UInt" | "UInt64" | "Size" | "USize") {
                    hyps.push((format!("h_b{hyp_idx}"), format!("0 ≤ {lname} ∧ {lname} ≤ U64_MAX")));
                    hyp_idx += 1;
                } else if matches!(raw_name.as_str(), "Int" | "Int64") {
                    hyps.push((format!("h_b{hyp_idx}"), format!("I64_MIN ≤ {lname} ∧ {lname} ≤ I64_MAX")));
                    hyp_idx += 1;
                } else if let Some(pred) = self.refinements.get(&raw_name) {
                    // Add base type bounds + refinement predicate replacing `self` with `lname`
                    if let Some(Ty::Refined { base, .. }) = self.checked.type_aliases.get(&raw_name) {
                        match base.as_ref() {
                            Ty::UInt64 => {
                                hyps.push((format!("h_b{hyp_idx}"), format!("0 ≤ {lname} ∧ {lname} ≤ U64_MAX")));
                                hyp_idx += 1;
                            }
                            Ty::Int64 => {
                                hyps.push((format!("h_b{hyp_idx}"), format!("I64_MIN ≤ {lname} ∧ {lname} ≤ I64_MAX")));
                                hyp_idx += 1;
                            }
                            _ => {}
                        }
                    }
                    let pred_lean = self.emit_expr(pred, Some(&lname), &HashMap::new(), true);
                    hyps.push((format!("h_ref{hyp_idx}"), pred_lean));
                    hyp_idx += 1;
                }
            }
        }

        // Collect `requires` clauses
        for c in &f.contracts {
            if matches!(c.kind, ContractKind::Requires) {
                let e = self.emit_expr(&c.expr, None, &HashMap::new(), true);
                hyps.push((format!("h_req{hyp_idx}"), e));
                hyp_idx += 1;
            }
        }

        // Collect division/modulo obligations inside body (for total / verified safety!)
        let mut div_checks: Vec<(String, String, Vec<String>)> = Vec::new();
        if let Some(body) = &f.body {
            let empty_env = HashMap::new();
            match body {
                FnBody::Expr(e) => {
                    self.collect_div_checks(e, &mut Vec::new(), &empty_env, &mut div_checks)
                }
                FnBody::Block(stmts) => {
                    self.collect_div_checks_block(
                        stmts,
                        &mut Vec::new(),
                        &empty_env,
                        &mut div_checks,
                    );
                }
            }
        }

        let lean_fn_name = sanitize_lean_ident(&f.name);

        // Emit division safety theorems (proves b != 0 AND !(a == I64_MIN && b == -1))
        for (i, (lhs, rhs, guards)) in div_checks.iter().enumerate() {
            let mut all_hyps = hyps.clone();
            for (gi, g) in guards.iter().enumerate() {
                all_hyps.push((format!("h_g{gi}"), g.clone()));
            }
            let params_str = param_decls.join(" ");
            let hyps_str = all_hyps
                .iter()
                .map(|(n, p)| format!("({n} : {p})"))
                .collect::<Vec<_>>()
                .join(" ");
            writeln!(
                out,
                "theorem {lean_fn_name}_div_safe_{i} {params_str} {hyps_str} :"
            )
            .unwrap();
            writeln!(
                out,
                "    ({rhs} ≠ 0) ∧ ¬({lhs} = I64_MIN ∧ {rhs} = -1) := by"
            )
            .unwrap();
            writeln!(
                out,
                "  first | omega | (repeat split) <;> omega | decide | grind"
            )
            .unwrap();
            writeln!(out).unwrap();
            count += 1;
        }

        // Emit Functional VIR definition + postcondition (`ensures`) theorems if any `ensures` exist
        let ensures_clauses: Vec<&ContractClause> = f
            .contracts
            .iter()
            .filter(|c| matches!(c.kind, ContractKind::Ensures))
            .collect();

        if !ensures_clauses.is_empty() {
            let ret_binding = f
                .ret
                .as_ref()
                .and_then(|r| r.binding.clone())
                .unwrap_or_else(|| "result".to_string());
            let ret_ltype = f
                .ret
                .as_ref()
                .map(|r| self.lean_type(&r.ty))
                .unwrap_or_else(|| "Unit".to_string());

            // Check if this function mutates params (MVS functional state transform!)
            let (vir_body, post_env) = self.lower_fn_body_to_lean(f.body.as_ref().unwrap(), &mut_params);

            let params_str = param_decls.join(" ");
            let hyps_str = hyps
                .iter()
                .map(|(n, p)| format!("({n} : {p})"))
                .collect::<Vec<_>>()
                .join(" ");

            if mut_params.is_empty() {
                writeln!(
                    out,
                    "def {lean_fn_name}_vir {params_str} : {ret_ltype} :="
                )
                .unwrap();
                writeln!(out, "  {vir_body}").unwrap();
                writeln!(out).unwrap();

                for (ei, c) in ensures_clauses.iter().enumerate() {
                    let mut env_map = HashMap::new();
                    env_map.insert(
                        ret_binding.clone(),
                        format!("({lean_fn_name}_vir {})", self.param_names_str(f)),
                    );
                    let ens_lean = self.emit_expr(&c.expr, None, &env_map, true);
                    writeln!(
                        out,
                        "theorem {lean_fn_name}_ensures_{ei} {params_str} {hyps_str} :"
                    )
                    .unwrap();
                    writeln!(out, "    {ens_lean} := by").unwrap();
                    writeln!(out, "  unfold {lean_fn_name}_vir").unwrap();
                    writeln!(out, "  first | trivial | omega | (repeat split) <;> omega | decide | grind").unwrap();
                    writeln!(out).unwrap();
                    count += 1;
                }
            } else {
                // MVS pure functional state transform for `mut` params!
                // Every `mut x` starts as `x` (`old(x)`) and becomes its updated expression in `post_env`.
                for (ei, c) in ensures_clauses.iter().enumerate() {
                    let ens_lean = self.emit_expr(&c.expr, None, &post_env, true);
                    writeln!(
                        out,
                        "theorem {lean_fn_name}_ensures_{ei} {params_str} {hyps_str} :"
                    )
                    .unwrap();
                    writeln!(out, "    {ens_lean} := by").unwrap();
                    writeln!(out, "  first | trivial | omega | (repeat split) <;> omega | decide | grind").unwrap();
                    writeln!(out).unwrap();
                    count += 1;
                }
            }
        }

        Ok(count)
    }

    fn param_names_str(&self, f: &FnDecl) -> String {
        f.params
            .iter()
            .filter_map(|p| match p {
                Param::Regular { name, .. } => Some(sanitize_lean_ident(name)),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn lower_fn_body_to_lean(
        &self,
        body: &FnBody,
        mut_params: &[(String, String)],
    ) -> (String, HashMap<String, String>) {
        let mut post_env: HashMap<String, String> = HashMap::new();
        for (mp, _) in mut_params {
            post_env.insert(mp.clone(), sanitize_lean_ident(mp));
        }

        match body {
            FnBody::Expr(e) => (self.emit_expr(e, None, &post_env, false), post_env),
            FnBody::Block(stmts) => self.lower_stmts_to_lean(stmts, &post_env, "()"),
        }
    }

    fn lower_stmts_to_lean(
        &self,
        stmts: &[Stmt],
        env: &HashMap<String, String>,
        default_val: &str,
    ) -> (String, HashMap<String, String>) {
        let Some((first, rest)) = stmts.split_first() else {
            return (default_val.to_string(), env.clone());
        };
        let is_last = rest.is_empty();
        match &first.kind {
            StmtKind::TypedLet { name, value, .. } => {
                let lname = sanitize_lean_ident(name);
                let v = self.emit_expr(value, None, env, false);
                let mut next_env = env.clone();
                next_env.remove(name);
                let (rest_expr, final_env) = self.lower_stmts_to_lean(rest, &next_env, default_val);
                (format!("(let {lname} := {v}; {rest_expr})"), final_env)
            }
            StmtKind::Assign { target, op, value } => {
                let rhs = self.emit_expr(value, None, env, false);
                match target {
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(name),
                        ..
                    }) => {
                        let lname = sanitize_lean_ident(name);
                        let cur = env.get(name).cloned().unwrap_or_else(|| lname.clone());
                        let new_val = match op {
                            AssignOp::Assign | AssignOp::CoalesceAssign => rhs,
                            AssignOp::AddAssign => format!("({cur} + {rhs})"),
                            AssignOp::SubAssign => format!("({cur} - {rhs})"),
                            AssignOp::MulAssign => format!("({cur} * {rhs})"),
                            AssignOp::DivAssign => format!("(Int.tdiv {cur} {rhs})"),
                        };
                        if env.contains_key(name) {
                            let mut next_env = env.clone();
                            next_env.insert(name.clone(), new_val);
                            self.lower_stmts_to_lean(rest, &next_env, default_val)
                        } else {
                            let (rest_expr, final_env) =
                                self.lower_stmts_to_lean(rest, env, default_val);
                            (format!("(let {lname} := {new_val}; {rest_expr})"), final_env)
                        }
                    }
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::FieldAccess { base, field, .. },
                        ..
                    }) => {
                        let mut next_env = env.clone();
                        if let ExprKind::Ident(var) = &base.kind {
                            let cur = next_env
                                .get(var)
                                .cloned()
                                .unwrap_or_else(|| sanitize_lean_ident(var));
                            let cur_field = format!("({cur}).{field}");
                            let new_field = match op {
                                AssignOp::Assign | AssignOp::CoalesceAssign => rhs,
                                AssignOp::AddAssign => format!("({cur_field} + {rhs})"),
                                AssignOp::SubAssign => format!("({cur_field} - {rhs})"),
                                AssignOp::MulAssign => format!("({cur_field} * {rhs})"),
                                AssignOp::DivAssign => format!("(Int.tdiv {cur_field} {rhs})"),
                            };
                            next_env.insert(
                                var.clone(),
                                format!("{{ {cur} with {field} := {new_field} }}"),
                            );
                        }
                        self.lower_stmts_to_lean(rest, &next_env, default_val)
                    }
                    AssignTarget::StructFields(fields) => {
                        let mut next_env = env.clone();
                        for (_, local_name) in fields {
                            next_env.remove(local_name);
                        }
                        let (rest_expr, final_env) =
                            self.lower_stmts_to_lean(rest, &next_env, default_val);
                        let is_bare_ident = !rhs.is_empty()
                            && rhs
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || c == '_');
                        if is_bare_ident || fields.len() <= 1 {
                            let mut full = rest_expr;
                            for (field_name, local_name) in fields.iter().rev() {
                                let lname = sanitize_lean_ident(local_name);
                                full = format!("(let {lname} := ({rhs}).{field_name}; {full})");
                            }
                            (full, final_env)
                        } else {
                            let idx = self.scrut_counter.get();
                            self.scrut_counter.set(idx + 1);
                            let tmp = format!("__scrut_{idx}");
                            let mut full = rest_expr;
                            for (field_name, local_name) in fields.iter().rev() {
                                let lname = sanitize_lean_ident(local_name);
                                full = format!("(let {lname} := ({tmp}).{field_name}; {full})");
                            }
                            (format!("(let {tmp} := {rhs}; {full})"), final_env)
                        }
                    }
                    _ => self.lower_stmts_to_lean(rest, env, default_val),
                }
            }
            StmtKind::Return { value, guard } => {
                let ret_val = match value {
                    Some(e) => self.emit_expr(e, None, env, false),
                    None => default_val.to_string(),
                };
                match guard {
                    None => (ret_val, env.clone()),
                    Some(g) => {
                        let cond_str = match g {
                            PostfixGuard::If(c) => self.emit_expr(c, None, env, true),
                            PostfixGuard::Unless(c) => {
                                format!("¬({})", self.emit_expr(c, None, env, true))
                            }
                        };
                        let (rest_expr, rest_env) =
                            self.lower_stmts_to_lean(rest, env, default_val);
                        let expr = format!("(if {cond_str} then {ret_val} else {rest_expr})");
                        let mut merged_env = env.clone();
                        for (k, before_val) in env {
                            if let Some(after_val) = rest_env.get(k) {
                                if after_val != before_val {
                                    merged_env.insert(
                                        k.clone(),
                                        format!(
                                            "(if {cond_str} then {before_val} else {after_val})"
                                        ),
                                    );
                                }
                            }
                        }
                        (expr, merged_env)
                    }
                }
            }
            StmtKind::Expr(e) if is_last => (self.emit_expr(e, None, env, false), env.clone()),
            _ => self.lower_stmts_to_lean(rest, env, default_val),
        }
    }

    fn collect_div_checks(
        &self,
        expr: &Expr,
        guards: &mut Vec<String>,
        env: &HashMap<String, String>,
        out: &mut Vec<(String, String, Vec<String>)>,
    ) {
        match &expr.kind {
            ExprKind::Binary { op, left, right } => {
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    let l = self.emit_expr(left, None, env, false);
                    let r = self.emit_expr(right, None, env, false);
                    out.push((l, r, guards.clone()));
                }
                self.collect_div_checks(left, guards, env, out);
                self.collect_div_checks(right, guards, env, out);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let saved_len = guards.len();
                match cond.as_ref() {
                    IfCond::Expr(ce) => {
                        self.collect_div_checks(ce, guards, env, out);
                        let g = self.emit_expr(ce, None, env, true);
                        guards.push(g.clone());
                        self.collect_div_checks_block(then_branch, guards, env, out);
                        guards.pop();
                        guards.push(format!("¬({g})"));
                    }
                    IfCond::Binding { value, .. } => {
                        self.collect_div_checks(value, guards, env, out);
                        self.collect_div_checks_block(then_branch, guards, env, out);
                    }
                }
                for (ec, eb) in elsifs {
                    match ec {
                        IfCond::Expr(ce) => {
                            self.collect_div_checks(ce, guards, env, out);
                            let g = self.emit_expr(ce, None, env, true);
                            guards.push(g.clone());
                            self.collect_div_checks_block(eb, guards, env, out);
                            guards.pop();
                            guards.push(format!("¬({g})"));
                        }
                        IfCond::Binding { value, .. } => {
                            self.collect_div_checks(value, guards, env, out);
                            self.collect_div_checks_block(eb, guards, env, out);
                        }
                    }
                }
                if let Some(eb) = else_branch {
                    self.collect_div_checks_block(eb, guards, env, out);
                }
                guards.truncate(saved_len);
            }
            ExprKind::Match { scrutinee, arms } => {
                self.collect_div_checks(scrutinee, guards, env, out);
                let scrut_lean = self.emit_expr(scrutinee, None, env, false);
                let saved_len = guards.len();
                for arm in arms {
                    match &arm.pattern {
                        Pattern::Wildcard => {
                            self.collect_div_checks_block(&arm.body, guards, env, out);
                            break;
                        }
                        Pattern::Ident(name) => {
                            let mut arm_env = env.clone();
                            arm_env.insert(name.clone(), scrut_lean.clone());
                            self.collect_div_checks_block(&arm.body, guards, &arm_env, out);
                            break;
                        }
                        pat => {
                            self.collect_div_checks_pattern(pat, guards, env, out);
                            if let Some(cond) =
                                self.pattern_match_cond(&scrut_lean, pat, None, env)
                            {
                                guards.push(cond.clone());
                                self.collect_div_checks_block(&arm.body, guards, env, out);
                                guards.pop();
                                guards.push(format!("¬({cond})"));
                            } else {
                                self.collect_div_checks_block(&arm.body, guards, env, out);
                            }
                        }
                    }
                }
                guards.truncate(saved_len);
            }
            ExprKind::Unary { expr: inner, .. } => {
                self.collect_div_checks(inner, guards, env, out)
            }
            ExprKind::Call { callee, args, .. } => {
                self.collect_div_checks(callee, guards, env, out);
                for a in args {
                    self.collect_div_checks(&a.value, guards, env, out);
                }
            }
            ExprKind::FieldAccess { base, .. } => self.collect_div_checks(base, guards, env, out),
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.collect_div_checks(s, guards, env, out);
                }
                if let Some(e) = end {
                    self.collect_div_checks(e, guards, env, out);
                }
            }
            ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
                for e in elems {
                    self.collect_div_checks(e, guards, env, out);
                }
            }
            ExprKind::StructUpdate { base, updates } => {
                self.collect_div_checks(base, guards, env, out);
                for (_, v) in updates {
                    self.collect_div_checks(v, guards, env, out);
                }
            }
            ExprKind::MapLit(entries) => {
                for (k, v) in entries {
                    self.collect_div_checks(k, guards, env, out);
                    self.collect_div_checks(v, guards, env, out);
                }
            }
            ExprKind::Spread(inner) => self.collect_div_checks(inner, guards, env, out),
            _ => {}
        }
    }

    fn collect_div_checks_pattern(
        &self,
        pat: &Pattern,
        guards: &mut Vec<String>,
        env: &HashMap<String, String>,
        out: &mut Vec<(String, String, Vec<String>)>,
    ) {
        match pat {
            Pattern::Literal(e) => self.collect_div_checks(e, guards, env, out),
            Pattern::Range { start, end, .. } => {
                self.collect_div_checks(start, guards, env, out);
                self.collect_div_checks(end, guards, env, out);
            }
            Pattern::Or(pats) => {
                for p in pats {
                    self.collect_div_checks_pattern(p, guards, env, out);
                }
            }
            _ => {}
        }
    }

    fn collect_div_checks_block(
        &self,
        stmts: &[Stmt],
        guards: &mut Vec<String>,
        env: &HashMap<String, String>,
        out: &mut Vec<(String, String, Vec<String>)>,
    ) {
        let saved_len = guards.len();
        let mut local_env = env.clone();
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Expr(e) => {
                    self.collect_div_checks(e, guards, &local_env, out);
                }
                StmtKind::TypedLet { name, value, .. } => {
                    self.collect_div_checks(value, guards, &local_env, out);
                    let v = self.emit_expr(value, None, &local_env, false);
                    local_env.insert(name.clone(), v);
                }
                StmtKind::Assign { target, op, value } => {
                    self.collect_div_checks(value, guards, &local_env, out);
                    let rhs = self.emit_expr(value, None, &local_env, false);
                    match target {
                        AssignTarget::Expr(Expr {
                            kind: ExprKind::Ident(name),
                            ..
                        }) => {
                            let cur = local_env
                                .get(name)
                                .cloned()
                                .unwrap_or_else(|| sanitize_lean_ident(name));
                            let new_val = match op {
                                AssignOp::Assign | AssignOp::CoalesceAssign => rhs,
                                AssignOp::AddAssign => format!("({cur} + {rhs})"),
                                AssignOp::SubAssign => format!("({cur} - {rhs})"),
                                AssignOp::MulAssign => format!("({cur} * {rhs})"),
                                AssignOp::DivAssign => {
                                    out.push((cur.clone(), rhs.clone(), guards.clone()));
                                    format!("(Int.tdiv {cur} {rhs})")
                                }
                            };
                            local_env.insert(name.clone(), new_val);
                        }
                        AssignTarget::Expr(Expr {
                            kind: ExprKind::FieldAccess { base, field, .. },
                            ..
                        }) => {
                            if let ExprKind::Ident(var) = &base.kind {
                                let cur = local_env
                                    .get(var)
                                    .cloned()
                                    .unwrap_or_else(|| sanitize_lean_ident(var));
                                let cur_field = format!("({cur}).{field}");
                                let new_field = match op {
                                    AssignOp::Assign | AssignOp::CoalesceAssign => rhs,
                                    AssignOp::AddAssign => format!("({cur_field} + {rhs})"),
                                    AssignOp::SubAssign => format!("({cur_field} - {rhs})"),
                                    AssignOp::MulAssign => format!("({cur_field} * {rhs})"),
                                    AssignOp::DivAssign => {
                                        out.push((cur_field.clone(), rhs.clone(), guards.clone()));
                                        format!("(Int.tdiv {cur_field} {rhs})")
                                    }
                                };
                                local_env.insert(
                                    var.clone(),
                                    format!("{{ {cur} with {field} := {new_field} }}"),
                                );
                            }
                        }
                        AssignTarget::StructFields(fields) => {
                            for (field_name, local_name) in fields {
                                local_env.insert(
                                    local_name.clone(),
                                    format!("({rhs}).{field_name}"),
                                );
                            }
                        }
                        _ => {}
                    }
                }
                StmtKind::Return { value, guard } => match guard {
                    None => {
                        if let Some(e) = value {
                            self.collect_div_checks(e, guards, &local_env, out);
                        }
                        break;
                    }
                    Some(PostfixGuard::If(cond)) => {
                        self.collect_div_checks(cond, guards, &local_env, out);
                        let g = self.emit_expr(cond, None, &local_env, true);
                        if let Some(e) = value {
                            guards.push(g.clone());
                            self.collect_div_checks(e, guards, &local_env, out);
                            guards.pop();
                        }
                        guards.push(format!("¬({g})"));
                    }
                    Some(PostfixGuard::Unless(cond)) => {
                        self.collect_div_checks(cond, guards, &local_env, out);
                        let g = self.emit_expr(cond, None, &local_env, true);
                        if let Some(e) = value {
                            guards.push(format!("¬({g})"));
                            self.collect_div_checks(e, guards, &local_env, out);
                            guards.pop();
                        }
                        guards.push(g);
                    }
                },
                StmtKind::For { iter, body, .. } => {
                    self.collect_div_checks(iter, guards, &local_env, out);
                    self.collect_div_checks_block(body, guards, &local_env, out);
                }
                _ => {}
            }
        }
        guards.truncate(saved_len);
    }

    fn emit_expr(
        &self,
        expr: &Expr,
        self_replacement: Option<&str>,
        env: &HashMap<String, String>,
        as_prop: bool,
    ) -> String {
        match &expr.kind {
            ExprKind::IntLit(raw) => {
                let cleaned = raw
                    .split('_')
                    .take_while(|part| {
                        part.chars().all(|c| c.is_ascii_hexdigit() || c == 'x' || c == 'X' || c == 'b' || c == 'B')
                    })
                    .collect::<String>();
                if let Some(hex) = cleaned.strip_prefix("0x").or_else(|| cleaned.strip_prefix("0X")) {
                    i128::from_str_radix(hex, 16)
                        .map(|n| n.to_string())
                        .unwrap_or(cleaned)
                } else if let Some(bin) = cleaned.strip_prefix("0b").or_else(|| cleaned.strip_prefix("0B")) {
                    i128::from_str_radix(bin, 2)
                        .map(|n| n.to_string())
                        .unwrap_or(cleaned)
                } else {
                    cleaned
                }
            }
            ExprKind::BoolLit(b) => {
                if as_prop {
                    if *b { "True" } else { "False" }.to_string()
                } else {
                    if *b { "true" } else { "false" }.to_string()
                }
            }
            ExprKind::Ident(name) => {
                if name == "self" {
                    if let Some(rep) = self_replacement {
                        return rep.to_string();
                    }
                }
                if let Some(mapped) = env.get(name) {
                    mapped.clone()
                } else {
                    sanitize_lean_ident(name)
                }
            }
            ExprKind::Path { base, member } => {
                if let ExprKind::Ident(b) = &base.kind {
                    match (b.as_str(), member.as_str()) {
                        ("Int64" | "Int", "MIN") => return "I64_MIN".to_string(),
                        ("Int64" | "Int", "MAX") => return "I64_MAX".to_string(),
                        ("UInt64" | "UInt", "MAX") => return "U64_MAX".to_string(),
                        _ => {}
                    }
                }
                format!("{}.{member}", self.emit_expr(base, self_replacement, env, false))
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if field == "to_int" {
                    return self.emit_expr(base, self_replacement, env, false);
                }
                let b = self.emit_expr(base, self_replacement, env, false);
                format!("({b}).{field}")
            }
            ExprKind::Call { callee, args, .. } => {
                // `old(expr)` evaluates `expr` with original pre-state variable names (empty `env`!)
                if let ExprKind::Ident(name) = &callee.kind {
                    if name == "old" && args.len() == 1 {
                        return self.emit_expr(&args[0].value, self_replacement, &HashMap::new(), as_prop);
                    }
                    let arg_strs: Vec<_> = args
                        .iter()
                        .map(|a| self.emit_expr(&a.value, self_replacement, env, false))
                        .collect();
                    return format!("({name}_vir {})", arg_strs.join(" "));
                }
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "trunc_div" && args.len() == 1 {
                        let l = self.emit_expr(base, self_replacement, env, false);
                        let r = self.emit_expr(&args[0].value, self_replacement, env, false);
                        return format!("(Int.tdiv {l} {r})");
                    }
                }
                "0".to_string()
            }
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Not => {
                    let e = self.emit_expr(inner, self_replacement, env, as_prop);
                    if as_prop {
                        format!("¬({e})")
                    } else {
                        format!("!({e})")
                    }
                }
                UnaryOp::Neg => {
                    let e = self.emit_expr(inner, self_replacement, env, false);
                    format!("(-{e})")
                }
                _ => self.emit_expr(inner, self_replacement, env, as_prop),
            },
            ExprKind::Binary { op, left, right } => {
                if matches!(op, BinOp::In) {
                    return self.emit_in_expr(left, right, self_replacement, env, as_prop);
                }
                let sub_prop = matches!(op, BinOp::And | BinOp::Or | BinOp::Implies) && as_prop;
                let l = self.emit_expr(left, self_replacement, env, sub_prop);
                let r = self.emit_expr(right, self_replacement, env, sub_prop);
                match op {
                    BinOp::Implies => {
                        if as_prop {
                            format!("(({l}) → ({r}))")
                        } else {
                            format!("(!({l}) || ({r}))")
                        }
                    }
                    BinOp::And => {
                        if as_prop {
                            format!("(({l}) ∧ ({r}))")
                        } else {
                            format!("(({l}) && ({r}))")
                        }
                    }
                    BinOp::Or => {
                        if as_prop {
                            format!("(({l}) ∨ ({r}))")
                        } else {
                            format!("(({l}) || ({r}))")
                        }
                    }
                    BinOp::Eq => {
                        if as_prop {
                            format!("({l} = {r})")
                        } else {
                            format!("(decide ({l} = {r}))")
                        }
                    }
                    BinOp::Ne => {
                        if as_prop {
                            format!("({l} ≠ {r})")
                        } else {
                            format!("(decide ({l} ≠ {r}))")
                        }
                    }
                    BinOp::Lt => {
                        if as_prop {
                            format!("({l} < {r})")
                        } else {
                            format!("(decide ({l} < {r}))")
                        }
                    }
                    BinOp::Le => {
                        if as_prop {
                            format!("({l} ≤ {r})")
                        } else {
                            format!("(decide ({l} ≤ {r}))")
                        }
                    }
                    BinOp::Gt => {
                        if as_prop {
                            format!("({l} > {r})")
                        } else {
                            format!("(decide ({l} > {r}))")
                        }
                    }
                    BinOp::Ge => {
                        if as_prop {
                            format!("({l} ≥ {r})")
                        } else {
                            format!("(decide ({l} ≥ {r}))")
                        }
                    }
                    BinOp::Add => format!("({l} + {r})"),
                    BinOp::Sub => format!("({l} - {r})"),
                    BinOp::Mul => format!("({l} * {r})"),
                    BinOp::Div => format!("(Int.tdiv {l} {r})"),
                    BinOp::Rem => format!("(Int.tmod {l} {r})"),
                    _ => format!("({l})"),
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => self.emit_if_chain(
                cond,
                then_branch,
                elsifs,
                else_branch.as_deref(),
                self_replacement,
                env,
                as_prop,
            ),
            ExprKind::Match { scrutinee, arms } => {
                self.emit_match(scrutinee, arms, self_replacement, env, as_prop)
            }
            ExprKind::StructUpdate { base, updates } => {
                let b = self.emit_expr(base, self_replacement, env, false);
                if updates.is_empty() {
                    b
                } else {
                    let fields: Vec<String> = updates
                        .iter()
                        .map(|(fname, fval)| {
                            let v = self.emit_expr(fval, self_replacement, env, false);
                            format!("{fname} := {v}")
                        })
                        .collect();
                    format!("{{ {b} with {} }}", fields.join(", "))
                }
            }
            _ => "0".to_string(),
        }
    }

    fn emit_in_expr(
        &self,
        left: &Expr,
        right: &Expr,
        self_replacement: Option<&str>,
        env: &HashMap<String, String>,
        as_prop: bool,
    ) -> String {
        let l = self.emit_expr(left, self_replacement, env, false);
        let prop = match &right.kind {
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => match (start.as_deref(), end.as_deref()) {
                (Some(s), Some(e)) => {
                    let s_str = self.emit_expr(s, self_replacement, env, false);
                    let e_str = self.emit_expr(e, self_replacement, env, false);
                    if *inclusive {
                        format!("(({s_str} ≤ {l}) ∧ ({l} ≤ {e_str}))")
                    } else {
                        format!("(({s_str} ≤ {l}) ∧ ({l} < {e_str}))")
                    }
                }
                (Some(s), None) => {
                    let s_str = self.emit_expr(s, self_replacement, env, false);
                    format!("({s_str} ≤ {l})")
                }
                (None, Some(e)) => {
                    let e_str = self.emit_expr(e, self_replacement, env, false);
                    if *inclusive {
                        format!("({l} ≤ {e_str})")
                    } else {
                        format!("({l} < {e_str})")
                    }
                }
                (None, None) => "True".to_string(),
            },
            ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) => {
                if elems.is_empty() {
                    "False".to_string()
                } else {
                    let parts: Vec<String> = elems
                        .iter()
                        .map(|el| {
                            let v = self.emit_expr(el, self_replacement, env, false);
                            format!("({l} = {v})")
                        })
                        .collect();
                    format!("({})", parts.join(" ∨ "))
                }
            }
            _ => "False".to_string(),
        };
        if as_prop {
            prop
        } else {
            format!("(decide ({prop}))")
        }
    }

    fn pattern_match_cond(
        &self,
        scrut_var: &str,
        pat: &Pattern,
        self_replacement: Option<&str>,
        env: &HashMap<String, String>,
    ) -> Option<String> {
        match pat {
            Pattern::Literal(lit_expr) => {
                let lit_str = self.emit_expr(lit_expr, self_replacement, env, false);
                Some(format!("({scrut_var} = {lit_str})"))
            }
            Pattern::Range {
                start,
                end,
                inclusive,
            } => {
                let s = self.emit_expr(start, self_replacement, env, false);
                let e = self.emit_expr(end, self_replacement, env, false);
                if *inclusive {
                    Some(format!("(({s} ≤ {scrut_var}) ∧ ({scrut_var} ≤ {e}))"))
                } else {
                    Some(format!("(({s} ≤ {scrut_var}) ∧ ({scrut_var} < {e}))"))
                }
            }
            Pattern::Or(pats) => {
                let mut conds = Vec::with_capacity(pats.len());
                for p in pats {
                    match self.pattern_match_cond(scrut_var, p, self_replacement, env) {
                        Some(c) => conds.push(c),
                        None => return None,
                    }
                }
                if conds.is_empty() {
                    Some("False".to_string())
                } else {
                    Some(format!("({})", conds.join(" ∨ ")))
                }
            }
            Pattern::Wildcard | Pattern::Ident(_) => None,
            _ => None,
        }
    }

    fn emit_match(
        &self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        self_replacement: Option<&str>,
        env: &HashMap<String, String>,
        as_prop: bool,
    ) -> String {
        if arms.is_empty() {
            return if as_prop { "True" } else { "0" }.to_string();
        }
        let scrut_str = self.emit_expr(scrutinee, self_replacement, env, false);
        let is_bare_ident = !scrut_str.is_empty()
            && scrut_str
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_');
        if is_bare_ident {
            self.emit_match_arms(&scrut_str, arms, self_replacement, env, as_prop, false, false)
        } else {
            let idx = self.scrut_counter.get();
            self.scrut_counter.set(idx + 1);
            let scrut_var = format!("__scrut_{idx}");
            let body = self.emit_match_arms(
                &scrut_var,
                arms,
                self_replacement,
                env,
                as_prop,
                false,
                false,
            );
            format!("(let {scrut_var} := {scrut_str}; {body})")
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_match_arms(
        &self,
        scrut_var: &str,
        arms: &[MatchArm],
        self_replacement: Option<&str>,
        env: &HashMap<String, String>,
        as_prop: bool,
        seen_bool_true: bool,
        seen_bool_false: bool,
    ) -> String {
        let Some((first, rest)) = arms.split_first() else {
            return if as_prop { "False" } else { "0" }.to_string();
        };
        match &first.pattern {
            Pattern::Wildcard => self.emit_branch_expr(&first.body, self_replacement, env, as_prop),
            Pattern::Ident(name) => {
                let lname = sanitize_lean_ident(name);
                let mut arm_env = env.clone();
                arm_env.remove(name);
                let body = self.emit_branch_expr(&first.body, self_replacement, &arm_env, as_prop);
                format!("(let {lname} := {scrut_var}; {body})")
            }
            Pattern::Literal(lit_expr) => {
                let is_true = matches!(lit_expr.kind, ExprKind::BoolLit(true));
                let is_false = matches!(lit_expr.kind, ExprKind::BoolLit(false));
                if (is_true && seen_bool_false) || (is_false && seen_bool_true) {
                    return self.emit_branch_expr(&first.body, self_replacement, env, as_prop);
                }
                let lit_str = self.emit_expr(lit_expr, self_replacement, env, false);
                let cond = format!("({scrut_var} = {lit_str})");
                let then_str = self.emit_branch_expr(&first.body, self_replacement, env, as_prop);
                let else_str = self.emit_match_arms(
                    scrut_var,
                    rest,
                    self_replacement,
                    env,
                    as_prop,
                    seen_bool_true || is_true,
                    seen_bool_false || is_false,
                );
                format!("(if {cond} then {then_str} else {else_str})")
            }
            pat @ (Pattern::Or(_) | Pattern::Range { .. }) => {
                let then_str = self.emit_branch_expr(&first.body, self_replacement, env, as_prop);
                if let Some(cond) = self.pattern_match_cond(scrut_var, pat, self_replacement, env) {
                    let else_str = self.emit_match_arms(
                        scrut_var,
                        rest,
                        self_replacement,
                        env,
                        as_prop,
                        seen_bool_true,
                        seen_bool_false,
                    );
                    format!("(if {cond} then {then_str} else {else_str})")
                } else {
                    then_str
                }
            }
            _ => self.emit_branch_expr(&first.body, self_replacement, env, as_prop),
        }
    }

    fn emit_branch_expr(
        &self,
        stmts: &[Stmt],
        self_replacement: Option<&str>,
        env: &HashMap<String, String>,
        as_prop: bool,
    ) -> String {
        let Some((first, rest)) = stmts.split_first() else {
            return if as_prop { "False" } else { "0" }.to_string();
        };
        let is_last = rest.is_empty();
        match &first.kind {
            StmtKind::TypedLet { name, value, .. } => {
                let lname = sanitize_lean_ident(name);
                let v = self.emit_expr(value, self_replacement, env, false);
                let mut next_env = env.clone();
                next_env.remove(name);
                let body = self.emit_branch_expr(rest, self_replacement, &next_env, as_prop);
                format!("(let {lname} := {v}; {body})")
            }
            StmtKind::Assign {
                target:
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(name),
                        ..
                    }),
                op,
                value,
            } => {
                let lname = sanitize_lean_ident(name);
                let rhs = self.emit_expr(value, self_replacement, env, false);
                let cur = env.get(name).cloned().unwrap_or_else(|| lname.clone());
                let new_val = match op {
                    AssignOp::Assign | AssignOp::CoalesceAssign => rhs,
                    AssignOp::AddAssign => format!("({cur} + {rhs})"),
                    AssignOp::SubAssign => format!("({cur} - {rhs})"),
                    AssignOp::MulAssign => format!("({cur} * {rhs})"),
                    AssignOp::DivAssign => format!("(Int.tdiv {cur} {rhs})"),
                };
                let mut next_env = env.clone();
                next_env.remove(name);
                let body = self.emit_branch_expr(rest, self_replacement, &next_env, as_prop);
                format!("(let {lname} := {new_val}; {body})")
            }
            StmtKind::Assign {
                target: AssignTarget::StructFields(fields),
                value,
                ..
            } => {
                let rhs = self.emit_expr(value, self_replacement, env, false);
                let mut next_env = env.clone();
                for (_, local_name) in fields {
                    next_env.remove(local_name);
                }
                let body = self.emit_branch_expr(rest, self_replacement, &next_env, as_prop);
                let is_bare_ident = !rhs.is_empty()
                    && rhs
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_');
                if is_bare_ident || fields.len() <= 1 {
                    let mut full = body;
                    for (field_name, local_name) in fields.iter().rev() {
                        let lname = sanitize_lean_ident(local_name);
                        full = format!("(let {lname} := ({rhs}).{field_name}; {full})");
                    }
                    full
                } else {
                    let idx = self.scrut_counter.get();
                    self.scrut_counter.set(idx + 1);
                    let tmp = format!("__scrut_{idx}");
                    let mut full = body;
                    for (field_name, local_name) in fields.iter().rev() {
                        let lname = sanitize_lean_ident(local_name);
                        full = format!("(let {lname} := ({tmp}).{field_name}; {full})");
                    }
                    format!("(let {tmp} := {rhs}; {full})")
                }
            }
            StmtKind::Return { value, guard } => {
                let ret_val = match value {
                    Some(e) => self.emit_expr(e, self_replacement, env, as_prop),
                    None => if as_prop { "True" } else { "()" }.to_string(),
                };
                match guard {
                    None => ret_val,
                    Some(PostfixGuard::If(cond)) => {
                        let c = self.emit_expr(cond, self_replacement, env, true);
                        let rest_val = self.emit_branch_expr(rest, self_replacement, env, as_prop);
                        format!("(if {c} then {ret_val} else {rest_val})")
                    }
                    Some(PostfixGuard::Unless(cond)) => {
                        let c = self.emit_expr(cond, self_replacement, env, true);
                        let rest_val = self.emit_branch_expr(rest, self_replacement, env, as_prop);
                        format!("(if ¬({c}) then {ret_val} else {rest_val})")
                    }
                }
            }
            StmtKind::Expr(e) if is_last => self.emit_expr(e, self_replacement, env, as_prop),
            _ => self.emit_branch_expr(rest, self_replacement, env, as_prop),
        }
    }

    fn emit_if_chain(
        &self,
        cond: &IfCond,
        then_branch: &[Stmt],
        elsifs: &[(IfCond, Vec<Stmt>)],
        else_branch: Option<&[Stmt]>,
        self_replacement: Option<&str>,
        env: &HashMap<String, String>,
        as_prop: bool,
    ) -> String {
        let c_str = match cond {
            IfCond::Expr(e) => self.emit_expr(e, self_replacement, env, true),
            IfCond::Binding { value, .. } => self.emit_expr(value, self_replacement, env, true),
        };
        let t_str = self.emit_branch_expr(then_branch, self_replacement, env, as_prop);
        let e_str = if let Some(((next_cond, next_then), rest)) = elsifs.split_first() {
            self.emit_if_chain(
                next_cond,
                next_then,
                rest,
                else_branch,
                self_replacement,
                env,
                as_prop,
            )
        } else if let Some(eb) = else_branch {
            self.emit_branch_expr(eb, self_replacement, env, as_prop)
        } else {
            "0".to_string()
        };
        format!("(if {c_str} then {t_str} else {e_str})")
    }
}

fn sanitize_lean_ident(name: &str) -> String {
    let base = name.replace('!', "_mut").replace('?', "_pred");
    match base.as_str() {
        "from" | "to" | "by" | "where" | "with" | "in" | "do" | "let" | "if" | "then" | "else"
        | "match" | "end" | "have" | "show" | "fun" | "def" | "theorem" | "type" | "structure" => {
            format!("dm_{base}")
        }
        _ => base,
    }
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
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

    for chunk in msg.chunks_exact(64) {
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
    fn lean4_proves_valid_contracts_and_safe_div() {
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
            .expect("Lean 4 kernel should mathematically prove all theorems");
        assert!(outcome.lean_checked);
        assert_eq!(outcome.theorems_proved, 5); // 2 ensures max + 1 ensures clamp + 1 div_safe + 1 ensures safe_div
    }

    #[test]
    fn lean4_proves_mvs_financial_conservation() {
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
            .expect("Lean 4 should prove financial conservation without Separation Logic!");
        assert!(outcome.lean_checked);
        assert_eq!(outcome.theorems_proved, 3);
    }

    #[test]
    fn lean4_rejects_unsafe_signed_division_missing_min_overflow_guard() {
        let src = r#"
module UnsafeDiv

type NonZeroI64 = Int64 where self != 0

verified total def bad_div(a: Int64, b: NonZeroI64) -> res: Int64
  a / b
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let err = verify_program(&checked, &VerifyOptions::default())
            .expect_err("Lean 4 MUST reject Int64::MIN / -1 trap!");
        assert!(err[0].message.contains("Lean 4"));
    }

    #[test]
    fn lean4_rejects_false_postcondition() {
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
            .expect_err("Lean 4 MUST reject false postcondition!");
        assert!(err[0].message.contains("Lean 4"));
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
        // specs_hash hashes `&checked.program` only (stable lock semantics)
        assert_eq!(report.specs_hash, main_only_hash);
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
    fn lean4_proves_elsif_chains_and_guarded_div() {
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
            .expect("Lean 4 kernel should prove elsif chains and guarded divisions");
        assert!(outcome.lean_checked);
        assert_eq!(outcome.theorems_proved, 9); // 5 ensures classify + 2 div_safe + 2 ensures guarded_div
    }

    #[test]
    fn lean4_proves_match_literals_wildcard_ident_and_guarded_div() {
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
            .expect("Lean 4 kernel should prove match expressions and guarded divisions");
        assert!(outcome.lean_checked);
        assert!(!outcome.lean_source.contains("sorry"));
        // 5 ensures http_class + 1 div_safe + 2 ensures match_div_wildcard
        // + 1 div_safe + 2 ensures match_div_ident_binding
        // + 3 ensures match_compound_scrutinee + 2 ensures match_bool_exhaustive = 16
        assert_eq!(outcome.theorems_proved, 16);
    }

    #[test]
    fn lean4_proves_match_with_negative_literal_pattern_ast() {
        // Directly construct a `Pattern::Literal(UnaryOp::Neg(1))` arm to verify
        // Lean 4 lowering and division-safety guards for negative literal patterns.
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
            .expect("Lean 4 should prove division safety when `when 0` and `when -1` exclude traps");
        assert!(outcome.lean_checked);
        assert_eq!(outcome.theorems_proved, 3); // 1 div_safe + 2 ensures
    }

    #[test]
    fn lean4_proves_guarded_returns_if_and_unless_with_div_safety() {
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
            .expect("Lean 4 kernel should prove all guarded return contracts and div safety");
        assert!(outcome.lean_checked);
        assert!(!outcome.lean_source.contains("sorry"));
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
    fn lean4_proves_bool_not_and_compound_refinement_edge_cases() {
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
            .expect("Lean 4 should prove Bool, UnaryOp::Not, and compound refinement predicates");
        assert!(outcome.lean_checked);
        assert_eq!(outcome.theorems_proved, 8);
    }

    #[test]
    fn lean4_rejects_unguarded_div_after_wrong_return_guard() {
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
            .expect_err("Lean 4 MUST reject division when early return only guards b == 1!");
        assert!(err[0].message.contains("Lean 4"));
    }

    #[test]
    fn lean4_rejects_unguarded_div_in_match_arm() {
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
            .expect_err("Lean 4 MUST reject division in wildcard arm when 0 is not excluded!");
        assert!(err[0].message.contains("Lean 4"));
    }

    #[test]
    fn lean4_proves_match_or_and_range_patterns_with_div_safety() {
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
            .expect("Lean 4 kernel should prove Pattern::Or and Pattern::Range contracts & div safety");
        assert!(outcome.lean_checked);
        assert!(!outcome.lean_source.contains("sorry"));
        // days_in_month: 3 ensures
        // score_bucket: 4 ensures
        // div_guarded_by_range_pattern: 1 div + 1 ensures = 2
        // div_guarded_by_or_pattern: 1 div + 1 ensures = 2
        assert_eq!(outcome.theorems_proved, 11);
    }

    #[test]
    fn lean4_proves_in_operator_not_in_and_div_guards() {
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
            .expect("Lean 4 kernel should prove `in` / `not in` / `!in` expressions and div guards");
        assert!(outcome.lean_checked);
        assert!(!outcome.lean_source.contains("sorry"));
        // is_digit: 2 ensures
        // is_short_month: 2 ensures
        // not_trapping_div: 1 div + 2 ensures = 3
        // not_in_range_div: 1 div + 1 ensures = 2
        assert_eq!(outcome.theorems_proved, 9);
    }

    #[test]
    fn lean4_proves_struct_update_ternary_chained_cmp_and_inline_where() {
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
            .expect("Lean 4 kernel should prove StructUpdate, ternary, chained comparisons, and inline where");
        assert!(outcome.lean_checked);
        assert!(!outcome.lean_source.contains("sorry"));
        // enable_https: 3 ensures
        // min_ternary: 2 ensures
        // byte_bound: 1 ensures
        // inline_where_fn: 1 ensures
        assert_eq!(outcome.theorems_proved, 7);
    }

    #[test]
    fn lean4_rejects_unguarded_div_after_non_covering_range_pattern() {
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
            .expect_err("Lean 4 MUST reject division in wildcard arm when `when 1..10` does not exclude 0!");
        assert!(err[0].message.contains("Lean 4"));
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
    fn lean4_proves_struct_destructuring_and_audits_spread() {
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
            .expect("Lean 4 kernel should prove struct field destructuring contracts & div safety");
        assert!(outcome.lean_checked);
        assert!(!outcome.lean_source.contains("sorry"));
        // sum_pair: 1 ensures
        // safe_pair_div: 2 div_safe + 2 ensures = 4
        assert_eq!(outcome.theorems_proved, 5);
        assert_eq!(outcome.audit.entries.len(), 1);
        assert_eq!(outcome.audit.entries[0].reason, "hidden in array spread");
    }
}
