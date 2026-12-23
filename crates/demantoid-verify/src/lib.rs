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

impl VerifyOutcome {
    pub fn is_verified(&self) -> bool {
        let Self { lean_checked, .. } = self;
        *lean_checked
    }

    pub fn certificate(&self) -> &str {
        let Self { lean_source, .. } = self;
        lean_source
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
        if let Some(dir) = &opts.emit_lean_dir {
            write_certificate_file(dir, &module, &cert)?;
        }
        return Ok(VerifyOutcome {
            module,
            theorems_generated: 0,
            theorems_proved: 0,
            lean_source: cert,
            lean_checked: false,
            audit,
        });
    }

    if !opts.run_lean {
        for ob in &vir_mod.obligations {
            writeln!(cert, "[PENDING] {} ({}): {}", ob.name, ob.fn_name, ob.goal).unwrap();
        }
        if let Some(dir) = &opts.emit_lean_dir {
            write_certificate_file(dir, &module, &cert)?;
        }
        return Ok(VerifyOutcome {
            module,
            theorems_generated,
            theorems_proved: 0,
            lean_source: cert,
            lean_checked: false,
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
            ObligationKind::Ensures => "postcondition (`ensures`)".to_string(),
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

    if let Some(dir) = &opts.emit_lean_dir {
        write_certificate_file(dir, &module, &cert)?;
    }

    if !failures.is_empty() {
        return Err(failures);
    }

    Ok(VerifyOutcome {
        module,
        theorems_generated,
        theorems_proved: proved,
        lean_source: cert,
        lean_checked: true,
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
        assert!(outcome.is_verified());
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
        assert!(outcome.is_verified());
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
            .expect_err("native verifier MUST reject Int64::MIN / -1 trap!");
        assert!(err[0].message.contains("Demantoid native verifier"));
        assert!(err[0].message.contains("-9223372036854775808"));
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
        assert!(outcome.is_verified());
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
        assert!(outcome.is_verified());
        assert!(!outcome.certificate().contains("sorry"));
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
        assert!(outcome.is_verified());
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
        assert!(outcome.is_verified());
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
            .expect_err("native verifier MUST reject division when early return only guards b == 1!");
        assert!(err[0].message.contains("Demantoid native verifier"));
        assert!(err[0].message.contains("b = 0"));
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
            .expect_err("native verifier MUST reject division in wildcard arm when 0 is not excluded!");
        assert!(err[0].message.contains("Demantoid native verifier"));
        assert!(err[0].message.contains("b = 0"));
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
        assert!(outcome.is_verified());
        assert!(!outcome.certificate().contains("sorry"));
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
        assert!(outcome.is_verified());
        assert!(!outcome.certificate().contains("sorry"));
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
        assert!(outcome.is_verified());
        assert!(!outcome.certificate().contains("sorry"));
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
        assert_eq!(outcome.theorems_proved, 4);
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
        assert_eq!(outcome.theorems_proved, 4);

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
        assert_eq!(outcome.theorems_proved, 6); // 3 div_safe + 3 ensures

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
}
