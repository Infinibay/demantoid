use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::Ty;

use super::facts::eval_const_i128;

pub(super) fn expr_root_ident(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Ident(n) => Some(n.as_str()),
        // C7: `@field` aliases `self` (NOT a separate variable named `field`)!
        ExprKind::FieldRef(_) => Some("self"),
        ExprKind::Unary {
            op: UnaryOp::Mut | UnaryOp::Take,
            expr,
        } => expr_root_ident(expr),
        ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => expr_root_ident(base),
        _ => None,
    }
}

pub(super) fn expr_mentions_ident(expr: &Expr, name: &str) -> bool {
    match &expr.kind {
        ExprKind::Ident(n) => n == name,
        ExprKind::Unary { expr, .. } => expr_mentions_ident(expr, name),
        ExprKind::Binary { left, right, .. } => {
            expr_mentions_ident(left, name) || expr_mentions_ident(right, name)
        }
        ExprKind::Index { base, index } => {
            expr_mentions_ident(base, name) || expr_mentions_ident(index, name)
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            expr_mentions_ident(base, name)
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            expr_mentions_ident(callee, name)
                || args.iter().any(|a| expr_mentions_ident(&a.value, name))
                || block
                    .as_ref()
                    .is_some_and(|b| b.body.iter().any(|s| stmt_mentions_ident(s, name)))
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
            es.iter().any(|e| expr_mentions_ident(e, name))
        }
        ExprKind::InterpolatedString(parts) => parts.iter().any(|p| match p {
            StringPart::Expr(e) => expr_mentions_ident(e, name),
            StringPart::Literal(_) => false,
        }),
        ExprKind::Range { start, end, .. } => {
            start.as_deref().is_some_and(|e| expr_mentions_ident(e, name))
                || end.as_deref().is_some_and(|e| expr_mentions_ident(e, name))
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let c_hit = match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => expr_mentions_ident(e, name),
            };
            c_hit
                || then_branch.iter().any(|s| stmt_mentions_ident(s, name))
                || elsifs.iter().any(|(c, b)| {
                    (match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            expr_mentions_ident(e, name)
                        }
                    }) || b.iter().any(|s| stmt_mentions_ident(s, name))
                })
                || else_branch
                    .as_deref()
                    .is_some_and(|b| b.iter().any(|s| stmt_mentions_ident(s, name)))
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_mentions_ident(scrutinee, name)
                || arms.iter().any(|a| {
                    pattern_mentions_ident(&a.pattern, name)
                        || (!pattern_binds_ident(&a.pattern, name)
                            && a.body.iter().any(|s| stmt_mentions_ident(s, name)))
                })
        }
        ExprKind::OrControl { expr, fallback } => {
            expr_mentions_ident(expr, name)
                || match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                        expr_mentions_ident(e, name)
                    }
                    OrFallback::Block(stmts) => stmts.iter().any(|s| stmt_mentions_ident(s, name)),
                    _ => false,
                }
        }
        ExprKind::Lambda {
            params,
            body,
            block_body,
            ..
        } => {
            !params.iter().any(|p| p == name)
                && (expr_mentions_ident(body, name)
                    || block_body
                        .as_ref()
                        .is_some_and(|stmts| stmts.iter().any(|s| stmt_mentions_ident(s, name))))
        }
        ExprKind::TrustedBlock { body, .. }
        | ExprKind::SaturatingBlock { body }
        | ExprKind::FastMathBlock { body } => {
            body.iter().any(|s| stmt_mentions_ident(s, name))
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            arms.iter()
                .any(|a| a.body.iter().any(|s| stmt_mentions_ident(s, name)))
                || fallback.iter().any(|s| stmt_mentions_ident(s, name))
        }
        ExprKind::DispatchGpu { arms, fallback } => {
            arms.iter()
                .any(|a| a.body.iter().any(|s| stmt_mentions_ident(s, name)))
                || fallback.iter().any(|s| stmt_mentions_ident(s, name))
        }
        ExprKind::Forall { var, domain, body } => {
            expr_mentions_ident(domain, name) || (var != name && expr_mentions_ident(body, name))
        }
        ExprKind::StructUpdate { base, updates } => {
            expr_mentions_ident(base, name)
                || updates.iter().any(|(_, v)| expr_mentions_ident(v, name))
        }
        ExprKind::MapLit(entries) => entries
            .iter()
            .any(|(k, v)| expr_mentions_ident(k, name) || expr_mentions_ident(v, name)),
        ExprKind::Yield(args) => args.iter().any(|a| expr_mentions_ident(a, name)),
        ExprKind::Spread(inner) => expr_mentions_ident(inner, name),
        _ => false,
    }
}

