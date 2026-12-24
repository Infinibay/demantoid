use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::Ty;

use super::const_eval::{parse_raw_int_lit, IntSuffix};
use super::resolve_param_ty;

pub(super) fn record_local_ty(local_types: &mut HashMap<String, Ty>, name: String, ty: Ty) {
    match local_types.get(&name) {
        None => {
            local_types.insert(name, ty);
        }
        Some(prev) if prev == &ty => {}
        Some(_) => {
            // Re-bound or shadowed with a potentially different type: stay conservative.
            local_types.insert(name, Ty::Unknown);
        }
    }
}

pub(super) fn collect_local_bindings_stmts(
    stmts: &[Stmt],
    aliases: &HashMap<String, Ty>,
    shadowed: &mut HashSet<String>,
    local_types: &mut HashMap<String, Ty>,
) {
    for s in stmts {
        match &s.kind {
            StmtKind::TypedLet { name, ty, value } => {
                collect_local_bindings_expr(value, aliases, shadowed, local_types);
                shadowed.insert(name.clone());
                record_local_ty(local_types, name.clone(), resolve_param_ty(ty, aliases));
            }
            StmtKind::Assign { target, value, .. } => {
                collect_local_bindings_expr(value, aliases, shadowed, local_types);
                match target {
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(n),
                        ..
                    }) => {
                        shadowed.insert(n.clone());
                        record_local_ty(local_types, n.clone(), infer_simple_expr_ty(value));
                    }
                    AssignTarget::Expr(lhs) => {
                        collect_local_bindings_expr(lhs, aliases, shadowed, local_types);
                    }
                    AssignTarget::Tuple(names) => {
                        for n in names {
                            if n != "_" {
                                shadowed.insert(n.clone());
                                local_types.insert(n.clone(), Ty::Unknown);
                            }
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            if let ExprKind::Ident(n) = &t.kind {
                                if n != "_" {
                                    shadowed.insert(n.clone());
                                    local_types.insert(n.clone(), Ty::Unknown);
                                }
                            } else {
                                collect_local_bindings_expr(t, aliases, shadowed, local_types);
                            }
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        for (_, binding) in fields {
                            if binding != "_" {
                                shadowed.insert(binding.clone());
                                local_types.insert(binding.clone(), Ty::Unknown);
                            }
                        }
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    collect_local_bindings_expr(v, aliases, shadowed, local_types);
                }
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    collect_local_bindings_expr(e, aliases, shadowed, local_types);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    collect_local_bindings_expr(e, aliases, shadowed, local_types);
                }
            }
            StmtKind::While { cond, body, .. } => {
                collect_local_bindings_expr(cond, aliases, shadowed, local_types);
                collect_local_bindings_stmts(body, aliases, shadowed, local_types);
            }
            StmtKind::Defer(body) => {
                collect_local_bindings_stmts(body, aliases, shadowed, local_types);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                collect_local_bindings_expr(iter, aliases, shadowed, local_types);
                collect_pattern_bindings(pattern, shadowed);
                collect_local_bindings_stmts(body, aliases, shadowed, local_types);
            }
            StmtKind::Expr(e) => {
                collect_local_bindings_expr(e, aliases, shadowed, local_types);
            }
            StmtKind::Proof(_) => {}
        }
    }
}

