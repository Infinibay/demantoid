use std::fmt::Write as _;

use demantoid_ast::*;
use demantoid_typeck::CheckedProgram;

use crate::audit::{collect_trusted_expr, collect_trusted_stmt, AuditEntry};
use crate::sha256_hex;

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
                    "extern_spec {prefix}{} link={:?} allocator={:?} sandbox={:?}",
                    es.lib_name, es.link_lib, es.allocator, es.sandbox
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
            ItemKind::Factory(_) | ItemKind::Static(_) | ItemKind::GlobalAsm(_) => {}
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
                ffi_ownership,
                name,
                ty,
                default,
                ..
            } => {
                if let Some(own) = ffi_ownership {
                    write!(out, "{own:?} ").unwrap();
                }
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
        if let Some(own) = &r.ffi_ownership {
            write!(out, "{own:?} ").unwrap();
        }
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
        TypeKind::Indirect(inner) => {
            write!(out, "indirect ").unwrap();
            write_canonical_type(inner, out);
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
        ExprKind::InlineAsm(asm) => {
            write!(out, "asm({:?})", asm.template).unwrap();
        }
        ExprKind::MethodRef { receiver, method } => {
            write_canonical_expr(receiver, out);
            write!(out, "#{method}").unwrap();
        }
    }
}