pub(super) fn pattern_binds_ident(pat: &Pattern, name: &str) -> bool {
    match pat {
        Pattern::Ident(n) => n == name,
        Pattern::Tuple(ps) | Pattern::Or(ps) => ps.iter().any(|p| pattern_binds_ident(p, name)),
        Pattern::Variant { args, .. } => args.iter().any(|a| pattern_binds_ident(a, name)),
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => false,
    }
}

pub(super) fn pattern_mentions_ident(pat: &Pattern, name: &str) -> bool {
    match pat {
        Pattern::Literal(e) => expr_mentions_ident(e, name),
        Pattern::Range { start, end, .. } => {
            expr_mentions_ident(start, name) || expr_mentions_ident(end, name)
        }
        Pattern::Or(ps) | Pattern::Tuple(ps) => ps.iter().any(|p| pattern_mentions_ident(p, name)),
        Pattern::Variant { args, .. } => args.iter().any(|a| pattern_mentions_ident(a, name)),
        Pattern::Wildcard | Pattern::Ident(_) => false,
    }
}

pub(super) fn collect_pattern_bound_vars(pat: &Pattern, out: &mut HashSet<String>) {
    match pat {
        Pattern::Ident(n) if n != "_" => {
            out.insert(n.clone());
        }
        Pattern::Tuple(ps) | Pattern::Or(ps) => {
            for p in ps {
                collect_pattern_bound_vars(p, out);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                collect_pattern_bound_vars(a, out);
            }
        }
        _ => {}
    }
}

pub(super) fn stmt_mentions_ident(stmt: &Stmt, name: &str) -> bool {
    match &stmt.kind {
        StmtKind::Expr(e) => expr_mentions_ident(e, name),
        StmtKind::TypedLet { value, .. } => expr_mentions_ident(value, name),
        StmtKind::Assign { target, value, .. } => {
            expr_mentions_ident(value, name)
                || match target {
                    AssignTarget::Expr(lhs) => expr_mentions_ident(lhs, name),
                    AssignTarget::Multi(targets) => {
                        targets.iter().any(|t| expr_mentions_ident(t, name))
                    }
                    AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => false,
                }
        }
        StmtKind::Return { value, guard } => {
            value.as_ref().is_some_and(|v| expr_mentions_ident(v, name))
                || guard.as_ref().is_some_and(|g| match g {
                    PostfixGuard::If(e) | PostfixGuard::Unless(e) => expr_mentions_ident(e, name),
                })
        }
        StmtKind::Break { guard } | StmtKind::Next { guard } => {
            guard.as_ref().is_some_and(|g| match g {
                PostfixGuard::If(e) | PostfixGuard::Unless(e) => expr_mentions_ident(e, name),
            })
        }
        StmtKind::While { cond, body, .. } => {
            expr_mentions_ident(cond, name) || body.iter().any(|s| stmt_mentions_ident(s, name))
        }
        StmtKind::For {
            pattern,
            iter,
            body,
        } => {
            expr_mentions_ident(iter, name)
                || pattern_mentions_ident(pattern, name)
                || (!pattern_binds_ident(pattern, name)
                    && body.iter().any(|s| stmt_mentions_ident(s, name)))
        }
        StmtKind::Defer(body) | StmtKind::Proof(body) => {
            body.iter().any(|s| stmt_mentions_ident(s, name))
        }
    }
}

pub(super) fn is_int_lit_one(expr: &Expr) -> bool {
    if let ExprKind::IntLit(raw) = &expr.kind {
        let num_part = raw.split('_').next().unwrap_or("");
        num_part == "1" || num_part == "0x1" || num_part == "0b1"
    } else {
        false
    }
}