pub(super) fn collect_local_bindings_expr(
    expr: &Expr,
    aliases: &HashMap<String, Ty>,
    shadowed: &mut HashSet<String>,
    local_types: &mut HashMap<String, Ty>,
) {
    match &expr.kind {
        ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
            collect_local_bindings_expr(inner, aliases, shadowed, local_types);
        }
        ExprKind::Binary { left, right, .. } => {
            collect_local_bindings_expr(left, aliases, shadowed, local_types);
            collect_local_bindings_expr(right, aliases, shadowed, local_types);
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            collect_local_bindings_expr(base, aliases, shadowed, local_types);
        }
        ExprKind::Index { base, index } => {
            collect_local_bindings_expr(base, aliases, shadowed, local_types);
            collect_local_bindings_expr(index, aliases, shadowed, local_types);
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            collect_local_bindings_expr(callee, aliases, shadowed, local_types);
            for a in args {
                collect_local_bindings_expr(&a.value, aliases, shadowed, local_types);
            }
            if let Some(blk) = block {
                collect_local_bindings_stmts(&blk.body, aliases, shadowed, local_types);
            }
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
            for e in es {
                collect_local_bindings_expr(e, aliases, shadowed, local_types);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    collect_local_bindings_expr(e, aliases, shadowed, local_types);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_local_bindings_expr(s, aliases, shadowed, local_types);
            }
            if let Some(e) = end {
                collect_local_bindings_expr(e, aliases, shadowed, local_types);
            }
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            match cond.as_ref() {
                IfCond::Expr(e) => {
                    collect_local_bindings_expr(e, aliases, shadowed, local_types);
                }
                IfCond::Binding { pattern, value } => {
                    collect_local_bindings_expr(value, aliases, shadowed, local_types);
                    collect_pattern_bindings(pattern, shadowed);
                }
            }
            collect_local_bindings_stmts(then_branch, aliases, shadowed, local_types);
            for (c, b) in elsifs {
                match c {
                    IfCond::Expr(e) => {
                        collect_local_bindings_expr(e, aliases, shadowed, local_types);
                    }
                    IfCond::Binding { pattern, value } => {
                        collect_local_bindings_expr(value, aliases, shadowed, local_types);
                        collect_pattern_bindings(pattern, shadowed);
                    }
                }
                collect_local_bindings_stmts(b, aliases, shadowed, local_types);
            }
            if let Some(eb) = else_branch {
                collect_local_bindings_stmts(eb, aliases, shadowed, local_types);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_local_bindings_expr(scrutinee, aliases, shadowed, local_types);
            for arm in arms {
                collect_pattern_bindings(&arm.pattern, shadowed);
                collect_local_bindings_stmts(&arm.body, aliases, shadowed, local_types);
            }
        }
        ExprKind::OrControl { expr: inner, fallback } => {
            collect_local_bindings_expr(inner, aliases, shadowed, local_types);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    collect_local_bindings_expr(e, aliases, shadowed, local_types);
                }
                OrFallback::Block(stmts) => {
                    collect_local_bindings_stmts(stmts, aliases, shadowed, local_types);
                }
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
            }
        }
        ExprKind::Lambda {
            body, block_body, ..
        } => {
            collect_local_bindings_expr(body, aliases, shadowed, local_types);
            if let Some(stmts) = block_body {
                collect_local_bindings_stmts(stmts, aliases, shadowed, local_types);
            }
        }
        ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
            collect_local_bindings_stmts(body, aliases, shadowed, local_types);
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                collect_local_bindings_stmts(&arm.body, aliases, shadowed, local_types);
            }
            collect_local_bindings_stmts(fallback, aliases, shadowed, local_types);
        }
        ExprKind::Forall { domain, body, .. } => {
            collect_local_bindings_expr(domain, aliases, shadowed, local_types);
            collect_local_bindings_expr(body, aliases, shadowed, local_types);
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_local_bindings_expr(base, aliases, shadowed, local_types);
            for (_, v) in updates {
                collect_local_bindings_expr(v, aliases, shadowed, local_types);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                collect_local_bindings_expr(k, aliases, shadowed, local_types);
                collect_local_bindings_expr(v, aliases, shadowed, local_types);
            }
        }
        _ => {}
    }
}

pub(super) fn remove_pattern_types(pat: &Pattern, types: &mut HashMap<String, Ty>) {
    match pat {
        Pattern::Ident(n) if n != "_" => {
            types.remove(n);
        }
        Pattern::Tuple(ps) | Pattern::Or(ps) => {
            for p in ps {
                remove_pattern_types(p, types);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                remove_pattern_types(a, types);
            }
        }
        _ => {}
    }
}

pub(super) fn collect_pattern_bindings(pat: &Pattern, out: &mut HashSet<String>) {
    match pat {
        Pattern::Ident(n) if n != "_" => {
            out.insert(n.clone());
        }
        Pattern::Tuple(ps) | Pattern::Or(ps) => {
            for p in ps {
                collect_pattern_bindings(p, out);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                collect_pattern_bindings(a, out);
            }
        }
        _ => {}
    }
}

