use std::collections::BTreeSet;
use std::fmt::Write as _;

use demantoid_ast::*;
use demantoid_typeck::CheckedProgram;

use crate::escape_json;
use crate::specs_hash::compute_specs_hash_checked;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Capability {
    Fs,
    Net,
    Process,
    Env,
    Ffi,
    Unsafe,
    Gpu,
}

impl Capability {
    pub fn as_str(&self) -> &'static str {
        match self {
            Capability::Fs => "Fs",
            Capability::Net => "Net",
            Capability::Process => "Process",
            Capability::Env => "Env",
            Capability::Ffi => "Ffi",
            Capability::Unsafe => "Unsafe",
            Capability::Gpu => "Gpu",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "fs" | "filesystem" => Some(Capability::Fs),
            "net" | "network" => Some(Capability::Net),
            "process" | "proc" => Some(Capability::Process),
            "env" | "os" => Some(Capability::Env),
            "ffi" => Some(Capability::Ffi),
            "unsafe" | "trusted" => Some(Capability::Unsafe),
            "gpu" => Some(Capability::Gpu),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleCapabilities {
    pub module: String,
    pub is_root: bool,
    pub is_stdlib: bool,
    pub capabilities: Vec<Capability>,
}

impl ModuleCapabilities {
    pub fn is_pure(&self) -> bool {
        self.capabilities.is_empty()
    }
}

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
    pub strict_ffi_violations: Vec<AuditEntry>,
    pub module_capabilities: Vec<ModuleCapabilities>,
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
        writeln!(out, "  ],").unwrap();
        writeln!(out, "  \"strict_ffi_violations\": [").unwrap();
        for (i, v) in self.strict_ffi_violations.iter().enumerate() {
            let comma = if i + 1 < self.strict_ffi_violations.len() { "," } else { "" };
            writeln!(
                out,
                "    {{\"kind\": \"{}\", \"name\": \"{}\", \"reason\": \"{}\"}}{}",
                escape_json(&v.kind),
                escape_json(&v.name),
                escape_json(&v.reason),
                comma
            )
            .unwrap();
        }
        writeln!(out, "  ],").unwrap();
        writeln!(out, "  \"module_capabilities\": [").unwrap();
        for (i, mc) in self.module_capabilities.iter().enumerate() {
            let comma = if i + 1 < self.module_capabilities.len() {
                ","
            } else {
                ""
            };
            let caps_json: Vec<String> = mc
                .capabilities
                .iter()
                .map(|c| format!("\"{}\"", c.as_str()))
                .collect();
            writeln!(
                out,
                "    {{\"module\": \"{}\", \"is_root\": {}, \"is_stdlib\": {}, \"pure\": {}, \"capabilities\": [{}]}}{}",
                escape_json(&mc.module),
                mc.is_root,
                mc.is_stdlib,
                mc.is_pure(),
                caps_json.join(", "),
                comma
            )
            .unwrap();
        }
        writeln!(out, "  ]").unwrap();
        writeln!(out, "}}").unwrap();
        out
    }
}

pub fn audit_program(checked: &CheckedProgram) -> AuditReport {
    let module = checked
        .program
        .module
        .clone()
        .unwrap_or_else(|| "Main".to_string());
    let mut entries = Vec::new();
    let mut strict_ffi_violations = Vec::new();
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
            &mut strict_ffi_violations,
            &mut imp_verified,
            &mut imp_total,
        );
    }

    collect_audit_items(
        &checked.program.items,
        None,
        &mut entries,
        &mut strict_ffi_violations,
        &mut verified_fns,
        &mut total_fns,
    );

    let mut module_capabilities = Vec::new();
    module_capabilities.push(analyze_program_capabilities(&checked.program, &module, true));
    for imp in &checked.imported_programs {
        let imp_mod = imp.module.as_deref().unwrap_or("<imported>");
        module_capabilities.push(analyze_program_capabilities(imp, imp_mod, false));
    }

    let specs_hash = compute_specs_hash_checked(checked, &entries);
    AuditReport {
        module,
        verified_fns,
        total_fns,
        entries,
        strict_ffi_violations,
        module_capabilities,
        specs_hash,
    }
}