pub(super) fn is_unit_increment(stmt: &Stmt, idx_var: &str) -> bool {
    match &stmt.kind {
        StmtKind::Assign {
            target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
            op: AssignOp::AddAssign,
            value,
        } => n == idx_var && is_int_lit_one(value),
        StmtKind::Assign {
            target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
            op: AssignOp::Assign,
            value:
                Expr {
                    kind:
                        ExprKind::Binary {
                            op: BinOp::Add,
                            left,
                            right,
                        },
                    ..
                },
        } => {
            n == idx_var
                && ((matches!(&left.kind, ExprKind::Ident(l) if l == idx_var) && is_int_lit_one(right))
                    || (matches!(&right.kind, ExprKind::Ident(r) if r == idx_var)
                        && is_int_lit_one(left)))
        }
        _ => false,
    }
}

pub(super) fn extract_const_pos_inc(
    stmt: &Stmt,
    const_vals: &HashMap<String, i128>,
) -> Option<(String, i128)> {
    match &stmt.kind {
        StmtKind::Assign {
            target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
            op: AssignOp::AddAssign,
            value,
        } => {
            let k = eval_const_i128(value, const_vals)?;
            (1..=1024).contains(&k).then(|| (n.clone(), k))
        }
        StmtKind::Assign {
            target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
            op: AssignOp::Assign,
            value:
                Expr {
                    kind:
                        ExprKind::Binary {
                            op: BinOp::Add,
                            left,
                            right,
                        },
                    ..
                },
        } => {
            if matches!(&left.kind, ExprKind::Ident(l) if l == n) {
                let k = eval_const_i128(right, const_vals)?;
                (1..=1024).contains(&k).then(|| (n.clone(), k))
            } else if matches!(&right.kind, ExprKind::Ident(r) if r == n) {
                let k = eval_const_i128(left, const_vals)?;
                (1..=1024).contains(&k).then(|| (n.clone(), k))
            } else {
                None
            }
        }
        _ => None,
    }
}

pub(super) fn extract_var_plus_const(
    expr: &Expr,
    var: &str,
    const_vals: &HashMap<String, i128>,
) -> Option<i128> {
    if let ExprKind::Binary {
        op: BinOp::Add,
        left,
        right,
    } = &expr.kind
    {
        if matches!(&left.kind, ExprKind::Ident(n) if n == var) {
            return eval_const_i128(right, const_vals);
        }
        if matches!(&right.kind, ExprKind::Ident(n) if n == var) {
            return eval_const_i128(left, const_vals);
        }
    }
    None
}

pub(super) fn collect_const_pos_inc_vars(
    stmts: &[Stmt],
    const_vals: &HashMap<String, i128>,
    out: &mut Vec<String>,
) {
    for stmt in stmts {
        if let Some((var, _)) = extract_const_pos_inc(stmt, const_vals) {
            out.push(var);
            continue;
        }
        if let StmtKind::Expr(e) = &stmt.kind {
            match &e.kind {
                ExprKind::If {
                    then_branch,
                    elsifs,
                    else_branch,
                    ..
                } => {
                    collect_const_pos_inc_vars(then_branch, const_vals, out);
                    for (_, b) in elsifs {
                        collect_const_pos_inc_vars(b, const_vals, out);
                    }
                    if let Some(eb) = else_branch {
                        collect_const_pos_inc_vars(eb, const_vals, out);
                    }
                }
                ExprKind::Match { arms, .. } => {
                    for a in arms {
                        collect_const_pos_inc_vars(&a.body, const_vals, out);
                    }
                }
                _ => {}
            }
        }
    }
}

pub(super) fn max_var_inc_delta_in_stmts(
    stmts: &[Stmt],
    var: &str,
    const_vals: &HashMap<String, i128>,
) -> Option<i128> {
    let mut total: i128 = 0;
    for stmt in stmts {
        if let Some((v, k)) = extract_const_pos_inc(stmt, const_vals) {
            if v == var {
                total = total.checked_add(k)?;
                continue;
            }
        }
        if let StmtKind::Expr(Expr {
            kind:
                ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                },
            ..
        }) = &stmt.kind
        {
            let mut cmods = HashSet::new();
            match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                    collect_modified_vars_expr(e, &mut cmods);
                }
            }
            if cmods.contains(var) {
                return None;
            }
            let mut max_b = max_var_inc_delta_in_stmts(then_branch, var, const_vals)?;
            for (c, b) in elsifs {
                let mut emods = HashSet::new();
                match c {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        collect_modified_vars_expr(e, &mut emods);
                    }
                }
                if emods.contains(var) {
                    return None;
                }
                max_b = max_b.max(max_var_inc_delta_in_stmts(b, var, const_vals)?);
            }
            if let Some(eb) = else_branch {
                max_b = max_b.max(max_var_inc_delta_in_stmts(eb, var, const_vals)?);
            }
            total = total.checked_add(max_b)?;
            continue;
        }
        let mut smods = HashSet::new();
        collect_modified_vars(std::slice::from_ref(stmt), &mut smods);
        if smods.contains(var) {
            return None;
        }
    }
    Some(total)
}

