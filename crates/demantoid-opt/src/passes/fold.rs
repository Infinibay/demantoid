use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::Ty;

use crate::config::OptStats;

use super::bindings::{collect_pattern_bindings, remove_pattern_types};
use super::const_eval::{
    common_suffix, eval_int_binop, extract_int_const, ConstValue, IntConst, IntSuffix,
};

// ==================== Pass B/C/D: Folding, Algebraic Simp, Dead Branch, Unreachable Stmts ====================

pub(super) fn optimize_stmts(
    stmts: &mut Vec<Stmt>,
    const_env: &HashMap<String, ConstValue>,
    shadowed: &HashSet<String>,
    local_types: &HashMap<String, Ty>,
    block_is_void: bool,
    stats: &mut OptStats,
) {
    let mut new_stmts: Vec<Stmt> = Vec::with_capacity(stmts.len());
    let total = stmts.len();
    let mut idx = 0usize;

    let mut iter = std::mem::take(stmts).into_iter();
    while let Some(mut stmt) = iter.next() {
        let is_last = idx + 1 == total;
        idx += 1;

        match &mut stmt.kind {
            StmtKind::Proof(_) => {
                stats.dead_stmts_removed += 1;
                continue;
            }
            StmtKind::Expr(e) => {
                fold_expr(e, const_env, shadowed, local_types, stats);

                // Dead `if false ... end` with no else branch when it's not needed as a value.
                if let ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                } = &mut e.kind
                {
                    if elsifs.is_empty() && else_branch.is_none() {
                        if let IfCond::Expr(Expr {
                            kind: ExprKind::BoolLit(false),
                            ..
                        }) = cond.as_ref()
                        {
                            if !is_last || block_is_void {
                                stats.dead_branches_removed += 1;
                                continue;
                            }
                        }
                        if let IfCond::Expr(Expr {
                            kind: ExprKind::BoolLit(true),
                            ..
                        }) = cond.as_ref()
                        {
                            // Only splice if taken branch has NO local bindings (preserves RAII drop scopes).
                            if !stmts_introduce_bindings(then_branch) {
                                let taken = std::mem::take(then_branch);
                                stats.dead_branches_removed += 1;
                                for ts in taken {
                                    let is_term = is_unconditional_terminator(&ts);
                                    new_stmts.push(ts);
                                    if is_term {
                                        let remaining = iter.count();
                                        stats.dead_stmts_removed += remaining;
                                        *stmts = new_stmts;
                                        return;
                                    }
                                }
                                continue;
                            }
                        }
                    }
                }
            }
            StmtKind::TypedLet { value, .. } => {
                fold_expr(value, const_env, shadowed, local_types, stats);
            }
            StmtKind::Assign { target, value, .. } => {
                fold_expr(value, const_env, shadowed, local_types, stats);
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let ExprKind::Index { index, .. } = &mut lhs.kind {
                            fold_expr(index, const_env, shadowed, local_types, stats);
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            if let ExprKind::Index { index, .. } = &mut t.kind {
                                fold_expr(index, const_env, shadowed, local_types, stats);
                            }
                        }
                    }
                    AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    fold_expr(v, const_env, shadowed, local_types, stats);
                }
                if simplify_guard(guard, const_env, shadowed, local_types, stats) {
                    // Guard proved false -> remove entire statement.
                    continue;
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if simplify_guard(guard, const_env, shadowed, local_types, stats) {
                    continue;
                }
            }
            StmtKind::While { cond, body, .. } => {
                fold_expr(cond, const_env, shadowed, local_types, stats);
                if matches!(cond.kind, ExprKind::BoolLit(false)) {
                    stats.dead_branches_removed += 1;
                    continue;
                }
                optimize_stmts(body, const_env, shadowed, local_types, true, stats);
            }
            StmtKind::Defer(body) => {
                optimize_stmts(body, const_env, shadowed, local_types, true, stats);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                fold_expr(iter, const_env, shadowed, local_types, stats);
                let mut inner_shadow = shadowed.clone();
                let mut inner_types = local_types.clone();
                collect_pattern_bindings(pattern, &mut inner_shadow);
                remove_pattern_types(pattern, &mut inner_types);
                optimize_stmts(body, const_env, &inner_shadow, &inner_types, true, stats);
            }
        }

        let is_term = is_unconditional_terminator(&stmt);
        new_stmts.push(stmt);
        if is_term {
            let remaining = iter.count();
            stats.dead_stmts_removed += remaining;
            break;
        }
    }

    *stmts = new_stmts;
}