fn is_stdlib_module_name(name: &str) -> bool {
    name.starts_with("Std") || name == "Prelude"
}

fn analyze_program_capabilities(
    prog: &Program,
    mod_name: &str,
    is_root: bool,
) -> ModuleCapabilities {
    let mut caps = BTreeSet::new();
    collect_directive_capabilities(&prog.directives, &mut caps);
    collect_item_capabilities(&prog.items, &mut caps);
    ModuleCapabilities {
        module: mod_name.to_string(),
        is_root,
        is_stdlib: !is_root && is_stdlib_module_name(mod_name),
        capabilities: caps.into_iter().collect(),
    }
}

fn collect_directive_capabilities(directives: &[Directive], caps: &mut BTreeSet<Capability>) {
    for d in directives {
        if let Directive::Import { path, .. } = d {
            let joined = path.join(".");
            match joined.as_str() {
                "std.io.fs" => {
                    caps.insert(Capability::Fs);
                }
                "std.net"
                | "std.net.dns"
                | "std.net.tls"
                | "std.net.http"
                | "std.net.ws"
                | "std.crypto.tls" => {
                    caps.insert(Capability::Net);
                }
                "std.os.process" => {
                    caps.insert(Capability::Process);
                }
                "std.os" | "std.os.sys" => {
                    caps.insert(Capability::Env);
                }
                "std.os.ffi" => {
                    caps.insert(Capability::Ffi);
                }
                "std.data.sqlite" => {
                    caps.insert(Capability::Fs);
                    caps.insert(Capability::Ffi);
                }
                "std.gpu" | "std.ml" => {
                    caps.insert(Capability::Gpu);
                }
                _ => {}
            }
        }
    }
}

fn collect_item_capabilities(items: &[Item], caps: &mut BTreeSet<Capability>) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                collect_directive_capabilities(&m.directives, caps);
                collect_item_capabilities(&m.items, caps);
            }
            ItemKind::ExternSpec(_) => {
                caps.insert(Capability::Ffi);
            }
            ItemKind::GlobalAsm(_) => {
                caps.insert(Capability::Unsafe);
            }
            ItemKind::Fn(f) => collect_fn_capabilities(f, caps),
            ItemKind::Impl(im) => {
                for m in &im.methods {
                    collect_fn_capabilities(m, caps);
                }
            }
            ItemKind::Extend(ex) => {
                for m in &ex.methods {
                    collect_fn_capabilities(m, caps);
                }
            }
            ItemKind::Trait(tr) => {
                for m in &tr.methods {
                    collect_fn_capabilities(m, caps);
                }
            }
            _ => {}
        }
    }
}

fn collect_fn_capabilities(f: &FnDecl, caps: &mut BTreeSet<Capability>) {
    if f.modifiers.trusted_reason.is_some() {
        caps.insert(Capability::Unsafe);
    }
    if f.modifiers.is_gpu || f.modifiers.is_gpu_kernel {
        caps.insert(Capability::Gpu);
    }
    if let Some(body) = &f.body {
        match body {
            FnBody::Expr(e) => collect_expr_capabilities(e, caps),
            FnBody::Block(stmts) => {
                for s in stmts {
                    collect_stmt_capabilities(s, caps);
                }
            }
        }
    }
}

