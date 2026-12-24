use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::Ty;

use crate::analysis::{
    eval_const_i128, extract_fn_param_bounds, IntRangeBound,
};
use crate::config::OptStats;

use super::const_prop::AssignScan;

pub(super) fn simplify_verified_bounds_fn(
    f: &mut FnDecl,
    type_refinements: &HashMap<String, (TypeExpr, Expr)>,
    type_aliases: &HashMap<String, Ty>,
    const_i128s: &HashMap<String, i128>,
    stats: &mut OptStats,
) {
    let mut bounds = extract_fn_param_bounds(f, type_refinements, type_aliases, const_i128s);
    if bounds.is_empty() {
        return;
    }

    // Remove any `mut` parameter or any parameter mutated/reassigned anywhere in the body.
    for p in &f.params {
        if let Param::Regular {
            mode: ParamMode::Mut,
            name,
            ..
        } = p
        {
            bounds.remove(name);
        }
    }
    let mut scan = AssignScan {
        assign_count: HashMap::new(),
        disqualified: HashSet::new(),
    };
    match &f.body {
        Some(FnBody::Block(stmts)) => scan.scan_stmts(stmts, false),
        Some(FnBody::Expr(e)) => scan.scan_expr(e),
        None => return,
    }
    for k in scan.assign_count.keys().chain(scan.disqualified.iter()) {
        bounds.remove(k);
    }
    if bounds.is_empty() {
        return;
    }

    match &mut f.body {
        Some(FnBody::Expr(e)) => simplify_bounds_expr(e, &bounds, const_i128s, stats),
        Some(FnBody::Block(stmts)) => simplify_bounds_stmts(stmts, &bounds, const_i128s, stats),
        None => {}
    }
}

fn flip_bound_cmp(op: BinOp) -> BinOp {
    match op {
        BinOp::Lt => BinOp::Gt,
        BinOp::Le => BinOp::Ge,
        BinOp::Gt => BinOp::Lt,
        BinOp::Ge => BinOp::Le,
        other => other,
    }
}

fn simplify_bounds_stmts(
    stmts: &mut [Stmt],
    bounds: &HashMap<String, IntRangeBound>,
    const_i128s: &HashMap<String, i128>,
    stats: &mut OptStats,
) {
    for s in stmts {
        match &mut s.kind {
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
                simplify_bounds_expr(e, bounds, const_i128s, stats);
            }
            StmtKind::Assign { target, value, .. } => {
                simplify_bounds_expr(value, bounds, const_i128s, stats);
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let ExprKind::Index { index, .. } = &mut lhs.kind {
                            simplify_bounds_expr(index, bounds, const_i128s, stats);
                        }
                    }
                    AssignTarget::Multi(ts) => {
                        for t in ts {
                            if let ExprKind::Index { index, .. } = &mut t.kind {
                                simplify_bounds_expr(index, bounds, const_i128s, stats);
                            }
                        }
                    }
                    _ => {}
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    simplify_bounds_expr(v, bounds, const_i128s, stats);
                }
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    simplify_bounds_expr(e, bounds, const_i128s, stats);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    simplify_bounds_expr(e, bounds, const_i128s, stats);
                }
            }
            StmtKind::While { cond, body, .. } => {
                simplify_bounds_expr(cond, bounds, const_i128s, stats);
                simplify_bounds_stmts(body, bounds, const_i128s, stats);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                simplify_bounds_expr(iter, bounds, const_i128s, stats);
                let mut inner = bounds.clone();
                remove_pattern_from_bounds(pattern, &mut inner);
                if !inner.is_empty() {
                    simplify_bounds_stmts(body, &inner, const_i128s, stats);
                }
            }
            StmtKind::Defer(body) => simplify_bounds_stmts(body, bounds, const_i128s, stats),
            StmtKind::Proof(_) => {}
        }
    }
}

fn remove_pattern_from_bounds(pat: &Pattern, bounds: &mut HashMap<String, IntRangeBound>) {
    match pat {
        Pattern::Ident(n) => {
            bounds.remove(n);
        }
        Pattern::Tuple(ps) | Pattern::Or(ps) => {
            for p in ps {
                remove_pattern_from_bounds(p, bounds);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                remove_pattern_from_bounds(a, bounds);
            }
        }
        _ => {}
    }
}