/// Returns `true` if the guarded statement is dead and should be removed.
fn simplify_guard(
    guard: &mut Option<PostfixGuard>,
    const_env: &HashMap<String, ConstValue>,
    shadowed: &HashSet<String>,
    local_types: &HashMap<String, Ty>,
    stats: &mut OptStats,
) -> bool {
    let Some(g) = guard.as_mut() else {
        return false;
    };
    let always_taken = match g {
        PostfixGuard::If(e) => {
            fold_expr(e, const_env, shadowed, local_types, stats);
            match e.kind {
                ExprKind::BoolLit(true) => Some(true),
                ExprKind::BoolLit(false) => Some(false),
                _ => None,
            }
        }
        PostfixGuard::Unless(e) => {
            fold_expr(e, const_env, shadowed, local_types, stats);
            match e.kind {
                ExprKind::BoolLit(false) => Some(true),
                ExprKind::BoolLit(true) => Some(false),
                _ => None,
            }
        }
    };
    match always_taken {
        Some(true) => {
            *guard = None;
            stats.dead_branches_removed += 1;
            false
        }
        Some(false) => {
            stats.dead_branches_removed += 1;
            true
        }
        None => false,
    }
}

fn is_unconditional_terminator(stmt: &Stmt) -> bool {
    matches!(
        stmt.kind,
        StmtKind::Return { guard: None, .. }
            | StmtKind::Break { guard: None }
            | StmtKind::Next { guard: None }
    )
}

fn stmts_introduce_bindings(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| {
        matches!(
            s.kind,
            StmtKind::TypedLet { .. }
                | StmtKind::Assign {
                    op: AssignOp::Assign,
                    ..
                }
                | StmtKind::Defer(_)
        )
    })
}

fn is_proven_bool(expr: &Expr, local_types: &HashMap<String, Ty>) -> bool {
    match &expr.kind {
        ExprKind::BoolLit(_) => true,
        ExprKind::Unary {
            op: UnaryOp::Not, ..
        } => true,
        ExprKind::Binary { op, .. } => matches!(
            op,
            BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::In
                | BinOp::And
                | BinOp::Or
                | BinOp::Implies
        ),
        ExprKind::Ident(n) => local_types
            .get(n)
            .is_some_and(|t| matches!(t.base_ty(), Ty::Bool)),
        _ => false,
    }
}