pub(super) fn stmt_block_always_diverges(stmts: &[Stmt]) -> bool {
    stmts.last().is_some_and(|s| {
        matches!(
            s.kind,
            StmtKind::Return { guard: None, .. }
                | StmtKind::Break { guard: None }
                | StmtKind::Next { guard: None }
        )
    })
}

pub(super) fn is_safe_non_capturing_container_mut_method(bty: &Ty, field: &str) -> bool {
    matches!(bty.base_ty(), Ty::Array(_) | Ty::String | Ty::Bytes)
        && matches!(
            field,
            "push!"
                | "pop!"
                | "clear!"
                | "reserve!"
                | "shrink_to_fit!"
                | "truncate!"
                | "swap!"
                | "reverse!"
                | "sort!"
                | "extend_bytes!"
                | "push_byte!"
                | "push_str!"
                | "push_char!"
        )
}

pub(super) fn expr_mentions_self(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::FieldRef(_) => true,
        ExprKind::Ident(n) => n == "self",
        ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => expr_mentions_self(expr),
        ExprKind::Binary { left, right, .. } => {
            expr_mentions_self(left) || expr_mentions_self(right)
        }
        ExprKind::Index { base, index } => expr_mentions_self(base) || expr_mentions_self(index),
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            expr_mentions_self(base)
        }
        ExprKind::Tuple(es) | ExprKind::ArrayLit(es) | ExprKind::Yield(es) => {
            es.iter().any(expr_mentions_self)
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            expr_mentions_self(callee)
                || args.iter().any(|a| expr_mentions_self(&a.value))
                || block
                    .as_ref()
                    .is_some_and(|b| b.body.iter().any(stmt_mentions_self))
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let cond_has = match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => expr_mentions_self(e),
            };
            cond_has
                || then_branch.iter().any(stmt_mentions_self)
                || elsifs.iter().any(|(c, b)| {
                    let ch = match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            expr_mentions_self(e)
                        }
                    };
                    ch || b.iter().any(stmt_mentions_self)
                })
                || else_branch
                    .as_deref()
                    .is_some_and(|b| b.iter().any(stmt_mentions_self))
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_mentions_self(scrutinee)
                || arms.iter().any(|a| a.body.iter().any(stmt_mentions_self))
        }
        ExprKind::Lambda {
            body, block_body, ..
        } => {
            expr_mentions_self(body)
                || block_body
                    .as_deref()
                    .is_some_and(|ss| ss.iter().any(stmt_mentions_self))
        }
        ExprKind::MethodRef { receiver, .. } => expr_mentions_self(receiver),
        ExprKind::StructUpdate { base, updates } => {
            expr_mentions_self(base) || updates.iter().any(|(_, v)| expr_mentions_self(v))
        }
        ExprKind::MapLit(entries) => entries
            .iter()
            .any(|(k, v)| expr_mentions_self(k) || expr_mentions_self(v)),
        ExprKind::InterpolatedString(parts) => parts.iter().any(|p| match p {
            StringPart::Expr(e) => expr_mentions_self(e),
            _ => false,
        }),
        ExprKind::TrustedBlock { body, .. }
        | ExprKind::SaturatingBlock { body }
        | ExprKind::FastMathBlock { body } => body.iter().any(stmt_mentions_self),
        ExprKind::OrControl { expr, fallback } => {
            expr_mentions_self(expr)
                || match fallback {
                    OrFallback::Expr(e) | OrFallback::Return(Some(e)) => expr_mentions_self(e),
                    OrFallback::Block(ss) => ss.iter().any(stmt_mentions_self),
                    _ => false,
                }
        }
        _ => false,
    }
}