pub(super) fn remove_pattern_bindings(pat: &Pattern, env: &mut HashMap<String, Expr>) {
    match pat {
        Pattern::Ident(n) => {
            env.remove(n);
        }
        Pattern::Tuple(ps) | Pattern::Or(ps) => {
            for p in ps {
                remove_pattern_bindings(p, env);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                remove_pattern_bindings(a, env);
            }
        }
        _ => {}
    }
}

pub(super) fn infer_simple_expr_ty(expr: &Expr) -> Ty {
    match &expr.kind {
        ExprKind::IntLit(raw) => match parse_raw_int_lit(raw).map(|c| c.suffix()) {
            Some(IntSuffix::U8) => Ty::UInt8,
            Some(IntSuffix::U16) => Ty::UInt16,
            Some(IntSuffix::U32) => Ty::UInt32,
            Some(IntSuffix::U64) => Ty::UInt64,
            Some(IntSuffix::I8) => Ty::Int8,
            Some(IntSuffix::I16) => Ty::Int16,
            Some(IntSuffix::I32) => Ty::Int32,
            _ => Ty::Int64,
        },
        ExprKind::FloatLit(raw) => {
            if raw.ends_with("_f32") {
                Ty::Float32
            } else {
                Ty::Float64
            }
        }
        ExprKind::BoolLit(_) => Ty::Bool,
        ExprKind::StringLit(_) => Ty::Str,
        ExprKind::InterpolatedString(_) => Ty::String,
        _ => Ty::Unknown,
    }
}

pub(super) fn collect_old_vars(expr: &Expr, out: &mut HashSet<String>) {
    match &expr.kind {
        ExprKind::Call { callee, args, .. } => {
            if matches!(&callee.kind, ExprKind::Ident(n) if n == "old") {
                for a in args {
                    collect_all_idents(&a.value, out);
                }
            } else {
                collect_old_vars(callee, out);
                for a in args {
                    collect_old_vars(&a.value, out);
                }
            }
        }
        ExprKind::Unary { expr, .. } => collect_old_vars(expr, out),
        ExprKind::Binary { left, right, .. } => {
            collect_old_vars(left, out);
            collect_old_vars(right, out);
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            collect_old_vars(base, out);
        }
        ExprKind::Index { base, index } => {
            collect_old_vars(base, out);
            collect_old_vars(index, out);
        }
        ExprKind::Forall { domain, body, .. } => {
            collect_old_vars(domain, out);
            collect_old_vars(body, out);
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
            for e in es {
                collect_old_vars(e, out);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_old_vars(s, out);
            }
            if let Some(e) = end {
                collect_old_vars(e, out);
            }
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_old_vars(base, out);
            for (_, v) in updates {
                collect_old_vars(v, out);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                collect_old_vars(k, out);
                collect_old_vars(v, out);
            }
        }
        ExprKind::Spread(inner) => collect_old_vars(inner, out),
        _ => {}
    }
}

pub(super) fn collect_all_idents(expr: &Expr, out: &mut HashSet<String>) {
    match &expr.kind {
        ExprKind::Ident(n) => {
            out.insert(n.clone());
        }
        ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => collect_all_idents(expr, out),
        ExprKind::Binary { left, right, .. } => {
            collect_all_idents(left, out);
            collect_all_idents(right, out);
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            collect_all_idents(base, out);
        }
        ExprKind::Index { base, index } => {
            collect_all_idents(base, out);
            collect_all_idents(index, out);
        }
        ExprKind::Call { callee, args, .. } => {
            collect_all_idents(callee, out);
            for a in args {
                collect_all_idents(&a.value, out);
            }
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
            for e in es {
                collect_all_idents(e, out);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_all_idents(s, out);
            }
            if let Some(e) = end {
                collect_all_idents(e, out);
            }
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_all_idents(base, out);
            for (_, v) in updates {
                collect_all_idents(v, out);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                collect_all_idents(k, out);
                collect_all_idents(v, out);
            }
        }
        _ => {}
    }
}