fn collect_stmt_capabilities(stmt: &Stmt, caps: &mut BTreeSet<Capability>) {
    match &stmt.kind {
        StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
            collect_expr_capabilities(e, caps);
        }
        StmtKind::Assign { target, value, .. } => {
            match target {
                AssignTarget::Expr(lhs) => collect_expr_capabilities(lhs, caps),
                AssignTarget::Multi(ts) => {
                    for t in ts {
                        collect_expr_capabilities(t, caps);
                    }
                }
                AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
            }
            collect_expr_capabilities(value, caps);
        }
        StmtKind::Return { value, guard } => {
            if let Some(v) = value {
                collect_expr_capabilities(v, caps);
            }
            if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                collect_expr_capabilities(c, caps);
            }
        }
        StmtKind::Break { guard } | StmtKind::Next { guard } => {
            if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                collect_expr_capabilities(c, caps);
            }
        }
        StmtKind::While { cond, body, .. } => {
            collect_expr_capabilities(cond, caps);
            for s in body {
                collect_stmt_capabilities(s, caps);
            }
        }
        StmtKind::For { iter, body, .. } => {
            collect_expr_capabilities(iter, caps);
            for s in body {
                collect_stmt_capabilities(s, caps);
            }
        }
        StmtKind::Defer(body) | StmtKind::Proof(body) => {
            for s in body {
                collect_stmt_capabilities(s, caps);
            }
        }
    }
}

fn collect_expr_capabilities(expr: &Expr, caps: &mut BTreeSet<Capability>) {
    match &expr.kind {
        ExprKind::TrustedBlock { body, .. } => {
            caps.insert(Capability::Unsafe);
            for s in body {
                collect_stmt_capabilities(s, caps);
            }
        }
        ExprKind::InlineAsm(asm) => {
            caps.insert(Capability::Unsafe);
            for op in &asm.operands {
                if let AsmOperand::In { expr, .. } = op {
                    collect_expr_capabilities(expr, caps);
                }
            }
        }
        ExprKind::FieldAccess { base, field, .. } => {
            if let ExprKind::Ident(b) = &base.kind {
                match b.as_str() {
                    "File" | "Fs" => {
                        caps.insert(Capability::Fs);
                    }
                    "TcpStream" | "TcpListener" | "UdpSocket" | "Http" => {
                        caps.insert(Capability::Net);
                    }
                    "Command" | "Process" => {
                        caps.insert(Capability::Process);
                    }
                    "Os" | "Env" => {
                        caps.insert(Capability::Env);
                    }
                    "Ffi" => {
                        caps.insert(Capability::Ffi);
                    }
                    "Gpu" | "gpu" => {
                        caps.insert(Capability::Gpu);
                    }
                    _ => {}
                }
            }
            if field == "run_process_sandbox" {
                caps.insert(Capability::Process);
            }
            collect_expr_capabilities(base, caps);
        }
        ExprKind::Call {
            callee, args, block, ..
        } => {
            collect_expr_capabilities(callee, caps);
            for a in args {
                collect_expr_capabilities(&a.value, caps);
            }
            if let Some(b) = block {
                for s in &b.body {
                    collect_stmt_capabilities(s, caps);
                }
            }
        }
        ExprKind::Binary { left, right, .. } => {
            collect_expr_capabilities(left, caps);
            collect_expr_capabilities(right, caps);
        }
        ExprKind::Unary { expr, .. }
        | ExprKind::Spread(expr)
        | ExprKind::Path { base: expr, .. }
        | ExprKind::MethodRef { receiver: expr, .. } => {
            collect_expr_capabilities(expr, caps);
        }
        ExprKind::Index { base, index } => {
            collect_expr_capabilities(base, caps);
            collect_expr_capabilities(index, caps);
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                    collect_expr_capabilities(e, caps);
                }
            }
            for s in then_branch {
                collect_stmt_capabilities(s, caps);
            }
            for (c, b) in elsifs {
                match c {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        collect_expr_capabilities(e, caps);
                    }
                }
                for s in b {
                    collect_stmt_capabilities(s, caps);
                }
            }
            if let Some(eb) = else_branch {
                for s in eb {
                    collect_stmt_capabilities(s, caps);
                }
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_expr_capabilities(scrutinee, caps);
            for arm in arms {
                for s in &arm.body {
                    collect_stmt_capabilities(s, caps);
                }
            }
        }
        ExprKind::OrControl { expr, fallback } => {
            collect_expr_capabilities(expr, caps);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    collect_expr_capabilities(e, caps);
                }
                OrFallback::Block(stmts) => {
                    for s in stmts {
                        collect_stmt_capabilities(s, caps);
                    }
                }
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
            }
        }
        ExprKind::Lambda {
            body, block_body, ..
        } => {
            collect_expr_capabilities(body, caps);
            if let Some(stmts) = block_body {
                for s in stmts {
                    collect_stmt_capabilities(s, caps);
                }
            }
        }
        ExprKind::SaturatingBlock { body } | ExprKind::FastMathBlock { body } => {
            for s in body {
                collect_stmt_capabilities(s, caps);
            }
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for a in arms {
                for s in &a.body {
                    collect_stmt_capabilities(s, caps);
                }
            }
            for s in fallback {
                collect_stmt_capabilities(s, caps);
            }
        }
        ExprKind::DispatchGpu { arms, fallback } => {
            caps.insert(Capability::Gpu);
            for a in arms {
                for s in &a.body {
                    collect_stmt_capabilities(s, caps);
                }
            }
            for s in fallback {
                collect_stmt_capabilities(s, caps);
            }
        }
        ExprKind::Tuple(es) | ExprKind::ArrayLit(es) | ExprKind::Yield(es) => {
            for e in es {
                collect_expr_capabilities(e, caps);
            }
        }
        ExprKind::MapLit(pairs) => {
            for (k, v) in pairs {
                collect_expr_capabilities(k, caps);
                collect_expr_capabilities(v, caps);
            }
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_expr_capabilities(base, caps);
            for (_, v) in updates {
                collect_expr_capabilities(v, caps);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    collect_expr_capabilities(e, caps);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_expr_capabilities(s, caps);
            }
            if let Some(e) = end {
                collect_expr_capabilities(e, caps);
            }
        }
        ExprKind::Forall { domain, body, .. } => {
            collect_expr_capabilities(domain, caps);
            collect_expr_capabilities(body, caps);
        }
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::BoolLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::StringLit(_)
        | ExprKind::Symbol(_)
        | ExprKind::Nil
        | ExprKind::Ident(_)
        | ExprKind::FieldRef(_) => {}
    }
}