pub(super) fn stmt_mentions_self(stmt: &Stmt) -> bool {
    match &stmt.kind {
        StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => expr_mentions_self(e),
        StmtKind::Assign { target, value, .. } => {
            expr_mentions_self(value)
                || match target {
                    AssignTarget::Expr(lhs) => expr_mentions_self(lhs),
                    AssignTarget::Multi(ts) => ts.iter().any(expr_mentions_self),
                    AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => false,
                }
        }
        StmtKind::Return { value, guard } => {
            value.as_ref().is_some_and(expr_mentions_self)
                || guard.as_ref().is_some_and(|g| match g {
                    PostfixGuard::If(e) | PostfixGuard::Unless(e) => expr_mentions_self(e),
                })
        }
        StmtKind::Break { guard } | StmtKind::Next { guard } => {
            guard.as_ref().is_some_and(|g| match g {
                PostfixGuard::If(e) | PostfixGuard::Unless(e) => expr_mentions_self(e),
            })
        }
        StmtKind::While { cond, body, .. } => {
            expr_mentions_self(cond) || body.iter().any(stmt_mentions_self)
        }
        StmtKind::For { iter, body, .. } => {
            expr_mentions_self(iter) || body.iter().any(stmt_mentions_self)
        }
        StmtKind::Defer(body) | StmtKind::Proof(body) => body.iter().any(stmt_mentions_self),
    }
}

pub(super) fn collect_modified_vars(stmts: &[Stmt], out: &mut HashSet<String>) {
    for s in stmts {
        match &s.kind {
            StmtKind::TypedLet { name, value, .. } => {
                out.insert(name.clone());
                collect_modified_vars_expr(value, out);
            }
            StmtKind::Assign { target, value, .. } => {
                collect_modified_vars_expr(value, out);
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let Some(root) = expr_root_ident(lhs) {
                            out.insert(root.to_string());
                        }
                        collect_modified_vars_expr(lhs, out);
                    }
                    AssignTarget::Tuple(names) => {
                        for n in names {
                            out.insert(n.clone());
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            if let Some(root) = expr_root_ident(t) {
                                if root != "_" {
                                    out.insert(root.to_string());
                                }
                            }
                            collect_modified_vars_expr(t, out);
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        for (_, binding) in fields {
                            if binding != "_" {
                                out.insert(binding.clone());
                            }
                        }
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    collect_modified_vars_expr(v, out);
                }
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    collect_modified_vars_expr(e, out);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    collect_modified_vars_expr(e, out);
                }
            }
            StmtKind::While { cond, body, .. } => {
                collect_modified_vars_expr(cond, out);
                collect_modified_vars(body, out);
            }
            StmtKind::Defer(body) => {
                collect_modified_vars(body, out);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                collect_modified_vars_expr(iter, out);
                collect_pattern_bound_vars(pattern, out);
                collect_modified_vars(body, out);
            }
            StmtKind::Expr(e) => collect_modified_vars_expr(e, out),
            StmtKind::Proof(_) => {}
        }
    }
}