fn known_int_suffix(expr: &Expr, local_types: &HashMap<String, Ty>) -> Option<IntSuffix> {
    if let Some(ic) = extract_int_const(expr) {
        return Some(ic.suffix());
    }
    match &expr.kind {
        ExprKind::Ident(n) => local_types.get(n).and_then(IntSuffix::from_ty),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            expr,
        } => known_int_suffix(expr, local_types),
        ExprKind::Binary { op, left, right } => {
            if matches!(
                op,
                BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::Div
                    | BinOp::Rem
                    | BinOp::BitAnd
                    | BinOp::BitOr
                    | BinOp::BitXor
                    | BinOp::Shl
                    | BinOp::Shr
            ) {
                let ls = known_int_suffix(left, local_types)?;
                let rs = known_int_suffix(right, local_types)?;
                if matches!(op, BinOp::Shl | BinOp::Shr) {
                    Some(ls)
                } else {
                    common_suffix(ls, rs)
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

fn is_pure_side_effect_free_expr(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::BoolLit(_)
        | ExprKind::Nil
        | ExprKind::Symbol(_)
        | ExprKind::Ident(_)
        | ExprKind::FieldRef(_) => true,
        ExprKind::Unary { op, expr } => {
            matches!(op, UnaryOp::Not | UnaryOp::Neg) && is_pure_side_effect_free_expr(expr)
        }
        ExprKind::Binary { op, left, right } => {
            // Avoid eliminating potential div-by-zero traps or custom `in` calls.
            !matches!(op, BinOp::Div | BinOp::Rem | BinOp::In)
                && is_pure_side_effect_free_expr(left)
                && is_pure_side_effect_free_expr(right)
        }
        _ => false,
    }
}

pub(super) fn fold_expr(
    expr: &mut Expr,
    const_env: &HashMap<String, ConstValue>,
    shadowed: &HashSet<String>,
    local_types: &HashMap<String, Ty>,
    stats: &mut OptStats,
) {
    let span = expr.span;

    match &mut expr.kind {
        ExprKind::Ident(name) => {
            if !shadowed.contains(name) {
                if let Some(cv) = const_env.get(name) {
                    if let Some(rep) = cv.to_expr(span) {
                        *expr = rep;
                        stats.constants_folded += 1;
                    }
                }
            }
        }
        ExprKind::Unary { op, expr: inner } => {
            if !matches!(op, UnaryOp::Mut | UnaryOp::Take) {
                fold_expr(inner, const_env, shadowed, local_types, stats);
            }
            match *op {
                UnaryOp::Not => {
                    if let ExprKind::BoolLit(b) = inner.kind {
                        *expr = Expr {
                            kind: ExprKind::BoolLit(!b),
                            span,
                        };
                        stats.constants_folded += 1;
                    } else if let ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr: double_inner,
                    } = &mut inner.kind
                    {
                        if is_proven_bool(double_inner, local_types) {
                            let rep = (**double_inner).clone();
                            *expr = rep;
                            stats.algebraic_simplifications += 1;
                        }
                    }
                }
                UnaryOp::Neg => {
                    // `--e -> e` when e is a known signed int (and not `-i64::MIN`).
                    if let ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr: double_inner,
                    } = &inner.kind
                    {
                        if known_int_suffix(double_inner, local_types)
                            .is_some_and(|s| !s.is_unsigned())
                        {
                            let rep = (**double_inner).clone();
                            *expr = rep;
                            stats.algebraic_simplifications += 1;
                        }
                    } else if let Some(IntConst::Signed(0, suf)) = extract_int_const(inner) {
                        if let Some(rep) = IntConst::Signed(0, suf).to_expr(span) {
                            *expr = rep;
                            stats.constants_folded += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        ExprKind::Binary { op, left, right } => {
            let op = *op;
            fold_expr(left, const_env, shadowed, local_types, stats);
            fold_expr(right, const_env, shadowed, local_types, stats);

            // 1. BoolLit constant folding
            if let (ExprKind::BoolLit(a), ExprKind::BoolLit(b)) = (&left.kind, &right.kind) {
                let folded = match op {
                    BinOp::And => Some(*a && *b),
                    BinOp::Or => Some(*a || *b),
                    BinOp::Eq => Some(*a == *b),
                    BinOp::Ne => Some(*a != *b),
                    BinOp::Implies => Some(!*a || *b),
                    _ => None,
                };
                if let Some(res) = folded {
                    *expr = Expr {
                        kind: ExprKind::BoolLit(res),
                        span,
                    };
                    stats.constants_folded += 1;
                    return;
                }
            }

            // 2. IntLit constant folding (preserving suffix, negative -> UnaryOp::Neg!)
            if let (Some(lc), Some(rc)) = (extract_int_const(left), extract_int_const(right)) {
                if let Some(folded) = eval_int_binop(op, lc, rc, span) {
                    *expr = folded;
                    stats.constants_folded += 1;
                    return;
                }
            }

            // 3. StringLit constant folding
            if let (ExprKind::StringLit(a), ExprKind::StringLit(b)) = (&left.kind, &right.kind) {
                match op {
                    BinOp::Add => {
                        *expr = Expr {
                            kind: ExprKind::StringLit(format!("{a}{b}")),
                            span,
                        };
                        stats.constants_folded += 1;
                        return;
                    }
                    BinOp::Eq => {
                        *expr = Expr {
                            kind: ExprKind::BoolLit(a == b),
                            span,
                        };
                        stats.constants_folded += 1;
                        return;
                    }
                    BinOp::Ne => {
                        *expr = Expr {
                            kind: ExprKind::BoolLit(a != b),
                            span,
                        };
                        stats.constants_folded += 1;
                        return;
                    }
                    _ => {}
                }
            }

            // 4. Boolean short-circuit & identity algebraic simplifications
            match op {
                BinOp::And => {
                    if let ExprKind::BoolLit(b) = left.kind {
                        *expr = if b {
                            (**right).clone()
                        } else {
                            Expr {
                                kind: ExprKind::BoolLit(false),
                                span,
                            }
                        };
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                    if matches!(right.kind, ExprKind::BoolLit(true))
                        && is_proven_bool(left, local_types)
                    {
                        *expr = (**left).clone();
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                }
                BinOp::Or => {
                    if let ExprKind::BoolLit(b) = left.kind {
                        *expr = if b {
                            Expr {
                                kind: ExprKind::BoolLit(true),
                                span,
                            }
                        } else {
                            (**right).clone()
                        };
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                    if matches!(right.kind, ExprKind::BoolLit(false))
                        && is_proven_bool(left, local_types)
                    {
                        *expr = (**left).clone();
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                }
                BinOp::Implies => {
                    if let ExprKind::BoolLit(b) = left.kind {
                        *expr = if b {
                            (**right).clone()
                        } else {
                            Expr {
                                kind: ExprKind::BoolLit(true),
                                span,
                            }
                        };
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                }
                BinOp::Eq => {
                    if matches!(right.kind, ExprKind::BoolLit(true))
                        && is_proven_bool(left, local_types)
                    {
                        *expr = (**left).clone();
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                    if matches!(left.kind, ExprKind::BoolLit(true))
                        && is_proven_bool(right, local_types)
                    {
                        *expr = (**right).clone();
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                }
                _ => {}
            }

            // 5. Safe integer algebraic identities (ONLY when operand is known int of matching width!)
            if let Some(rc) = extract_int_const(right) {
                if let Some(lsuf) = known_int_suffix(left, local_types) {
                    let suf_ok = matches!(op, BinOp::Shl | BinOp::Shr)
                        || common_suffix(lsuf, rc.suffix()).is_some();
                    if suf_ok {
                        match op {
                            BinOp::Add | BinOp::Sub | BinOp::BitOr | BinOp::BitXor
                            | BinOp::Shl | BinOp::Shr
                                if rc.is_zero() =>
                            {
                                *expr = (**left).clone();
                                stats.algebraic_simplifications += 1;
                                return;
                            }
                            BinOp::Mul | BinOp::Div if rc.is_one() => {
                                *expr = (**left).clone();
                                stats.algebraic_simplifications += 1;
                                return;
                            }
                            BinOp::Mul | BinOp::BitAnd
                                if rc.is_zero() && is_pure_side_effect_free_expr(left) =>
                            {
                                let zero = if lsuf.is_unsigned() {
                                    IntConst::Unsigned(0, lsuf)
                                } else {
                                    IntConst::Signed(0, lsuf)
                                };
                                if let Some(zexpr) = zero.to_expr(span) {
                                    *expr = zexpr;
                                    stats.algebraic_simplifications += 1;
                                    return;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            if let Some(lc) = extract_int_const(left) {
                if let Some(rsuf) = known_int_suffix(right, local_types) {
                    if common_suffix(lc.suffix(), rsuf).is_some() {
                        match op {
                            BinOp::Add | BinOp::BitOr | BinOp::BitXor if lc.is_zero() => {
                                *expr = (**right).clone();
                                stats.algebraic_simplifications += 1;
                            }
                            BinOp::Mul if lc.is_one() => {
                                *expr = (**right).clone();
                                stats.algebraic_simplifications += 1;
                            }
                            BinOp::Mul | BinOp::BitAnd
                                if lc.is_zero() && is_pure_side_effect_free_expr(right) =>
                            {
                                let zero = if rsuf.is_unsigned() {
                                    IntConst::Unsigned(0, rsuf)
                                } else {
                                    IntConst::Signed(0, rsuf)
                                };
                                if let Some(zexpr) = zero.to_expr(span) {
                                    *expr = zexpr;
                                    stats.algebraic_simplifications += 1;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let mut then_shadow = shadowed.clone();
            let mut then_types = local_types.clone();
            match cond.as_mut() {
                IfCond::Expr(c) => {
                    fold_expr(c, const_env, shadowed, local_types, stats);
                }
                IfCond::Binding { pattern, value: c } => {
                    fold_expr(c, const_env, shadowed, local_types, stats);
                    collect_pattern_bindings(pattern, &mut then_shadow);
                    remove_pattern_types(pattern, &mut then_types);
                }
            }
            optimize_stmts(
                then_branch,
                const_env,
                &then_shadow,
                &then_types,
                false,
                stats,
            );
            for (c, b) in elsifs.iter_mut() {
                let mut e_shadow = shadowed.clone();
                let mut e_types = local_types.clone();
                match c {
                    IfCond::Expr(e) => {
                        fold_expr(e, const_env, shadowed, local_types, stats);
                    }
                    IfCond::Binding { pattern, value: e } => {
                        fold_expr(e, const_env, shadowed, local_types, stats);
                        collect_pattern_bindings(pattern, &mut e_shadow);
                        remove_pattern_types(pattern, &mut e_types);
                    }
                }
                optimize_stmts(b, const_env, &e_shadow, &e_types, false, stats);
            }
            if let Some(eb) = else_branch.as_mut() {
                optimize_stmts(eb, const_env, shadowed, local_types, false, stats);
            }

            // Prune dead `elsif false` branches and promote `elsif true` to `else_branch`.
            let mut pruned_elsifs = Vec::with_capacity(elsifs.len());
            let mut hit_elsif_true = false;
            for (c, b) in std::mem::take(elsifs) {
                if hit_elsif_true {
                    stats.dead_branches_removed += 1;
                    continue;
                }
                match &c {
                    IfCond::Expr(Expr {
                        kind: ExprKind::BoolLit(false),
                        ..
                    }) => {
                        stats.dead_branches_removed += 1;
                    }
                    IfCond::Expr(Expr {
                        kind: ExprKind::BoolLit(true),
                        ..
                    }) => {
                        hit_elsif_true = true;
                        if else_branch.is_some() {
                            stats.dead_branches_removed += 1;
                        }
                        *else_branch = Some(b);
                    }
                    _ => pruned_elsifs.push((c, b)),
                }
            }
            *elsifs = pruned_elsifs;

            // Simplify top-level `if true` / `if false` (ONLY IfCond::Expr(BoolLit(_))).
            loop {
                let cond_bool = match cond.as_ref() {
                    IfCond::Expr(Expr {
                        kind: ExprKind::BoolLit(b),
                        ..
                    }) => Some(*b),
                    _ => None,
                };
                match cond_bool {
                    Some(true) => {
                        let dead = elsifs.len() + usize::from(else_branch.is_some());
                        if dead > 0 {
                            elsifs.clear();
                            *else_branch = None;
                            stats.dead_branches_removed += dead;
                        }
                        if then_branch.len() == 1 {
                            if let StmtKind::Expr(single) = &then_branch[0].kind {
                                let rep = single.clone();
                                *expr = rep;
                                return;
                            }
                        }
                        break;
                    }
                    Some(false) => {
                        stats.dead_branches_removed += 1;
                        if !elsifs.is_empty() {
                            let (next_c, next_b) = elsifs.remove(0);
                            **cond = next_c;
                            *then_branch = next_b;
                            continue;
                        }
                        if let Some(eb) = else_branch.take() {
                            if eb.len() == 1 {
                                if let StmtKind::Expr(single) = &eb[0].kind {
                                    let rep = single.clone();
                                    *expr = rep;
                                    return;
                                }
                            }
                            **cond = IfCond::Expr(Expr {
                                kind: ExprKind::BoolLit(true),
                                span,
                            });
                            *then_branch = eb;
                        } else {
                            then_branch.clear();
                        }
                        break;
                    }
                    None => break,
                }
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            fold_expr(scrutinee, const_env, shadowed, local_types, stats);
            for arm in arms {
                fold_pattern(&mut arm.pattern, const_env, shadowed, local_types, stats);
                let mut inner_shadow = shadowed.clone();
                let mut inner_types = local_types.clone();
                collect_pattern_bindings(&arm.pattern, &mut inner_shadow);
                remove_pattern_types(&arm.pattern, &mut inner_types);
                optimize_stmts(
                    &mut arm.body,
                    const_env,
                    &inner_shadow,
                    &inner_types,
                    false,
                    stats,
                );
            }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            if !matches!(callee.kind, ExprKind::Ident(_)) {
                fold_expr(callee, const_env, shadowed, local_types, stats);
            }
            for a in args {
                fold_expr(&mut a.value, const_env, shadowed, local_types, stats);
            }
            if let Some(blk) = block {
                let mut inner_shadow = shadowed.clone();
                let mut inner_types = local_types.clone();
                for p in &blk.params {
                    inner_shadow.insert(p.clone());
                    inner_types.remove(p);
                }
                optimize_stmts(
                    &mut blk.body,
                    const_env,
                    &inner_shadow,
                    &inner_types,
                    false,
                    stats,
                );
            }
        }
        ExprKind::Index { base, index } => {
            fold_expr(base, const_env, shadowed, local_types, stats);
            fold_expr(index, const_env, shadowed, local_types, stats);
        }
        ExprKind::FieldAccess { base, .. } => {
            if !matches!(&base.kind, ExprKind::Ident(n) if !const_env.contains_key(n)) {
                fold_expr(base, const_env, shadowed, local_types, stats);
            }
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
            for e in es {
                fold_expr(e, const_env, shadowed, local_types, stats);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    fold_expr(e, const_env, shadowed, local_types, stats);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                fold_expr(s, const_env, shadowed, local_types, stats);
            }
            if let Some(e) = end {
                fold_expr(e, const_env, shadowed, local_types, stats);
            }
        }
        ExprKind::OrControl { expr: inner, fallback } => {
            fold_expr(inner, const_env, shadowed, local_types, stats);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    fold_expr(e, const_env, shadowed, local_types, stats);
                }
                OrFallback::Block(stmts) => {
                    optimize_stmts(stmts, const_env, shadowed, local_types, false, stats);
                }
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
            }
        }
        ExprKind::Lambda {
            params,
            body,
            block_body,
            ..
        } => {
            let mut inner_shadow = shadowed.clone();
            let mut inner_types = local_types.clone();
            for p in params {
                inner_shadow.insert(p.clone());
                inner_types.remove(p);
            }
            fold_expr(body, const_env, &inner_shadow, &inner_types, stats);
            if let Some(stmts) = block_body {
                optimize_stmts(stmts, const_env, &inner_shadow, &inner_types, false, stats);
            }
        }
        ExprKind::TrustedBlock { body, .. } => {
            optimize_stmts(body, const_env, shadowed, local_types, false, stats);
        }
        ExprKind::SaturatingBlock { body } => {
            // Do not wrap-fold arithmetic inside saturating blocks with non-saturating folder.
            let empty = HashMap::new();
            optimize_stmts(body, &empty, shadowed, local_types, false, stats);
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                optimize_stmts(&mut arm.body, const_env, shadowed, local_types, false, stats);
            }
            optimize_stmts(fallback, const_env, shadowed, local_types, false, stats);
        }
        ExprKind::Forall { var, domain, body } => {
            fold_expr(domain, const_env, shadowed, local_types, stats);
            let mut inner_shadow = shadowed.clone();
            let mut inner_types = local_types.clone();
            inner_shadow.insert(var.clone());
            inner_types.remove(var);
            fold_expr(body, const_env, &inner_shadow, &inner_types, stats);
        }
        ExprKind::StructUpdate { base, updates } => {
            fold_expr(base, const_env, shadowed, local_types, stats);
            for (_, v) in updates {
                fold_expr(v, const_env, shadowed, local_types, stats);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                fold_expr(k, const_env, shadowed, local_types, stats);
                fold_expr(v, const_env, shadowed, local_types, stats);
            }
        }
        ExprKind::Yield(args) => {
            for a in args {
                fold_expr(a, const_env, shadowed, local_types, stats);
            }
        }
        ExprKind::Spread(inner) => {
            fold_expr(inner, const_env, shadowed, local_types, stats);
        }
        _ => {}
    }
}

pub(super) fn fold_pattern(
    pat: &mut Pattern,
    const_env: &HashMap<String, ConstValue>,
    shadowed: &HashSet<String>,
    local_types: &HashMap<String, Ty>,
    stats: &mut OptStats,
) {
    match pat {
        Pattern::Literal(e) => fold_expr(e, const_env, shadowed, local_types, stats),
        Pattern::Range { start, end, .. } => {
            fold_expr(start, const_env, shadowed, local_types, stats);
            fold_expr(end, const_env, shadowed, local_types, stats);
        }
        Pattern::Or(ps) | Pattern::Tuple(ps) => {
            for p in ps {
                fold_pattern(p, const_env, shadowed, local_types, stats);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                fold_pattern(a, const_env, shadowed, local_types, stats);
            }
        }
        Pattern::Wildcard | Pattern::Ident(_) => {}
    }
}