fn type_expr_has_raw_ptr(ty: &TypeExpr) -> bool {
    match &ty.kind {
        TypeKind::Named { path, args } => {
            if path
                .last()
                .is_some_and(|n| matches!(n.as_str(), "RawPtr" | "Ptr"))
            {
                return true;
            }
            args.iter().any(|a| match a {
                TypeArg::Type(t) => type_expr_has_raw_ptr(t),
                TypeArg::ConstExpr(_) => false,
            })
        }
        TypeKind::Optional(inner)
        | TypeKind::Indirect(inner)
        | TypeKind::Any(inner)
        | TypeKind::Mut(inner) => {
            type_expr_has_raw_ptr(inner)
        }
        TypeKind::Tuple(elems) | TypeKind::Sum(elems) => elems.iter().any(type_expr_has_raw_ptr),
        TypeKind::Fn { params, ret } => {
            params.iter().any(type_expr_has_raw_ptr) || type_expr_has_raw_ptr(ret)
        }
    }
}

fn check_strict_ffi_fn(
    f: &FnDecl,
    owner: Option<&str>,
    imported_from: Option<&str>,
    violations: &mut Vec<AuditEntry>,
) {
    if !f.modifiers.is_pub || f.modifiers.trusted_reason.is_some() {
        return;
    }
    let has_raw_ptr = f.params.iter().any(|p| match p {
        Param::Regular { ty, .. } => type_expr_has_raw_ptr(ty),
        Param::Uses { .. } => false,
    }) || f.ret.as_ref().is_some_and(|r| type_expr_has_raw_ptr(&r.ty));
    if has_raw_ptr {
        let base_name = match owner {
            Some(o) => format!("{o}::{}", f.name),
            None => f.name.clone(),
        };
        let import_note = match imported_from {
            Some(m) => format!(" [imported from `{m}`]"),
            None => String::new(),
        };
        violations.push(AuditEntry {
            kind: "strict_ffi_raw_ptr_pub".to_string(),
            name: base_name,
            reason: format!(
                "public non-`trusted` function exposes `RawPtr` in its signature (mark `pub trusted def` or wrap in a safe RAII handle){import_note}"
            ),
            span: f.span,
        });
    }
}