pub(super) fn collect_modified_vars_expr(expr: &Expr, out: &mut HashSet<String>) {
    match &expr.kind {
        ExprKind::Unary { op, expr: inner } => {
            if matches!(op, UnaryOp::Mut) {
                if let Some(root) = expr_root_ident(inner) {
                    out.insert(root.to_string());
                }
            }
            collect_modified_vars_expr(inner, out);
        }
        ExprKind::Binary { op, left, right } => {
            if *op == BinOp::Shl {
                if let Some(root) = expr_root_ident(left) {
                    out.insert(root.to_string());
                }
            }
            collect_modified_vars_expr(left, out);
            collect_modified_vars_expr(right, out);
        }
        ExprKind::Index { base, index } => {
            collect_modified_vars_expr(base, out);
            collect_modified_vars_expr(index, out);
        }
        ExprKind::FieldAccess { base, field, .. } => {
            if field.ends_with('!') {
                if let Some(root) = expr_root_ident(base) {
                    out.insert(root.to_string());
                }
            }
            collect_modified_vars_expr(base, out);
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                    collect_modified_vars_expr(e, out);
                }
            }
            collect_modified_vars(then_branch, out);
            for (c, b) in elsifs {
                match c {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        collect_modified_vars_expr(e, out);
                    }
                }
                collect_modified_vars(b, out);
            }
            if let Some(eb) = else_branch {
                collect_modified_vars(eb, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_modified_vars_expr(scrutinee, out);
            for a in arms {
                collect_modified_vars(&a.body, out);
            }
        }
        ExprKind::OrControl { expr, fallback } => {
            collect_modified_vars_expr(expr, out);
            match fallback {
                OrFallback::Block(stmts) => collect_modified_vars(stmts, out),
                OrFallback::Expr(e) | OrFallback::Return(Some(e)) => {
                    collect_modified_vars_expr(e, out);
                }
                _ => {}
            }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                if matches!(&base.kind, ExprKind::Ident(b) if b == "Mem") && field == "addr_of" {
                    for a in args {
                        if let Some(root) = expr_root_ident(&a.value) {
                            out.insert(root.to_string());
                        }
                    }
                }
            }
            collect_modified_vars_expr(callee, out);
            for a in args {
                collect_modified_vars_expr(&a.value, out);
            }
            if let Some(blk) = block {
                collect_modified_vars(&blk.body, out);
            }
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_modified_vars_expr(base, out);
            for (_, v) in updates {
                collect_modified_vars_expr(v, out);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                collect_modified_vars_expr(k, out);
                collect_modified_vars_expr(v, out);
            }
        }
        ExprKind::Spread(inner) => collect_modified_vars_expr(inner, out),
        ExprKind::Tuple(es) | ExprKind::ArrayLit(es) | ExprKind::Yield(es) => {
            for e in es {
                collect_modified_vars_expr(e, out);
            }
        }
        ExprKind::TrustedBlock { body, .. }
        | ExprKind::SaturatingBlock { body }
        | ExprKind::FastMathBlock { body } => collect_modified_vars(body, out),
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                collect_modified_vars(&arm.body, out);
            }
            collect_modified_vars(fallback, out);
        }
        ExprKind::DispatchGpu { arms, fallback } => {
            for arm in arms {
                collect_modified_vars(&arm.body, out);
            }
            collect_modified_vars(fallback, out);
        }
        _ => {}
    }
}

pub(super) fn find_last_assign_expr(stmts: &[Stmt], var: &str) -> Option<Expr> {
    for s in stmts.iter().rev() {
        match &s.kind {
            StmtKind::TypedLet { name, value, .. } if name == var => return Some(value.clone()),
            StmtKind::Assign {
                target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
                op: AssignOp::Assign,
                value,
            } if n == var => return Some(value.clone()),
            _ => {}
        }
    }
    None
}

pub(super) fn expr_narrow_int_bounds(expr: &Expr) -> Option<(u32, i128, i128)> {
    match &expr.kind {
        ExprKind::IntLit(raw) => {
            if raw.ends_with("_u8") {
                Some((8, 0, u8::MAX as i128))
            } else if raw.ends_with("_i8") {
                Some((8, i8::MIN as i128, i8::MAX as i128))
            } else if raw.ends_with("_u16") {
                Some((16, 0, u16::MAX as i128))
            } else if raw.ends_with("_i16") {
                Some((16, i16::MIN as i128, i16::MAX as i128))
            } else if raw.ends_with("_u32") {
                Some((32, 0, u32::MAX as i128))
            } else if raw.ends_with("_i32") {
                Some((32, i32::MIN as i128, i32::MAX as i128))
            } else {
                None
            }
        }
        ExprKind::Unary { expr: inner, .. } => expr_narrow_int_bounds(inner),
        ExprKind::Binary { left, right, .. } => {
            expr_narrow_int_bounds(left).or_else(|| expr_narrow_int_bounds(right))
        }
        _ => None,
    }
}

pub(super) fn substitute_locals_bounded(expr: &Expr, subs: &[(String, Expr)]) -> Option<Expr> {
    let mut budget = 512usize;
    substitute_locals_rec(expr, subs, &mut budget)
}

