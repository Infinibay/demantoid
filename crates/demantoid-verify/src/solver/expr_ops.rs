use super::*;

pub(super) fn is_simple_subst_expr(e: &VirExpr, _bool_vars: &HashSet<String>) -> bool {
    match e {
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) => true,
        VirExpr::Field { base, .. } => is_simple_subst_expr(base, _bool_vars),
        VirExpr::Select { array, index } => {
            is_simple_subst_expr(array, _bool_vars) && is_simple_subst_expr(index, _bool_vars)
        }
        VirExpr::StructUpdate { .. } | VirExpr::StructLit { .. } | VirExpr::Store { .. } => {
            !contains_branch_or_let(e)
        }
        VirExpr::Ctor { args, .. } => args.iter().all(|a| !contains_branch_or_let(a)),
        _ => false,
    }
}

pub(super) fn is_bool_expr(e: &VirExpr, bool_vars: &HashSet<String>) -> bool {
    match e {
        VirExpr::Bool(_)
        | VirExpr::Not(_)
        | VirExpr::And(_, _)
        | VirExpr::Or(_, _)
        | VirExpr::Implies(_, _)
        | VirExpr::Eq(_, _)
        | VirExpr::Ne(_, _)
        | VirExpr::Lt(_, _)
        | VirExpr::Le(_, _)
        | VirExpr::Gt(_, _)
        | VirExpr::Ge(_, _)
        | VirExpr::IsVariant { .. }
        | VirExpr::ForallRange { .. } => true,
        VirExpr::Var(v) => bool_vars.contains(v),
        VirExpr::Ite(_, t, el) => is_bool_expr(t, bool_vars) || is_bool_expr(el, bool_vars),
        VirExpr::Let { name, val, body } => {
            let val_is_bool = is_bool_expr(val, bool_vars);
            if val_is_bool == bool_vars.contains(name) {
                is_bool_expr(body, bool_vars)
            } else {
                let mut inner = bool_vars.clone();
                if val_is_bool {
                    inner.insert(name.clone());
                } else {
                    inner.remove(name);
                }
                is_bool_expr(body, &inner)
            }
        }
        _ => false,
    }
}

pub(super) fn is_flat_atom(e: &VirExpr, bool_vars: &HashSet<String>) -> bool {
    match e {
        VirExpr::Eq(a, b) | VirExpr::Ne(a, b) => {
            !is_bool_expr(a, bool_vars)
                && !is_bool_expr(b, bool_vars)
                && !contains_branch_or_let(a)
                && !contains_branch_or_let(b)
                && !contains_unreduced_store(a)
                && !contains_unreduced_store(b)
        }
        VirExpr::Lt(a, b) | VirExpr::Le(a, b) | VirExpr::Gt(a, b) | VirExpr::Ge(a, b) => {
            !contains_branch_or_let(a)
                && !contains_branch_or_let(b)
                && !contains_unreduced_store(a)
                && !contains_unreduced_store(b)
        }
        VirExpr::IsVariant { expr, .. } => {
            !contains_branch_or_let(expr) && !contains_unreduced_store(expr)
        }
        VirExpr::Not(inner) => match inner.as_ref() {
            VirExpr::IsVariant { expr, .. } => {
                !contains_branch_or_let(expr) && !contains_unreduced_store(expr)
            }
            VirExpr::Select { .. }
            | VirExpr::Field { .. }
            | VirExpr::FnCall { .. }
            | VirExpr::CtorArg { .. } => {
                !contains_branch_or_let(inner) && !contains_unreduced_store(inner)
            }
            _ => false,
        },
        VirExpr::Select { .. }
        | VirExpr::Field { .. }
        | VirExpr::FnCall { .. }
        | VirExpr::CtorArg { .. } => !contains_branch_or_let(e) && !contains_unreduced_store(e),
        _ => false,
    }
}