fn collect_audit_items(
    items: &[Item],
    imported_from: Option<&str>,
    entries: &mut Vec<AuditEntry>,
    strict_ffi_violations: &mut Vec<AuditEntry>,
    verified_fns: &mut usize,
    total_fns: &mut usize,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                collect_audit_items(
                    &m.items,
                    imported_from,
                    entries,
                    strict_ffi_violations,
                    verified_fns,
                    total_fns,
                );
            }
            ItemKind::ExternSpec(es) => {
                let kind = match es.sandbox {
                    ExternSandbox::None => "extern_spec",
                    ExternSandbox::Wasm | ExternSandbox::Process => "extern_spec_sandboxed",
                };
                let alloc_note = match &es.allocator {
                    ExternAllocator::None => String::new(),
                    ExternAllocator::Libc => ", allocator: :libc".to_string(),
                    ExternAllocator::Dme => ", allocator: :dme".to_string(),
                    ExternAllocator::Custom { free_sym: Some(sym) } => {
                        format!(", allocator: :custom(free: `{sym}`)")
                    }
                    ExternAllocator::Custom { free_sym: None } => {
                        ", allocator: :custom".to_string()
                    }
                };
                let sandbox_note = match es.sandbox {
                    ExternSandbox::None => String::new(),
                    ExternSandbox::Wasm => ", sandbox: :wasm".to_string(),
                    ExternSandbox::Process => ", sandbox: :process".to_string(),
                };
                for m in &es.methods {
                    let alias_note = match &m.extern_alias {
                        Some(c_sym) => format!(" (alias `{c_sym}`)"),
                        None => String::new(),
                    };
                    let link_note = match &es.link_lib {
                        Some(lib) => format!(", link: -l{lib}"),
                        None => String::new(),
                    };
                    let safe_note = if m.modifiers.is_safe {
                        ", safe"
                    } else {
                        ""
                    };
                    let import_note = match imported_from {
                        Some(mod_name) => format!(" [imported from `{mod_name}`]"),
                        None => String::new(),
                    };
                    entries.push(AuditEntry {
                        kind: kind.to_string(),
                        name: format!("{}::{}", es.lib_name, m.name),
                        reason: format!(
                            "external C/FFI contract from `{}`{alias_note}{link_note}{alloc_note}{sandbox_note}{safe_note}{import_note}",
                            es.lib_name
                        ),
                        span: m.span,
                    });
                }
            }
            ItemKind::Fn(f) => {
                check_strict_ffi_fn(f, None, imported_from, strict_ffi_violations);
                collect_audit_fn(f, None, imported_from, entries, verified_fns, total_fns);
            }
            ItemKind::Impl(im) => {
                let target = match &im.target_ty.kind {
                    TypeKind::Named { path, .. } => path.join("::"),
                    other => format!("{other:?}"),
                };
                for m in &im.methods {
                    check_strict_ffi_fn(m, Some(&target), imported_from, strict_ffi_violations);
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
                    check_strict_ffi_fn(m, Some(&target), imported_from, strict_ffi_violations);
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
            ItemKind::GlobalAsm(ga) => {
                entries.push(AuditEntry {
                    kind: "global_asm".to_string(),
                    name: imported_from
                        .map(|m| format!("{m}::global_asm"))
                        .unwrap_or_else(|| "global_asm".to_string()),
                    reason: ga
                        .reason
                        .clone()
                        .unwrap_or_else(|| "module-level assembly".to_string()),
                    span: item.span,
                });
            }
            ItemKind::Enum(_) | ItemKind::Factory(_) | ItemKind::Static(_) => {}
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

pub(crate) fn collect_trusted_stmt(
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

pub(crate) fn collect_trusted_expr(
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
        ExprKind::InlineAsm(asm) => {
            for op in &asm.operands {
                if let AsmOperand::In { expr, .. } = op {
                    collect_trusted_expr(expr, fn_name, imported_from, in_trusted, entries);
                }
            }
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