fn substitute_locals_rec(expr: &Expr, subs: &[(String, Expr)], budget: &mut usize) -> Option<Expr> {
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    if subs.is_empty() {
        return Some(expr.clone());
    }
    let kind = match &expr.kind {
        ExprKind::Ident(n) => {
            for (k, v) in subs.iter().rev() {
                if k == n {
                    return Some(v.clone());
                }
            }
            expr.kind.clone()
        }
        ExprKind::Unary { op, expr: inner } => ExprKind::Unary {
            op: *op,
            expr: Box::new(substitute_locals_rec(inner, subs, budget)?),
        },
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op: *op,
            left: Box::new(substitute_locals_rec(left, subs, budget)?),
            right: Box::new(substitute_locals_rec(right, subs, budget)?),
        },
        ExprKind::Index { base, index } => ExprKind::Index {
            base: Box::new(substitute_locals_rec(base, subs, budget)?),
            index: Box::new(substitute_locals_rec(index, subs, budget)?),
        },
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav,
        } => ExprKind::FieldAccess {
            base: Box::new(substitute_locals_rec(base, subs, budget)?),
            field: field.clone(),
            safe_nav: *safe_nav,
        },
        ExprKind::Call {
            callee,
            type_args,
            args,
            block,
        } => {
            let new_callee = Box::new(substitute_locals_rec(callee, subs, budget)?);
            let mut new_args = Vec::with_capacity(args.len());
            for a in args {
                new_args.push(Arg {
                    name: a.name.clone(),
                    value: substitute_locals_rec(&a.value, subs, budget)?,
                    span: a.span,
                });
            }
            ExprKind::Call {
                callee: new_callee,
                type_args: type_args.clone(),
                args: new_args,
                block: block.clone(),
            }
        }
        ExprKind::Tuple(es) => {
            let mut out = Vec::with_capacity(es.len());
            for e in es {
                out.push(substitute_locals_rec(e, subs, budget)?);
            }
            ExprKind::Tuple(out)
        }
        ExprKind::StructUpdate { base, updates } => {
            let new_base = Box::new(substitute_locals_rec(base, subs, budget)?);
            let mut new_upd = Vec::with_capacity(updates.len());
            for (k, v) in updates {
                new_upd.push((k.clone(), substitute_locals_rec(v, subs, budget)?));
            }
            ExprKind::StructUpdate {
                base: new_base,
                updates: new_upd,
            }
        }
        ExprKind::MapLit(entries) => {
            let mut out = Vec::with_capacity(entries.len());
            for (k, v) in entries {
                out.push((
                    substitute_locals_rec(k, subs, budget)?,
                    substitute_locals_rec(v, subs, budget)?,
                ));
            }
            ExprKind::MapLit(out)
        }
        ExprKind::Yield(args) => {
            let mut out = Vec::with_capacity(args.len());
            for a in args {
                out.push(substitute_locals_rec(a, subs, budget)?);
            }
            ExprKind::Yield(out)
        }
        ExprKind::Spread(inner) => {
            ExprKind::Spread(Box::new(substitute_locals_rec(inner, subs, budget)?))
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let sub_cond = |c: &IfCond, b: &mut usize| -> Option<IfCond> {
                match c {
                    IfCond::Expr(e) => Some(IfCond::Expr(substitute_locals_rec(e, subs, b)?)),
                    IfCond::Binding { pattern, value } => Some(IfCond::Binding {
                        pattern: pattern.clone(),
                        value: substitute_locals_rec(value, subs, b)?,
                    }),
                }
            };
            let sub_stmts = |stmts: &[Stmt], b: &mut usize| -> Option<Vec<Stmt>> {
                let mut out = Vec::with_capacity(stmts.len());
                for s in stmts {
                    let kind = match &s.kind {
                        StmtKind::Expr(e) => {
                            StmtKind::Expr(substitute_locals_rec(e, subs, b)?)
                        }
                        _ => s.kind.clone(),
                    };
                    out.push(Stmt {
                        attrs: s.attrs.clone(),
                        kind,
                        span: s.span,
                    });
                }
                Some(out)
            };
            let new_cond = Box::new(sub_cond(cond, budget)?);
            let new_then = sub_stmts(then_branch, budget)?;
            let mut new_elsifs = Vec::with_capacity(elsifs.len());
            for (c, b) in elsifs {
                new_elsifs.push((sub_cond(c, budget)?, sub_stmts(b, budget)?));
            }
            let new_else = match else_branch {
                Some(b) => Some(sub_stmts(b, budget)?),
                None => None,
            };
            ExprKind::If {
                cond: new_cond,
                then_branch: new_then,
                elsifs: new_elsifs,
                else_branch: new_else,
            }
        }
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => ExprKind::Range {
            start: match start {
                Some(e) => Some(Box::new(substitute_locals_rec(e, subs, budget)?)),
                None => None,
            },
            end: match end {
                Some(e) => Some(Box::new(substitute_locals_rec(e, subs, budget)?)),
                None => None,
            },
            inclusive: *inclusive,
        },
        _ => expr.kind.clone(),
    };
    Some(Expr {
        kind,
        span: expr.span,
    })
}
