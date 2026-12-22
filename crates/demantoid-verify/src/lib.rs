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
            if let AssignTarget::Expr(lhs) = target {
                collect_trusted_expr(lhs, fn_name, imported_from, entries);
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
                    let pred_lean = self.emit_expr(pred, Some(&lname), &HashMap::new(), false);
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
            match body {
                FnBody::Expr(e) => self.collect_div_checks(e, &mut Vec::new(), &mut div_checks),
                FnBody::Block(stmts) => {
                    for s in stmts {
                        self.collect_div_checks_stmt(s, &mut Vec::new(), &mut div_checks);
                    }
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
            writeln!(out, "  omega").unwrap();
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
            FnBody::Block(stmts) => {
                let mut lets: Vec<(String, String)> = Vec::new();
                let mut ret_expr = "()".to_string();

                for (idx, stmt) in stmts.iter().enumerate() {
                    let is_last = idx + 1 == stmts.len();
                    match &stmt.kind {
                        StmtKind::TypedLet { name, value, .. } => {
                            let v = self.emit_expr(value, None, &post_env, false);
                            lets.push((name.clone(), v));
                        }
                        StmtKind::Assign { target, op, value } => {
                            let rhs = self.emit_expr(value, None, &post_env, false);
                            match target {
                                AssignTarget::Expr(Expr {
                                    kind: ExprKind::Ident(name),
                                    ..
                                }) => {
                                    let new_val = match op {
                                        AssignOp::Assign => rhs,
                                        AssignOp::AddAssign => format!("({name} + {rhs})"),
                                        AssignOp::SubAssign => format!("({name} - {rhs})"),
                                        AssignOp::MulAssign => format!("({name} * {rhs})"),
                                        AssignOp::DivAssign => format!("({name} / {rhs})"),
                                    };
                                    if post_env.contains_key(name) {
                                        post_env.insert(name.clone(), new_val);
                                    } else {
                                        lets.push((name.clone(), new_val));
                                    }
                                }
                                AssignTarget::Expr(Expr {
                                    kind: ExprKind::FieldAccess { base, field, .. },
                                    ..
                                }) => {
                                    if let ExprKind::Ident(var) = &base.kind {
                                        let cur = post_env
                                            .get(var)
                                            .cloned()
                                            .unwrap_or_else(|| var.clone());
                                        let cur_field = format!("({cur}).{field}");
                                        let new_field = match op {
                                            AssignOp::Assign => rhs,
                                            AssignOp::AddAssign => format!("({cur_field} + {rhs})"),
                                            AssignOp::SubAssign => format!("({cur_field} - {rhs})"),
                                            AssignOp::MulAssign => format!("({cur_field} * {rhs})"),
                                            AssignOp::DivAssign => format!("({cur_field} / {rhs})"),
                                        };
                                        post_env.insert(
                                            var.clone(),
                                            format!("{{ {cur} with {field} := {new_field} }}"),
                                        );
                                    }
                                }
                                _ => {}
                            }
                        }
                        StmtKind::Return { value: Some(e), guard: None } => {
                            ret_expr = self.emit_expr(e, None, &post_env, false);
                        }
                        StmtKind::Expr(e) if is_last => {
                            ret_expr = self.emit_expr(e, None, &post_env, false);
                        }
                        _ => {}
                    }
                }

                let mut full = ret_expr;
                for (name, val) in lets.into_iter().rev() {
                    full = format!("let {name} := {val}; {full}");
                }
                (full, post_env)
            }
        }
    }

    fn collect_div_checks(
        &self,
        expr: &Expr,
        guards: &mut Vec<String>,
        out: &mut Vec<(String, String, Vec<String>)>,
    ) {
        match &expr.kind {
            ExprKind::Binary { op, left, right } => {
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    let l = self.emit_expr(left, None, &HashMap::new(), false);
                    let r = self.emit_expr(right, None, &HashMap::new(), false);
                    out.push((l, r, guards.clone()));
                }
                self.collect_div_checks(left, guards, out);
                self.collect_div_checks(right, guards, out);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let mut pushed_negs = 0usize;
                match cond.as_ref() {
                    IfCond::Expr(ce) => {
                        self.collect_div_checks(ce, guards, out);
                        let g = self.emit_expr(ce, None, &HashMap::new(), true);
                        guards.push(g.clone());
                        for s in then_branch {
                            self.collect_div_checks_stmt(s, guards, out);
                        }
                        guards.pop();
                        guards.push(format!("¬({g})"));
                        pushed_negs += 1;
                    }
                    IfCond::Binding { value, .. } => {
                        self.collect_div_checks(value, guards, out);
                        for s in then_branch {
                            self.collect_div_checks_stmt(s, guards, out);
                        }
                    }
                }
                for (ec, eb) in elsifs {
                    match ec {
                        IfCond::Expr(ce) => {
                            self.collect_div_checks(ce, guards, out);
                            let g = self.emit_expr(ce, None, &HashMap::new(), true);
                            guards.push(g.clone());
                            for s in eb {
                                self.collect_div_checks_stmt(s, guards, out);
                            }
                            guards.pop();
                            guards.push(format!("¬({g})"));
                            pushed_negs += 1;
                        }
                        IfCond::Binding { value, .. } => {
                            self.collect_div_checks(value, guards, out);
                            for s in eb {
                                self.collect_div_checks_stmt(s, guards, out);
                            }
                        }
                    }
                }
                if let Some(eb) = else_branch {
                    for s in eb {
                        self.collect_div_checks_stmt(s, guards, out);
                    }
                }
                for _ in 0..pushed_negs {
                    guards.pop();
                }
            }
            ExprKind::Unary { expr: inner, .. } => self.collect_div_checks(inner, guards, out),
            ExprKind::Call { args, .. } => {
                for a in args {
                    self.collect_div_checks(&a.value, guards, out);
                }
            }
            _ => {}
        }
    }

    fn collect_div_checks_stmt(
        &self,
        stmt: &Stmt,
        guards: &mut Vec<String>,
        out: &mut Vec<(String, String, Vec<String>)>,
    ) {
        match &stmt.kind {
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
                self.collect_div_checks(e, guards, out)
            }
            StmtKind::Assign { value, .. } => self.collect_div_checks(value, guards, out),
            StmtKind::Return { value: Some(e), .. } => self.collect_div_checks(e, guards, out),
            _ => {}
        }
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
                let sub_prop = matches!(op, BinOp::And | BinOp::Or | BinOp::Implies) && as_prop;
                let l = self.emit_expr(left, self_replacement, env, sub_prop);
                let r = self.emit_expr(right, self_replacement, env, sub_prop);
                match op {
                    BinOp::Implies => format!("(({l}) → ({r}))"),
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
                    BinOp::Eq => format!("({l} = {r})"),
                    BinOp::Ne => format!("({l} ≠ {r})"),
                    BinOp::Lt => format!("({l} < {r})"),
                    BinOp::Le => format!("({l} ≤ {r})"),
                    BinOp::Gt => format!("({l} > {r})"),
                    BinOp::Ge => format!("({l} ≥ {r})"),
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
            _ => "0".to_string(),
        }
    }

    fn emit_branch_expr(
        &self,
        stmts: &[Stmt],
        self_replacement: Option<&str>,
        env: &HashMap<String, String>,
        as_prop: bool,
    ) -> String {
        let mut lets: Vec<(String, String)> = Vec::new();
        let mut ret_expr = "0".to_string();
        for (idx, stmt) in stmts.iter().enumerate() {
            let is_last = idx + 1 == stmts.len();
            match &stmt.kind {
                StmtKind::TypedLet { name, value, .. } => {
                    let v = self.emit_expr(value, self_replacement, env, false);
                    lets.push((sanitize_lean_ident(name), v));
                }
                StmtKind::Assign {
                    target:
                        AssignTarget::Expr(Expr {
                            kind: ExprKind::Ident(name),
                            ..
                        }),
                    op: AssignOp::Assign,
                    value,
                } => {
                    let v = self.emit_expr(value, self_replacement, env, false);
                    lets.push((sanitize_lean_ident(name), v));
                }
                StmtKind::Return {
                    value: Some(e),
                    guard: None,
                } => {
                    ret_expr = self.emit_expr(e, self_replacement, env, as_prop);
                }
                StmtKind::Expr(e) if is_last => {
                    ret_expr = self.emit_expr(e, self_replacement, env, as_prop);
                }
                _ => {}
            }
        }
        let mut full = ret_expr;
        for (name, val) in lets.into_iter().rev() {
            full = format!("(let {name} := {val}; {full})");
        }
        full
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
}