fn simplify_bounds_expr(
    expr: &mut Expr,
    bounds: &HashMap<String, IntRangeBound>,
    const_i128s: &HashMap<String, i128>,
    stats: &mut OptStats,
) {
    let span = expr.span;
    match &mut expr.kind {
        ExprKind::Unary { op, expr: inner } => {
            if !matches!(op, UnaryOp::Mut | UnaryOp::Take) {
                simplify_bounds_expr(inner, bounds, const_i128s, stats);
            }
        }
        ExprKind::Binary { op, left, right } => {
            let op = *op;
            simplify_bounds_expr(left, bounds, const_i128s, stats);
            simplify_bounds_expr(right, bounds, const_i128s, stats);

            if matches!(
                op,
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
            ) {
                let proved = if let ExprKind::Ident(n) = &left.kind {
                    bounds.get(n).and_then(|b| {
                        eval_const_i128(right, const_i128s).and_then(|c| b.eval_cmp_const(op, c))
                    })
                } else if let ExprKind::Ident(n) = &right.kind {
                    bounds.get(n).and_then(|b| {
                        eval_const_i128(left, const_i128s)
                            .and_then(|c| b.eval_cmp_const(flip_bound_cmp(op), c))
                    })
                } else {
                    None
                };
                if let Some(val) = proved {
                    *expr = Expr {
                        kind: ExprKind::BoolLit(val),
                        span,
                    };
                    stats.verified_elided_checks += 1;
                    stats.constants_folded += 1;
                }
            }
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let mut then_bounds = bounds.clone();
            match cond.as_mut() {
                IfCond::Expr(e) => simplify_bounds_expr(e, bounds, const_i128s, stats),
                IfCond::Binding { pattern, value } => {
                    simplify_bounds_expr(value, bounds, const_i128s, stats);
                    remove_pattern_from_bounds(pattern, &mut then_bounds);
                }
            }
            simplify_bounds_stmts(then_branch, &then_bounds, const_i128s, stats);
            for (c, b) in elsifs {
                let mut eb = bounds.clone();
                match c {
                    IfCond::Expr(e) => simplify_bounds_expr(e, bounds, const_i128s, stats),
                    IfCond::Binding { pattern, value } => {
                        simplify_bounds_expr(value, bounds, const_i128s, stats);
                        remove_pattern_from_bounds(pattern, &mut eb);
                    }
                }
                simplify_bounds_stmts(b, &eb, const_i128s, stats);
            }
            if let Some(eb) = else_branch {
                simplify_bounds_stmts(eb, bounds, const_i128s, stats);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            simplify_bounds_expr(scrutinee, bounds, const_i128s, stats);
            for arm in arms {
                let mut ab = bounds.clone();
                remove_pattern_from_bounds(&arm.pattern, &mut ab);
                simplify_bounds_stmts(&mut arm.body, &ab, const_i128s, stats);
            }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            simplify_bounds_expr(callee, bounds, const_i128s, stats);
            for a in args {
                simplify_bounds_expr(&mut a.value, bounds, const_i128s, stats);
            }
            if let Some(blk) = block {
                let mut bb = bounds.clone();
                for p in &blk.params {
                    bb.remove(p);
                }
                simplify_bounds_stmts(&mut blk.body, &bb, const_i128s, stats);
            }
        }
        ExprKind::Index { base, index } => {
            simplify_bounds_expr(base, bounds, const_i128s, stats);
            simplify_bounds_expr(index, bounds, const_i128s, stats);
        }
        ExprKind::FieldAccess { base, .. } => {
            simplify_bounds_expr(base, bounds, const_i128s, stats);
        }
        ExprKind::Tuple(es) | ExprKind::ArrayLit(es) | ExprKind::Yield(es) => {
            for e in es {
                simplify_bounds_expr(e, bounds, const_i128s, stats);
            }
        }
        ExprKind::OrControl { expr: inner, fallback } => {
            simplify_bounds_expr(inner, bounds, const_i128s, stats);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    simplify_bounds_expr(e, bounds, const_i128s, stats);
                }
                OrFallback::Block(stmts) => simplify_bounds_stmts(stmts, bounds, const_i128s, stats),
                _ => {}
            }
        }
        ExprKind::Lambda {
            params,
            body,
            block_body,
            ..
        } => {
            let mut lb = bounds.clone();
            for p in params {
                lb.remove(p);
            }
            simplify_bounds_expr(body, &lb, const_i128s, stats);
            if let Some(stmts) = block_body {
                simplify_bounds_stmts(stmts, &lb, const_i128s, stats);
            }
        }
        ExprKind::StructUpdate { base, updates } => {
            simplify_bounds_expr(base, bounds, const_i128s, stats);
            for (_, v) in updates {
                simplify_bounds_expr(v, bounds, const_i128s, stats);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                simplify_bounds_expr(k, bounds, const_i128s, stats);
                simplify_bounds_expr(v, bounds, const_i128s, stats);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                simplify_bounds_expr(s, bounds, const_i128s, stats);
            }
            if let Some(e) = end {
                simplify_bounds_expr(e, bounds, const_i128s, stats);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    simplify_bounds_expr(e, bounds, const_i128s, stats);
                }
            }
        }
        ExprKind::Spread(inner) => simplify_bounds_expr(inner, bounds, const_i128s, stats),
        // Do NOT simplify inside TrustedBlock!
        _ => {}
    }
}