pub(super) fn contains_unreduced_store(e: &VirExpr) -> bool {
    match e {
        VirExpr::Select { array, index } => {
            matches!(array.as_ref(), VirExpr::Store { .. })
                || contains_unreduced_store(array)
                || contains_unreduced_store(index)
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            matches!(array.as_ref(), VirExpr::Store { .. })
                || contains_unreduced_store(array)
                || contains_unreduced_store(len)
        }
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => contains_unreduced_store(a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => contains_unreduced_store(a) || contains_unreduced_store(b),
        VirExpr::Ite(c, t, el) => {
            contains_unreduced_store(c)
                || contains_unreduced_store(t)
                || contains_unreduced_store(el)
        }
        VirExpr::Let { val, body, .. } => {
            contains_unreduced_store(val) || contains_unreduced_store(body)
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            contains_unreduced_store(array)
                || contains_unreduced_store(index)
                || contains_unreduced_store(value)
        }
        VirExpr::StructUpdate { base, updates } => {
            contains_unreduced_store(base)
                || updates.iter().any(|(_, v)| contains_unreduced_store(v))
        }
        VirExpr::StructLit { fields, .. } => {
            fields.iter().any(|(_, v)| contains_unreduced_store(v))
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().any(contains_unreduced_store)
        }
        _ => false,
    }
}

pub(super) fn contains_branch_or_let(e: &VirExpr) -> bool {
    match e {
        VirExpr::Ite(_, _, _) | VirExpr::Let { .. } | VirExpr::ForallRange { .. } => true,
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => contains_branch_or_let(a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => contains_branch_or_let(a) || contains_branch_or_let(b),
        VirExpr::Select { array, index } => {
            contains_branch_or_let(array) || contains_branch_or_let(index)
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            contains_branch_or_let(array)
                || contains_branch_or_let(index)
                || contains_branch_or_let(value)
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            contains_branch_or_let(array) || contains_branch_or_let(len)
        }
        VirExpr::StructUpdate { base, updates } => {
            contains_branch_or_let(base) || updates.iter().any(|(_, v)| contains_branch_or_let(v))
        }
        VirExpr::StructLit { fields, .. } => {
            fields.iter().any(|(_, v)| contains_branch_or_let(v))
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().any(contains_branch_or_let)
        }
        _ => false,
    }
}

pub(super) fn find_first_ite_cond(formulas: &[VirExpr]) -> Option<(usize, VirExpr)> {
    for (idx, f) in formulas.iter().enumerate() {
        if let Some(cond) = find_ite_cond_in_expr(f) {
            return Some((idx, cond));
        }
    }
    None
}

pub(super) fn find_ite_cond_in_expr(e: &VirExpr) -> Option<VirExpr> {
    match e {
        VirExpr::Ite(c, _, _) => {
            // If condition itself contains an Ite (outside Let/Or/Implies), split it first
            find_ite_cond_in_expr(c).or_else(|| Some((**c).clone()))
        }
        // Never hoist an Ite condition out of Let/ForallRange (would escape bound vars) or Or/Implies branches
        VirExpr::Let { .. }
        | VirExpr::ForallRange { .. }
        | VirExpr::Or(_, _)
        | VirExpr::Implies(_, _) => None,
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => find_ite_cond_in_expr(a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b) => {
            find_ite_cond_in_expr(a).or_else(|| find_ite_cond_in_expr(b))
        }
        VirExpr::StructUpdate { base, updates } => find_ite_cond_in_expr(base)
            .or_else(|| updates.iter().find_map(|(_, v)| find_ite_cond_in_expr(v))),
        VirExpr::StructLit { fields, .. } => {
            fields.iter().find_map(|(_, v)| find_ite_cond_in_expr(v))
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().find_map(find_ite_cond_in_expr)
        }
        VirExpr::Select { array, index } => {
            find_ite_cond_in_expr(array).or_else(|| find_ite_cond_in_expr(index))
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => find_ite_cond_in_expr(array)
            .or_else(|| find_ite_cond_in_expr(index))
            .or_else(|| find_ite_cond_in_expr(value)),
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            find_ite_cond_in_expr(array).or_else(|| find_ite_cond_in_expr(len))
        }
        _ => None,
    }
}

pub(super) fn replace_first_ite(e: &VirExpr, take_then: bool) -> VirExpr {
    let mut done = false;
    replace_first_ite_rec(e, take_then, &mut done)
}

pub(super) fn replace_first_ite_rec(e: &VirExpr, take_then: bool, done: &mut bool) -> VirExpr {
    if *done {
        return e.clone();
    }
    match e {
        VirExpr::Ite(c, t, el) => {
            if find_ite_cond_in_expr(c).is_some() {
                let nc = replace_first_ite_rec(c, take_then, done);
                VirExpr::ite(nc, (**t).clone(), (**el).clone())
            } else {
                *done = true;
                if take_then {
                    (**t).clone()
                } else {
                    (**el).clone()
                }
            }
        }
        // Match find_ite_cond_in_expr: never descend into Let, ForallRange, Or, or Implies
        VirExpr::Let { .. }
        | VirExpr::ForallRange { .. }
        | VirExpr::Or(_, _)
        | VirExpr::Implies(_, _) => e.clone(),
        VirExpr::Neg(a) => VirExpr::Neg(Box::new(replace_first_ite_rec(a, take_then, done))),
        VirExpr::Not(a) => VirExpr::Not(Box::new(replace_first_ite_rec(a, take_then, done))),
        VirExpr::Field { base, field } => VirExpr::Field {
            base: Box::new(replace_first_ite_rec(base, take_then, done)),
            field: field.clone(),
        },
        VirExpr::IsVariant { expr, tag } => VirExpr::IsVariant {
            expr: Box::new(replace_first_ite_rec(expr, take_then, done)),
            tag: tag.clone(),
        },
        VirExpr::CtorArg { expr, tag, index } => VirExpr::CtorArg {
            expr: Box::new(replace_first_ite_rec(expr, take_then, done)),
            tag: tag.clone(),
            index: *index,
        },
        VirExpr::Add(a, b) => VirExpr::add(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Sub(a, b) => VirExpr::sub(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Mul(a, b) => VirExpr::mul(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::TDiv(a, b) => VirExpr::tdiv(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::TMod(a, b) => VirExpr::tmod(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::BitAnd(a, b) => VirExpr::BitAnd(
            Box::new(replace_first_ite_rec(a, take_then, done)),
            Box::new(replace_first_ite_rec(b, take_then, done)),
        ),
        VirExpr::BitOr(a, b) => VirExpr::BitOr(
            Box::new(replace_first_ite_rec(a, take_then, done)),
            Box::new(replace_first_ite_rec(b, take_then, done)),
        ),
        VirExpr::BitXor(a, b) => VirExpr::BitXor(
            Box::new(replace_first_ite_rec(a, take_then, done)),
            Box::new(replace_first_ite_rec(b, take_then, done)),
        ),
        VirExpr::Shl(a, b) => VirExpr::Shl(
            Box::new(replace_first_ite_rec(a, take_then, done)),
            Box::new(replace_first_ite_rec(b, take_then, done)),
        ),
        VirExpr::Shr(a, b) => VirExpr::Shr(
            Box::new(replace_first_ite_rec(a, take_then, done)),
            Box::new(replace_first_ite_rec(b, take_then, done)),
        ),
        VirExpr::Eq(a, b) => VirExpr::eq(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Ne(a, b) => VirExpr::ne(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Lt(a, b) => VirExpr::lt(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Le(a, b) => VirExpr::le(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Gt(a, b) => VirExpr::gt(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Ge(a, b) => VirExpr::ge(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::And(a, b) => VirExpr::and(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(replace_first_ite_rec(base, take_then, done)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), replace_first_ite_rec(v, take_then, done)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), replace_first_ite_rec(v, take_then, done)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args
                .iter()
                .map(|a| replace_first_ite_rec(a, take_then, done))
                .collect(),
        },
        VirExpr::Select { array, index } => VirExpr::Select {
            array: Box::new(replace_first_ite_rec(array, take_then, done)),
            index: Box::new(replace_first_ite_rec(index, take_then, done)),
        },
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::Store {
            array: Box::new(replace_first_ite_rec(array, take_then, done)),
            index: Box::new(replace_first_ite_rec(index, take_then, done)),
            value: Box::new(replace_first_ite_rec(value, take_then, done)),
        },
        VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
            array: Box::new(replace_first_ite_rec(array, take_then, done)),
            len: Box::new(replace_first_ite_rec(len, take_then, done)),
            target: *target,
        },
        VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
            array: Box::new(replace_first_ite_rec(array, take_then, done)),
            len: Box::new(replace_first_ite_rec(len, take_then, done)),
            field: field.clone(),
        },
        VirExpr::FnCall { name, args } => VirExpr::FnCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| replace_first_ite_rec(a, take_then, done))
                .collect(),
        },
        _ => e.clone(),
    }
}

pub(super) fn extract_useful_subst(a: &VirExpr, b: &VirExpr) -> Option<(String, VirExpr)> {
    match (a, b) {
        (VirExpr::Var(x), VirExpr::Int(c)) | (VirExpr::Int(c), VirExpr::Var(x)) => {
            Some((x.clone(), VirExpr::Int(c.clone())))
        }
        (VirExpr::Var(x), VirExpr::Var(y)) if x != y => {
            // Canonical orientation: replace lexicographically larger variable with smaller
            if x > y {
                Some((x.clone(), VirExpr::Var(y.clone())))
            } else {
                Some((y.clone(), VirExpr::Var(x.clone())))
            }
        }
        _ => None,
    }
}

pub(super) fn occurs_in(var: &str, expr: &VirExpr) -> bool {
    match expr {
        VirExpr::Var(v) => v == var,
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => occurs_in(var, a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => occurs_in(var, a) || occurs_in(var, b),
        VirExpr::Ite(c, t, e) => occurs_in(var, c) || occurs_in(var, t) || occurs_in(var, e),
        VirExpr::Let { name, val, body } => {
            occurs_in(var, val) || (name != var && occurs_in(var, body))
        }
        VirExpr::ForallRange {
            var: qv,
            lo,
            hi,
            body,
        } => occurs_in(var, lo) || occurs_in(var, hi) || (qv != var && occurs_in(var, body)),
        VirExpr::StructUpdate { base, updates } => {
            occurs_in(var, base) || updates.iter().any(|(_, v)| occurs_in(var, v))
        }
        VirExpr::StructLit { fields, .. } => fields.iter().any(|(_, v)| occurs_in(var, v)),
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().any(|a| occurs_in(var, a))
        }
        VirExpr::Select { array, index } => occurs_in(var, array) || occurs_in(var, index),
        VirExpr::Store {
            array,
            index,
            value,
        } => occurs_in(var, array) || occurs_in(var, index) || occurs_in(var, value),
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            occurs_in(var, array) || occurs_in(var, len)
        }
        _ => false,
    }
}

/// Returns true if `var` appears anywhere in `expr`, either free or as a binder.
pub(super) fn occurs_anywhere(var: &str, expr: &VirExpr) -> bool {
    match expr {
        VirExpr::Var(v) => v == var,
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => occurs_anywhere(var, a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => occurs_anywhere(var, a) || occurs_anywhere(var, b),
        VirExpr::Ite(c, t, e) => {
            occurs_anywhere(var, c) || occurs_anywhere(var, t) || occurs_anywhere(var, e)
        }
        VirExpr::Let { name, val, body } => {
            name == var || occurs_anywhere(var, val) || occurs_anywhere(var, body)
        }
        VirExpr::ForallRange {
            var: qv,
            lo,
            hi,
            body,
        } => {
            qv == var
                || occurs_anywhere(var, lo)
                || occurs_anywhere(var, hi)
                || occurs_anywhere(var, body)
        }
        VirExpr::StructUpdate { base, updates } => {
            occurs_anywhere(var, base) || updates.iter().any(|(_, v)| occurs_anywhere(var, v))
        }
        VirExpr::StructLit { fields, .. } => fields.iter().any(|(_, v)| occurs_anywhere(var, v)),
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().any(|a| occurs_anywhere(var, a))
        }
        VirExpr::Select { array, index } => {
            occurs_anywhere(var, array) || occurs_anywhere(var, index)
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            occurs_anywhere(var, array)
                || occurs_anywhere(var, index)
                || occurs_anywhere(var, value)
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            occurs_anywhere(var, array) || occurs_anywhere(var, len)
        }
        _ => false,
    }
}

/// Capture-avoiding simultaneous substitution over `VirExpr`.
pub(super) fn subst_capture_avoiding(expr: &VirExpr, subst: &HashMap<String, VirExpr>) -> VirExpr {
    if subst.is_empty() {
        return expr.clone();
    }
    match expr {
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Opaque(_) => expr.clone(),
        VirExpr::Var(name) => subst.get(name).cloned().unwrap_or_else(|| expr.clone()),
        VirExpr::Neg(a) => VirExpr::Neg(Box::new(subst_capture_avoiding(a, subst))),
        VirExpr::Not(a) => VirExpr::Not(Box::new(subst_capture_avoiding(a, subst))),
        VirExpr::Add(a, b) => VirExpr::add(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Sub(a, b) => VirExpr::sub(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Mul(a, b) => VirExpr::mul(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::TDiv(a, b) => VirExpr::tdiv(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::TMod(a, b) => VirExpr::tmod(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::BitAnd(a, b) => VirExpr::BitAnd(
            Box::new(subst_capture_avoiding(a, subst)),
            Box::new(subst_capture_avoiding(b, subst)),
        ),
        VirExpr::BitOr(a, b) => VirExpr::BitOr(
            Box::new(subst_capture_avoiding(a, subst)),
            Box::new(subst_capture_avoiding(b, subst)),
        ),
        VirExpr::BitXor(a, b) => VirExpr::BitXor(
            Box::new(subst_capture_avoiding(a, subst)),
            Box::new(subst_capture_avoiding(b, subst)),
        ),
        VirExpr::Shl(a, b) => VirExpr::Shl(
            Box::new(subst_capture_avoiding(a, subst)),
            Box::new(subst_capture_avoiding(b, subst)),
        ),
        VirExpr::Shr(a, b) => VirExpr::Shr(
            Box::new(subst_capture_avoiding(a, subst)),
            Box::new(subst_capture_avoiding(b, subst)),
        ),
        VirExpr::Eq(a, b) => VirExpr::eq(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Ne(a, b) => VirExpr::ne(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Lt(a, b) => VirExpr::lt(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Le(a, b) => VirExpr::le(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Gt(a, b) => VirExpr::gt(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Ge(a, b) => VirExpr::ge(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::And(a, b) => VirExpr::and(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Or(a, b) => VirExpr::or(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Implies(a, b) => VirExpr::implies(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Ite(c, t, e) => VirExpr::ite(
            subst_capture_avoiding(c, subst),
            subst_capture_avoiding(t, subst),
            subst_capture_avoiding(e, subst),
        ),
        VirExpr::Let { name, val, body } => {
            let new_val = subst_capture_avoiding(val, subst);
            let mut inner_subst = subst.clone();
            inner_subst.remove(name);
            if inner_subst.is_empty() {
                return VirExpr::Let {
                    name: name.clone(),
                    val: Box::new(new_val),
                    body: body.clone(),
                };
            }
            let would_capture = inner_subst
                .iter()
                .any(|(k, v)| occurs_in(k, body) && occurs_in(name, v));
            if would_capture {
                let mut idx = 0usize;
                let fresh = loop {
                    let cand = format!("__cap_{name}_{idx}");
                    if !occurs_anywhere(&cand, body)
                        && !inner_subst.contains_key(&cand)
                        && !inner_subst.values().any(|v| occurs_anywhere(&cand, v))
                    {
                        break cand;
                    }
                    idx += 1;
                };
                inner_subst.insert(name.clone(), VirExpr::Var(fresh.clone()));
                let new_body = subst_capture_avoiding(body, &inner_subst);
                VirExpr::Let {
                    name: fresh,
                    val: Box::new(new_val),
                    body: Box::new(new_body),
                }
            } else {
                let new_body = subst_capture_avoiding(body, &inner_subst);
                VirExpr::Let {
                    name: name.clone(),
                    val: Box::new(new_val),
                    body: Box::new(new_body),
                }
            }
        }
        VirExpr::Field { base, field } => VirExpr::Field {
            base: Box::new(subst_capture_avoiding(base, subst)),
            field: field.clone(),
        },
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(subst_capture_avoiding(base, subst)),
            updates: updates
                .iter()
                .map(|(f, v)| (f.clone(), subst_capture_avoiding(v, subst)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(f, v)| (f.clone(), subst_capture_avoiding(v, subst)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args
                .iter()
                .map(|a| subst_capture_avoiding(a, subst))
                .collect(),
        },
        VirExpr::IsVariant { expr, tag } => VirExpr::IsVariant {
            expr: Box::new(subst_capture_avoiding(expr, subst)),
            tag: tag.clone(),
        },
        VirExpr::CtorArg { expr, tag, index } => VirExpr::CtorArg {
            expr: Box::new(subst_capture_avoiding(expr, subst)),
            tag: tag.clone(),
            index: *index,
        },
        VirExpr::Select { array, index } => VirExpr::Select {
            array: Box::new(subst_capture_avoiding(array, subst)),
            index: Box::new(subst_capture_avoiding(index, subst)),
        },
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::Store {
            array: Box::new(subst_capture_avoiding(array, subst)),
            index: Box::new(subst_capture_avoiding(index, subst)),
            value: Box::new(subst_capture_avoiding(value, subst)),
        },
        VirExpr::ForallRange { var, lo, hi, body } => {
            let new_lo = subst_capture_avoiding(lo, subst);
            let new_hi = subst_capture_avoiding(hi, subst);
            let mut inner_subst = subst.clone();
            inner_subst.remove(var);
            if inner_subst.is_empty() {
                return VirExpr::ForallRange {
                    var: var.clone(),
                    lo: Box::new(new_lo),
                    hi: Box::new(new_hi),
                    body: body.clone(),
                };
            }
            let would_capture = inner_subst
                .iter()
                .any(|(k, v)| occurs_in(k, body) && occurs_in(var, v));
            if would_capture {
                let mut idx = 0usize;
                let fresh = loop {
                    let cand = format!("__qcap_{var}_{idx}");
                    if !occurs_anywhere(&cand, body)
                        && !inner_subst.contains_key(&cand)
                        && !inner_subst.values().any(|v| occurs_anywhere(&cand, v))
                    {
                        break cand;
                    }
                    idx += 1;
                };
                inner_subst.insert(var.clone(), VirExpr::Var(fresh.clone()));
                let new_body = subst_capture_avoiding(body, &inner_subst);
                VirExpr::ForallRange {
                    var: fresh,
                    lo: Box::new(new_lo),
                    hi: Box::new(new_hi),
                    body: Box::new(new_body),
                }
            } else {
                let new_body = subst_capture_avoiding(body, &inner_subst);
                VirExpr::ForallRange {
                    var: var.clone(),
                    lo: Box::new(new_lo),
                    hi: Box::new(new_hi),
                    body: Box::new(new_body),
                }
            }
        }
        VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
            array: Box::new(subst_capture_avoiding(array, subst)),
            len: Box::new(subst_capture_avoiding(len, subst)),
            target: *target,
        },
        VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
            array: Box::new(subst_capture_avoiding(array, subst)),
            len: Box::new(subst_capture_avoiding(len, subst)),
            field: field.clone(),
        },
        VirExpr::FnCall { name, args } => VirExpr::FnCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| subst_capture_avoiding(a, subst))
                .collect(),
        },
    }
}

pub(super) fn insert_var_subst(var_subst: &mut HashMap<String, VirExpr>, key: String, val: VirExpr) {
    let resolved = subst_capture_avoiding(&val, var_subst);
    let mut single = HashMap::new();
    single.insert(key.clone(), resolved.clone());
    for existing in var_subst.values_mut() {
        *existing = subst_capture_avoiding(existing, &single);
    }
    var_subst.insert(key, resolved);
}

pub(super) fn contains_opaque(expr: &VirExpr) -> bool {
    match expr {
        VirExpr::Opaque(_) => true,
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => contains_opaque(a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => contains_opaque(a) || contains_opaque(b),
        VirExpr::Ite(c, t, e) => contains_opaque(c) || contains_opaque(t) || contains_opaque(e),
        VirExpr::Let { val, body, .. } => contains_opaque(val) || contains_opaque(body),
        VirExpr::ForallRange { lo, hi, body, .. } => {
            contains_opaque(lo) || contains_opaque(hi) || contains_opaque(body)
        }
        VirExpr::StructUpdate { base, updates } => {
            contains_opaque(base) || updates.iter().any(|(_, v)| contains_opaque(v))
        }
        VirExpr::StructLit { fields, .. } => fields.iter().any(|(_, v)| contains_opaque(v)),
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().any(contains_opaque)
        }
        VirExpr::Select { array, index } => contains_opaque(array) || contains_opaque(index),
        VirExpr::Store {
            array,
            index,
            value,
        } => contains_opaque(array) || contains_opaque(index) || contains_opaque(value),
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            contains_opaque(array) || contains_opaque(len)
        }
        _ => false,
    }
}

pub(super) fn freshen_opaques(expr: &VirExpr, suffix: &str) -> VirExpr {
    match expr {
        VirExpr::Opaque(tag) => VirExpr::Opaque(format!("{tag}#{suffix}")),
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) => expr.clone(),
        VirExpr::Neg(a) => VirExpr::Neg(Box::new(freshen_opaques(a, suffix))),
        VirExpr::Not(a) => VirExpr::Not(Box::new(freshen_opaques(a, suffix))),
        VirExpr::Add(a, b) => VirExpr::add(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Sub(a, b) => VirExpr::sub(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Mul(a, b) => VirExpr::mul(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::TDiv(a, b) => {
            VirExpr::tdiv(freshen_opaques(a, suffix), freshen_opaques(b, suffix))
        }
        VirExpr::TMod(a, b) => {
            VirExpr::tmod(freshen_opaques(a, suffix), freshen_opaques(b, suffix))
        }
        VirExpr::BitAnd(a, b) => VirExpr::BitAnd(
            Box::new(freshen_opaques(a, suffix)),
            Box::new(freshen_opaques(b, suffix)),
        ),
        VirExpr::BitOr(a, b) => VirExpr::BitOr(
            Box::new(freshen_opaques(a, suffix)),
            Box::new(freshen_opaques(b, suffix)),
        ),
        VirExpr::BitXor(a, b) => VirExpr::BitXor(
            Box::new(freshen_opaques(a, suffix)),
            Box::new(freshen_opaques(b, suffix)),
        ),
        VirExpr::Shl(a, b) => VirExpr::Shl(
            Box::new(freshen_opaques(a, suffix)),
            Box::new(freshen_opaques(b, suffix)),
        ),
        VirExpr::Shr(a, b) => VirExpr::Shr(
            Box::new(freshen_opaques(a, suffix)),
            Box::new(freshen_opaques(b, suffix)),
        ),
        VirExpr::Eq(a, b) => VirExpr::eq(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Ne(a, b) => VirExpr::ne(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Lt(a, b) => VirExpr::lt(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Le(a, b) => VirExpr::le(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Gt(a, b) => VirExpr::gt(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Ge(a, b) => VirExpr::ge(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::And(a, b) => VirExpr::and(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Or(a, b) => VirExpr::or(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Implies(a, b) => {
            VirExpr::implies(freshen_opaques(a, suffix), freshen_opaques(b, suffix))
        }
        VirExpr::Ite(c, t, e) => VirExpr::ite(
            freshen_opaques(c, suffix),
            freshen_opaques(t, suffix),
            freshen_opaques(e, suffix),
        ),
        VirExpr::Let { name, val, body } => VirExpr::Let {
            name: name.clone(),
            val: Box::new(freshen_opaques(val, suffix)),
            body: Box::new(freshen_opaques(body, suffix)),
        },
        VirExpr::Field { base, field } => VirExpr::Field {
            base: Box::new(freshen_opaques(base, suffix)),
            field: field.clone(),
        },
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(freshen_opaques(base, suffix)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), freshen_opaques(v, suffix)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), freshen_opaques(v, suffix)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args.iter().map(|a| freshen_opaques(a, suffix)).collect(),
        },
        VirExpr::IsVariant { expr, tag } => VirExpr::IsVariant {
            expr: Box::new(freshen_opaques(expr, suffix)),
            tag: tag.clone(),
        },
        VirExpr::CtorArg { expr, tag, index } => VirExpr::CtorArg {
            expr: Box::new(freshen_opaques(expr, suffix)),
            tag: tag.clone(),
            index: *index,
        },
        VirExpr::Select { array, index } => VirExpr::Select {
            array: Box::new(freshen_opaques(array, suffix)),
            index: Box::new(freshen_opaques(index, suffix)),
        },
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::Store {
            array: Box::new(freshen_opaques(array, suffix)),
            index: Box::new(freshen_opaques(index, suffix)),
            value: Box::new(freshen_opaques(value, suffix)),
        },
        VirExpr::ForallRange { var, lo, hi, body } => VirExpr::ForallRange {
            var: var.clone(),
            lo: Box::new(freshen_opaques(lo, suffix)),
            hi: Box::new(freshen_opaques(hi, suffix)),
            body: Box::new(freshen_opaques(body, suffix)),
        },
        VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
            array: Box::new(freshen_opaques(array, suffix)),
            len: Box::new(freshen_opaques(len, suffix)),
            target: *target,
        },
        VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
            array: Box::new(freshen_opaques(array, suffix)),
            len: Box::new(freshen_opaques(len, suffix)),
            field: field.clone(),
        },
        VirExpr::FnCall { name, args } => VirExpr::FnCall {
            name: name.clone(),
            args: args.iter().map(|a| freshen_opaques(a, suffix)).collect(),
        },
    }
}

pub(super) fn and_all(exprs: Vec<VirExpr>) -> Option<VirExpr> {
    exprs.into_iter().reduce(VirExpr::and)
}

pub(super) fn implies_all(conds: &[VirExpr], body: VirExpr) -> VirExpr {
    if let Some(prem) = and_all(conds.to_vec()) {
        VirExpr::implies(prem, body)
    } else {
        body
    }
}

pub(super) fn has_nonlinear_or_branch(formulas: &[VirExpr], var: &str) -> bool {
    formulas.iter().any(|f| expr_has_nonlinear_with(f, var, false))
}

pub(super) fn expr_has_nonlinear_with(e: &VirExpr, var: &str, inside_nl: bool) -> bool {
    match e {
        VirExpr::Var(v) => inside_nl && v == var,
        VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b) => {
            expr_has_nonlinear_with(a, var, true) || expr_has_nonlinear_with(b, var, true)
        }
        VirExpr::Ite(c, t, el) => {
            expr_has_nonlinear_with(c, var, true)
                || expr_has_nonlinear_with(t, var, inside_nl)
                || expr_has_nonlinear_with(el, var, inside_nl)
        }
        VirExpr::Neg(a) | VirExpr::Not(a) | VirExpr::Field { base: a, .. } => {
            expr_has_nonlinear_with(a, var, inside_nl)
        }
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => {
            expr_has_nonlinear_with(a, var, inside_nl)
                || expr_has_nonlinear_with(b, var, inside_nl)
        }
        VirExpr::Let { name, val, body } => {
            expr_has_nonlinear_with(val, var, inside_nl)
                || (name != var && expr_has_nonlinear_with(body, var, inside_nl))
        }
        VirExpr::Select { array, index } => {
            expr_has_nonlinear_with(array, var, true) || expr_has_nonlinear_with(index, var, true)
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            expr_has_nonlinear_with(array, var, true)
                || expr_has_nonlinear_with(index, var, true)
                || expr_has_nonlinear_with(value, var, inside_nl)
        }
        VirExpr::ForallRange {
            var: qv,
            lo,
            hi,
            body,
        } => {
            expr_has_nonlinear_with(lo, var, true)
                || expr_has_nonlinear_with(hi, var, true)
                || (qv != var && expr_has_nonlinear_with(body, var, true))
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            expr_has_nonlinear_with(array, var, true) || expr_has_nonlinear_with(len, var, true)
        }
        VirExpr::IsVariant { expr, .. } | VirExpr::CtorArg { expr, .. } => {
            expr_has_nonlinear_with(expr, var, true)
        }
        VirExpr::FnCall { args, .. } => args.iter().any(|a| expr_has_nonlinear_with(a, var, true)),
        _ => false,
    }
}
