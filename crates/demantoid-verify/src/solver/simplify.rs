use super::*;

/// Simplification, constant folding, struct projection reduction, and linear additive cancellation.
pub fn simplify(expr: &VirExpr, bool_vars: &HashSet<String>) -> VirExpr {
    match expr {
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) | VirExpr::Opaque(_) => {
            expr.clone()
        }
        VirExpr::Neg(a) => match simplify(a, bool_vars) {
            VirExpr::Int(n) => VirExpr::Int(-n),
            VirExpr::Neg(inner) => *inner,
            other => VirExpr::Neg(Box::new(other)),
        },
        VirExpr::Not(a) => match simplify(a, bool_vars) {
            VirExpr::Bool(b) => VirExpr::Bool(!b),
            VirExpr::Not(inner) => *inner,
            VirExpr::Eq(x, y) => simplify(&VirExpr::ne(*x, *y), bool_vars),
            VirExpr::Ne(x, y) => simplify(&VirExpr::eq(*x, *y), bool_vars),
            VirExpr::Lt(x, y) => simplify(&VirExpr::ge(*x, *y), bool_vars),
            VirExpr::Le(x, y) => simplify(&VirExpr::gt(*x, *y), bool_vars),
            VirExpr::Gt(x, y) => simplify(&VirExpr::le(*x, *y), bool_vars),
            VirExpr::Ge(x, y) => simplify(&VirExpr::lt(*x, *y), bool_vars),
            VirExpr::And(x, y) => simplify(&VirExpr::or(VirExpr::not(*x), VirExpr::not(*y)), bool_vars),
            VirExpr::Or(x, y) => simplify(&VirExpr::and(VirExpr::not(*x), VirExpr::not(*y)), bool_vars),
            VirExpr::Implies(x, y) => simplify(&VirExpr::and(*x, VirExpr::not(*y)), bool_vars),
            VirExpr::Ite(c, t, e) => simplify(&VirExpr::ite(*c, VirExpr::not(*t), VirExpr::not(*e)), bool_vars),
            other => VirExpr::not(other),
        },
        VirExpr::Add(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            simplify_additive_sum(VirExpr::add(sa, sb))
        }
        VirExpr::Sub(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            simplify_additive_sum(VirExpr::sub(sa, sb))
        }
        VirExpr::Mul(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            match (sa, sb) {
                (VirExpr::Int(x), VirExpr::Int(y)) => VirExpr::Int(&x * &y),
                (VirExpr::Int(x), _) if x.is_zero() => VirExpr::Int(BigInt::zero()),
                (_, VirExpr::Int(y)) if y.is_zero() => VirExpr::Int(BigInt::zero()),
                (VirExpr::Int(x), y) if x.is_one() => y,
                (x, VirExpr::Int(y)) if y.is_one() => x,
                (VirExpr::Int(x), y) if x == BigInt::from_i64(-1) => simplify(&VirExpr::Neg(Box::new(y)), bool_vars),
                (x, VirExpr::Int(y)) if y == BigInt::from_i64(-1) => simplify(&VirExpr::Neg(Box::new(x)), bool_vars),
                (x, y) => VirExpr::mul(x, y),
            }
        }
        VirExpr::TDiv(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            match (&sa, &sb) {
                (VirExpr::Int(x), VirExpr::Int(y)) if !y.is_zero() => VirExpr::Int(x.tdiv(y)),
                (_, VirExpr::Int(y)) if y.is_one() => sa,
                (_, VirExpr::Int(y)) if *y == BigInt::from_i64(-1) => {
                    simplify(&VirExpr::Neg(Box::new(sa)), bool_vars)
                }
                (VirExpr::Int(x), VirExpr::Int(y)) if x.is_zero() && !y.is_zero() => {
                    VirExpr::Int(BigInt::zero())
                }
                _ => VirExpr::tdiv(sa, sb),
            }
        }
        VirExpr::TMod(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            match (&sa, &sb) {
                (VirExpr::Int(x), VirExpr::Int(y)) if !y.is_zero() => VirExpr::Int(x.tmod(y)),
                (_, VirExpr::Int(y)) if y.is_one() || *y == BigInt::from_i64(-1) => {
                    VirExpr::Int(BigInt::zero())
                }
                _ => VirExpr::tmod(sa, sb),
            }
        }
        VirExpr::BitAnd(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                if let Some(res) = x.bit_and_nonneg(y) {
                    return VirExpr::Int(res);
                }
            }
            VirExpr::BitAnd(Box::new(sa), Box::new(sb))
        }
        VirExpr::BitOr(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                if let Some(res) = x.bit_or_nonneg(y) {
                    return VirExpr::Int(res);
                }
            }
            VirExpr::BitOr(Box::new(sa), Box::new(sb))
        }
        VirExpr::BitXor(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if sa == sb {
                return VirExpr::Int(BigInt::zero());
            }
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                if let Some(res) = x.bit_xor_nonneg(y) {
                    return VirExpr::Int(res);
                }
            }
            VirExpr::BitXor(Box::new(sa), Box::new(sb))
        }
        VirExpr::Shl(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                if !x.is_neg() {
                    if let Some(k) = y.to_u64() {
                        if k == 0 {
                            return sa;
                        } else if k < 64 {
                            let shifted = x * &BigInt::pow2(k as u32);
                            if shifted <= i64_max() {
                                return VirExpr::Int(shifted);
                            }
                        }
                    }
                }
            }
            VirExpr::Shl(Box::new(sa), Box::new(sb))
        }
        VirExpr::Shr(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                if !x.is_neg() {
                    if let Some(k) = y.to_u64() {
                        if k < 64 {
                            return VirExpr::Int(x.tdiv(&BigInt::pow2(k as u32)));
                        }
                    }
                }
            }
            VirExpr::Shr(Box::new(sa), Box::new(sb))
        }
        VirExpr::Eq(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if sa == sb {
                return VirExpr::Bool(true);
            }
            match (sa, sb) {
                (VirExpr::Int(x), VirExpr::Int(y)) => VirExpr::Bool(x == y),
                (VirExpr::Bool(x), VirExpr::Bool(y)) => VirExpr::Bool(x == y),
                (VirExpr::Bool(true), x) | (x, VirExpr::Bool(true)) => x,
                (VirExpr::Bool(false), x) | (x, VirExpr::Bool(false)) => {
                    simplify(&VirExpr::not(x), bool_vars)
                }
                (
                    VirExpr::Ctor { tag: t1, args: a1 },
                    VirExpr::Ctor { tag: t2, args: a2 },
                ) => {
                    if t1 != t2 || a1.len() != a2.len() {
                        VirExpr::Bool(false)
                    } else if a1.is_empty() {
                        VirExpr::Bool(true)
                    } else {
                        let conj = a1
                            .into_iter()
                            .zip(a2)
                            .map(|(x, y)| VirExpr::eq(x, y))
                            .reduce(VirExpr::and)
                            .unwrap();
                        simplify(&conj, bool_vars)
                    }
                }
                (x, VirExpr::Ctor { tag, args }) | (VirExpr::Ctor { tag, args }, x)
                    if !matches!(x, VirExpr::Ite(_, _, _) | VirExpr::Let { .. }) =>
                {
                    let mut cond = VirExpr::is_variant(x.clone(), tag.clone());
                    for (idx, arg) in args.into_iter().enumerate() {
                        cond = VirExpr::and(
                            cond,
                            VirExpr::eq(VirExpr::ctor_arg(x.clone(), tag.clone(), idx), arg),
                        );
                    }
                    simplify(&cond, bool_vars)
                }
                (x, y) => VirExpr::eq(x, y),
            }
        }
        VirExpr::Ne(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if sa == sb {
                return VirExpr::Bool(false);
            }
            match (sa, sb) {
                (VirExpr::Int(x), VirExpr::Int(y)) => VirExpr::Bool(x != y),
                (VirExpr::Bool(x), VirExpr::Bool(y)) => VirExpr::Bool(x != y),
                (VirExpr::Bool(true), x) | (x, VirExpr::Bool(true)) => {
                    simplify(&VirExpr::not(x), bool_vars)
                }
                (VirExpr::Bool(false), x) | (x, VirExpr::Bool(false)) => x,
                (
                    VirExpr::Ctor { tag: t1, args: a1 },
                    VirExpr::Ctor { tag: t2, args: a2 },
                ) => {
                    if t1 != t2 || a1.len() != a2.len() {
                        VirExpr::Bool(true)
                    } else if a1.is_empty() {
                        VirExpr::Bool(false)
                    } else {
                        let disj = a1
                            .into_iter()
                            .zip(a2)
                            .map(|(x, y)| VirExpr::ne(x, y))
                            .reduce(VirExpr::or)
                            .unwrap();
                        simplify(&disj, bool_vars)
                    }
                }
                (x, VirExpr::Ctor { tag, args }) | (VirExpr::Ctor { tag, args }, x)
                    if !matches!(x, VirExpr::Ite(_, _, _) | VirExpr::Let { .. }) =>
                {
                    let mut disj = VirExpr::not(VirExpr::is_variant(x.clone(), tag.clone()));
                    for (idx, arg) in args.into_iter().enumerate() {
                        disj = VirExpr::or(
                            disj,
                            VirExpr::ne(VirExpr::ctor_arg(x.clone(), tag.clone(), idx), arg),
                        );
                    }
                    simplify(&disj, bool_vars)
                }
                (x, y) => VirExpr::ne(x, y),
            }
        }
        VirExpr::Lt(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                return VirExpr::Bool(x < y);
            }
            if sa == sb {
                return VirExpr::Bool(false);
            }
            VirExpr::lt(sa, sb)
        }
        VirExpr::Le(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                return VirExpr::Bool(x <= y);
            }
            if sa == sb {
                return VirExpr::Bool(true);
            }
            VirExpr::le(sa, sb)
        }
        VirExpr::Gt(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                return VirExpr::Bool(x > y);
            }
            if sa == sb {
                return VirExpr::Bool(false);
            }
            VirExpr::gt(sa, sb)
        }
        VirExpr::Ge(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                return VirExpr::Bool(x >= y);
            }
            if sa == sb {
                return VirExpr::Bool(true);
            }
            VirExpr::ge(sa, sb)
        }
        VirExpr::And(a, b) => {
            let sa = simplify(a, bool_vars);
            if sa == VirExpr::Bool(false) {
                return VirExpr::Bool(false);
            }
            let sb = simplify(b, bool_vars);
            match (sa, sb) {
                (VirExpr::Bool(true), x) | (x, VirExpr::Bool(true)) => x,
                (_, VirExpr::Bool(false)) => VirExpr::Bool(false),
                (x, y) if x == y => x,
                (x, y) => VirExpr::and(x, y),
            }
        }
        VirExpr::Or(a, b) => {
            let sa = simplify(a, bool_vars);
            if sa == VirExpr::Bool(true) {
                return VirExpr::Bool(true);
            }
            let sb = simplify(b, bool_vars);
            match (sa, sb) {
                (VirExpr::Bool(false), x) | (x, VirExpr::Bool(false)) => x,
                (_, VirExpr::Bool(true)) => VirExpr::Bool(true),
                (x, y) if x == y => x,
                (x, y) => VirExpr::or(x, y),
            }
        }
        VirExpr::Implies(a, b) => {
            let sa = simplify(a, bool_vars);
            if sa == VirExpr::Bool(false) {
                return VirExpr::Bool(true);
            }
            let sb = simplify(b, bool_vars);
            match (sa, sb) {
                (VirExpr::Bool(true), q) => q,
                (_, VirExpr::Bool(true)) => VirExpr::Bool(true),
                (p, VirExpr::Bool(false)) => simplify(&VirExpr::not(p), bool_vars),
                (p, q) if p == q => VirExpr::Bool(true),
                (p, q) => VirExpr::implies(p, q),
            }
        }
        VirExpr::Ite(c, t, e) => {
            let sc = simplify(c, bool_vars);
            match sc {
                VirExpr::Bool(true) => simplify(t, bool_vars),
                VirExpr::Bool(false) => simplify(e, bool_vars),
                other_c => {
                    let st = simplify(t, bool_vars);
                    let se = simplify(e, bool_vars);
                    if st == se {
                        return st;
                    }
                    match (&st, &se) {
                        (VirExpr::Bool(true), VirExpr::Bool(false)) => other_c,
                        (VirExpr::Bool(false), VirExpr::Bool(true)) => {
                            simplify(&VirExpr::not(other_c), bool_vars)
                        }
                        _ => VirExpr::ite(other_c, st, se),
                    }
                }
            }
        }
        VirExpr::Let { name, val, body } => {
            let sv = simplify(val, bool_vars);
            if is_simple_subst_expr(&sv, bool_vars) {
                let mut subst = HashMap::new();
                subst.insert(name.clone(), sv);
                simplify(&subst_capture_avoiding(body, &subst), bool_vars)
            } else {
                let sb = simplify(body, bool_vars);
                if !occurs_in(name, &sb) {
                    sb
                } else {
                    VirExpr::Let {
                        name: name.clone(),
                        val: Box::new(sv),
                        body: Box::new(sb),
                    }
                }
            }
        }
        VirExpr::Field { base, field } => {
            let sb = simplify(base, bool_vars);
            match sb {
                VirExpr::StructUpdate {
                    base: inner,
                    updates,
                } => {
                    for (fname, fval) in updates.into_iter().rev() {
                        if fname == *field {
                            return simplify(&fval, bool_vars);
                        }
                    }
                    simplify(
                        &VirExpr::Field {
                            base: inner,
                            field: field.clone(),
                        },
                        bool_vars,
                    )
                }
                VirExpr::StructLit { name, fields } => {
                    for (fname, fval) in fields.iter().rev() {
                        if fname == field {
                            return simplify(fval, bool_vars);
                        }
                    }
                    VirExpr::Field {
                        base: Box::new(VirExpr::StructLit { name, fields }),
                        field: field.clone(),
                    }
                }
                VirExpr::Store { array, .. } if field == "size" || field == "len" => simplify(
                    &VirExpr::Field {
                        base: array,
                        field: field.clone(),
                    },
                    bool_vars,
                ),
                VirExpr::Ite(c, t, e) => simplify(
                    &VirExpr::ite(
                        *c,
                        VirExpr::Field {
                            base: t,
                            field: field.clone(),
                        },
                        VirExpr::Field {
                            base: e,
                            field: field.clone(),
                        },
                    ),
                    bool_vars,
                ),
                VirExpr::Let { name, val, body } => simplify(
                    &VirExpr::Let {
                        name,
                        val,
                        body: Box::new(VirExpr::Field {
                            base: body,
                            field: field.clone(),
                        }),
                    },
                    bool_vars,
                ),
                other => VirExpr::Field {
                    base: Box::new(other),
                    field: field.clone(),
                },
            }
        }
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(simplify(base, bool_vars)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), simplify(v, bool_vars)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), simplify(v, bool_vars)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args.iter().map(|a| simplify(a, bool_vars)).collect(),
        },
        VirExpr::IsVariant { expr, tag } => {
            let se = simplify(expr, bool_vars);
            match se {
                VirExpr::Ctor { tag: t1, .. } => VirExpr::Bool(t1 == *tag),
                VirExpr::Ite(c, t, e) => simplify(
                    &VirExpr::ite(
                        *c,
                        VirExpr::is_variant(*t, tag.clone()),
                        VirExpr::is_variant(*e, tag.clone()),
                    ),
                    bool_vars,
                ),
                VirExpr::Let { name, val, body } => simplify(
                    &VirExpr::Let {
                        name,
                        val,
                        body: Box::new(VirExpr::is_variant(*body, tag.clone())),
                    },
                    bool_vars,
                ),
                other => VirExpr::is_variant(other, tag.clone()),
            }
        }
        VirExpr::CtorArg { expr, tag, index } => {
            let se = simplify(expr, bool_vars);
            match se {
                VirExpr::Ctor { tag: t1, mut args } if t1 == *tag && *index < args.len() => {
                    simplify(&args.swap_remove(*index), bool_vars)
                }
                VirExpr::Ite(c, t, e) => simplify(
                    &VirExpr::ite(
                        *c,
                        VirExpr::ctor_arg(*t, tag.clone(), *index),
                        VirExpr::ctor_arg(*e, tag.clone(), *index),
                    ),
                    bool_vars,
                ),
                VirExpr::Let { name, val, body } => simplify(
                    &VirExpr::Let {
                        name,
                        val,
                        body: Box::new(VirExpr::ctor_arg(*body, tag.clone(), *index)),
                    },
                    bool_vars,
                ),
                other => VirExpr::ctor_arg(other, tag.clone(), *index),
            }
        }
        VirExpr::Select { array, index } => {
            let sa = simplify(array, bool_vars);
            let si = simplify(index, bool_vars);
            match sa {
                VirExpr::Store {
                    array: inner,
                    index: wi,
                    value: wv,
                } => {
                    if *wi == si {
                        simplify(&wv, bool_vars)
                    } else {
                        VirExpr::select(VirExpr::store(*inner, *wi, *wv), si)
                    }
                }
                VirExpr::Ite(c, t, e) => simplify(
                    &VirExpr::ite(
                        *c,
                        VirExpr::select(*t, si.clone()),
                        VirExpr::select(*e, si),
                    ),
                    bool_vars,
                ),
                VirExpr::Let { name, val, body } => simplify(
                    &VirExpr::Let {
                        name,
                        val,
                        body: Box::new(VirExpr::select(*body, si)),
                    },
                    bool_vars,
                ),
                other => VirExpr::select(other, si),
            }
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::store(
            simplify(array, bool_vars),
            simplify(index, bool_vars),
            simplify(value, bool_vars),
        ),
        VirExpr::ForallRange { var, lo, hi, body } => {
            let slo = simplify(lo, bool_vars);
            let shi = simplify(hi, bool_vars);
            if let (VirExpr::Int(a), VirExpr::Int(b)) = (&slo, &shi) {
                if a >= b {
                    return VirExpr::Bool(true);
                }
            }
            if slo == shi {
                return VirExpr::Bool(true);
            }
            let sb = if bool_vars.contains(var) {
                let mut inner_bv = bool_vars.clone();
                inner_bv.remove(var);
                simplify(body, &inner_bv)
            } else {
                simplify(body, bool_vars)
            };
            if sb == VirExpr::Bool(true) {
                return VirExpr::Bool(true);
            }
            VirExpr::ForallRange {
                var: var.clone(),
                lo: Box::new(slo),
                hi: Box::new(shi),
                body: Box::new(sb),
            }
        }
        VirExpr::CountBool { array, len, target } => {
            let sa = simplify(array, bool_vars);
            let sl = simplify(len, bool_vars);
            match sa {
                VirExpr::Ite(c, t, e) => simplify(
                    &VirExpr::ite(
                        *c,
                        VirExpr::CountBool {
                            array: t,
                            len: Box::new(sl.clone()),
                            target: *target,
                        },
                        VirExpr::CountBool {
                            array: e,
                            len: Box::new(sl),
                            target: *target,
                        },
                    ),
                    bool_vars,
                ),
                other => VirExpr::CountBool {
                    array: Box::new(other),
                    len: Box::new(sl),
                    target: *target,
                },
            }
        }
        VirExpr::SeqSum { array, len, field } => {
            let sa = simplify(array, bool_vars);
            let sl = simplify(len, bool_vars);
            match sa {
                VirExpr::Ite(c, t, e) => simplify(
                    &VirExpr::ite(
                        *c,
                        VirExpr::SeqSum {
                            array: t,
                            len: Box::new(sl.clone()),
                            field: field.clone(),
                        },
                        VirExpr::SeqSum {
                            array: e,
                            len: Box::new(sl),
                            field: field.clone(),
                        },
                    ),
                    bool_vars,
                ),
                other => VirExpr::SeqSum {
                    array: Box::new(other),
                    len: Box::new(sl),
                    field: field.clone(),
                },
            }
        }
        VirExpr::FnCall { name, args } => VirExpr::FnCall {
            name: name.clone(),
            args: args.iter().map(|a| simplify(a, bool_vars)).collect(),
        },
    }
}

/// Rewrite the first `Select(Store(a, i, v), j)` (outside `ForallRange` bodies) via McCarthy ROW:
/// `Select(Store(a, i, v), j)` -> `Ite(Eq(i, j), v, Select(a, j))`.
pub(super) fn rewrite_one_select_store(expr: &VirExpr) -> Option<VirExpr> {
    let mut done = false;
    let out = rewrite_one_select_store_rec(expr, &mut done);
    if done {
        Some(out)
    } else {
        None
    }
}

pub(super) fn rewrite_one_select_store_rec(expr: &VirExpr, done: &mut bool) -> VirExpr {
    if *done {
        return expr.clone();
    }
    match expr {
        VirExpr::Select { array, index } => {
            if let VirExpr::Store {
                array: inner,
                index: wi,
                value: wv,
            } = array.as_ref()
            {
                *done = true;
                return VirExpr::ite(
                    VirExpr::eq((**wi).clone(), (**index).clone()),
                    (**wv).clone(),
                    VirExpr::select((**inner).clone(), (**index).clone()),
                );
            }
            let na = rewrite_one_select_store_rec(array, done);
            let ni = rewrite_one_select_store_rec(index, done);
            VirExpr::select(na, ni)
        }
        VirExpr::ForallRange { .. } => expr.clone(),
        VirExpr::Neg(a) => VirExpr::Neg(Box::new(rewrite_one_select_store_rec(a, done))),
        VirExpr::Not(a) => VirExpr::Not(Box::new(rewrite_one_select_store_rec(a, done))),
        VirExpr::Field { base, field } => VirExpr::Field {
            base: Box::new(rewrite_one_select_store_rec(base, done)),
            field: field.clone(),
        },
        VirExpr::IsVariant { expr: a, tag } => VirExpr::IsVariant {
            expr: Box::new(rewrite_one_select_store_rec(a, done)),
            tag: tag.clone(),
        },
        VirExpr::CtorArg {
            expr: a,
            tag,
            index,
        } => VirExpr::CtorArg {
            expr: Box::new(rewrite_one_select_store_rec(a, done)),
            tag: tag.clone(),
            index: *index,
        },
        VirExpr::Add(a, b) => VirExpr::add(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Sub(a, b) => VirExpr::sub(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Mul(a, b) => VirExpr::mul(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::TDiv(a, b) => VirExpr::tdiv(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::TMod(a, b) => VirExpr::tmod(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::BitAnd(a, b) => VirExpr::BitAnd(
            Box::new(rewrite_one_select_store_rec(a, done)),
            Box::new(rewrite_one_select_store_rec(b, done)),
        ),
        VirExpr::BitOr(a, b) => VirExpr::BitOr(
            Box::new(rewrite_one_select_store_rec(a, done)),
            Box::new(rewrite_one_select_store_rec(b, done)),
        ),
        VirExpr::BitXor(a, b) => VirExpr::BitXor(
            Box::new(rewrite_one_select_store_rec(a, done)),
            Box::new(rewrite_one_select_store_rec(b, done)),
        ),
        VirExpr::Shl(a, b) => VirExpr::Shl(
            Box::new(rewrite_one_select_store_rec(a, done)),
            Box::new(rewrite_one_select_store_rec(b, done)),
        ),
        VirExpr::Shr(a, b) => VirExpr::Shr(
            Box::new(rewrite_one_select_store_rec(a, done)),
            Box::new(rewrite_one_select_store_rec(b, done)),
        ),
        VirExpr::Eq(a, b) => VirExpr::eq(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Ne(a, b) => VirExpr::ne(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Lt(a, b) => VirExpr::lt(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Le(a, b) => VirExpr::le(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Gt(a, b) => VirExpr::gt(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Ge(a, b) => VirExpr::ge(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::And(a, b) => VirExpr::and(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Or(a, b) => VirExpr::or(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Implies(a, b) => VirExpr::implies(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Ite(c, t, e) => VirExpr::ite(
            rewrite_one_select_store_rec(c, done),
            rewrite_one_select_store_rec(t, done),
            rewrite_one_select_store_rec(e, done),
        ),
        VirExpr::Let { name, val, body } => VirExpr::Let {
            name: name.clone(),
            val: Box::new(rewrite_one_select_store_rec(val, done)),
            body: Box::new(rewrite_one_select_store_rec(body, done)),
        },
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::store(
            rewrite_one_select_store_rec(array, done),
            rewrite_one_select_store_rec(index, done),
            rewrite_one_select_store_rec(value, done),
        ),
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(rewrite_one_select_store_rec(base, done)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), rewrite_one_select_store_rec(v, done)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), rewrite_one_select_store_rec(v, done)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args
                .iter()
                .map(|a| rewrite_one_select_store_rec(a, done))
                .collect(),
        },
        VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
            array: Box::new(rewrite_one_select_store_rec(array, done)),
            len: Box::new(rewrite_one_select_store_rec(len, done)),
            target: *target,
        },
        VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
            array: Box::new(rewrite_one_select_store_rec(array, done)),
            len: Box::new(rewrite_one_select_store_rec(len, done)),
            field: field.clone(),
        },
        VirExpr::FnCall { name, args } => VirExpr::FnCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| rewrite_one_select_store_rec(a, done))
                .collect(),
        },
        _ => expr.clone(),
    }
}

pub(super) fn collect_select_indices_for_array(
    expr: &VirExpr,
    target_arr: &VirExpr,
    out: &mut Vec<VirExpr>,
) {
    match expr {
        VirExpr::Select { array, index } => {
            if array.as_ref() == target_arr && !contains_branch_or_let(index)
                && !out.contains(index.as_ref()) {
                    out.push((**index).clone());
                }
            collect_select_indices_for_array(array, target_arr, out);
            collect_select_indices_for_array(index, target_arr, out);
        }
        VirExpr::ForallRange { .. } => {}
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => {
            collect_select_indices_for_array(a, target_arr, out);
        }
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
        | VirExpr::Implies(a, b) => {
            collect_select_indices_for_array(a, target_arr, out);
            collect_select_indices_for_array(b, target_arr, out);
        }
        VirExpr::Ite(c, t, e) => {
            collect_select_indices_for_array(c, target_arr, out);
            collect_select_indices_for_array(t, target_arr, out);
            collect_select_indices_for_array(e, target_arr, out);
        }
        VirExpr::Let { val, .. } => {
            collect_select_indices_for_array(val, target_arr, out);
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            collect_select_indices_for_array(array, target_arr, out);
            collect_select_indices_for_array(index, target_arr, out);
            collect_select_indices_for_array(value, target_arr, out);
        }
        VirExpr::StructUpdate { base, updates } => {
            collect_select_indices_for_array(base, target_arr, out);
            for (_, v) in updates {
                collect_select_indices_for_array(v, target_arr, out);
            }
        }
        VirExpr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_select_indices_for_array(v, target_arr, out);
            }
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            for a in args {
                collect_select_indices_for_array(a, target_arr, out);
            }
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            collect_select_indices_for_array(array, target_arr, out);
            collect_select_indices_for_array(len, target_arr, out);
        }
        _ => {}
    }
}

pub(super) fn collect_count_bool_terms(expr: &VirExpr, out: &mut Vec<VirExpr>) {
    match expr {
        VirExpr::CountBool { array, len, .. } => {
            if !contains_branch_or_let(expr) {
                out.push(expr.clone());
            }
            collect_count_bool_terms(array, out);
            collect_count_bool_terms(len, out);
        }
        VirExpr::ForallRange { .. } => {}
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => collect_count_bool_terms(a, out),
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
        | VirExpr::Implies(a, b) => {
            collect_count_bool_terms(a, out);
            collect_count_bool_terms(b, out);
        }
        VirExpr::Ite(c, t, e) => {
            collect_count_bool_terms(c, out);
            collect_count_bool_terms(t, out);
            collect_count_bool_terms(e, out);
        }
        VirExpr::Let { val, .. } => {
            collect_count_bool_terms(val, out);
        }
        VirExpr::Select { array, index } => {
            collect_count_bool_terms(array, out);
            collect_count_bool_terms(index, out);
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            collect_count_bool_terms(array, out);
            collect_count_bool_terms(index, out);
            collect_count_bool_terms(value, out);
        }
        VirExpr::SeqSum { array, len, .. } => {
            collect_count_bool_terms(array, out);
            collect_count_bool_terms(len, out);
        }
        VirExpr::StructUpdate { base, updates } => {
            collect_count_bool_terms(base, out);
            for (_, v) in updates {
                collect_count_bool_terms(v, out);
            }
        }
        VirExpr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_count_bool_terms(v, out);
            }
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            for a in args {
                collect_count_bool_terms(a, out);
            }
        }
        _ => {}
    }
}

pub(super) fn collect_seq_sum_terms(expr: &VirExpr, out: &mut Vec<VirExpr>) {
    match expr {
        VirExpr::SeqSum { array, len, .. } => {
            if !contains_branch_or_let(expr) {
                out.push(expr.clone());
            }
            collect_seq_sum_terms(array, out);
            collect_seq_sum_terms(len, out);
        }
        VirExpr::ForallRange { .. } => {}
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => collect_seq_sum_terms(a, out),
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
        | VirExpr::Implies(a, b) => {
            collect_seq_sum_terms(a, out);
            collect_seq_sum_terms(b, out);
        }
        VirExpr::Ite(c, t, e) => {
            collect_seq_sum_terms(c, out);
            collect_seq_sum_terms(t, out);
            collect_seq_sum_terms(e, out);
        }
        VirExpr::Let { val, .. } => {
            collect_seq_sum_terms(val, out);
        }
        VirExpr::Select { array, index } => {
            collect_seq_sum_terms(array, out);
            collect_seq_sum_terms(index, out);
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            collect_seq_sum_terms(array, out);
            collect_seq_sum_terms(index, out);
            collect_seq_sum_terms(value, out);
        }
        VirExpr::CountBool { array, len, .. } => {
            collect_seq_sum_terms(array, out);
            collect_seq_sum_terms(len, out);
        }
        VirExpr::StructUpdate { base, updates } => {
            collect_seq_sum_terms(base, out);
            for (_, v) in updates {
                collect_seq_sum_terms(v, out);
            }
        }
        VirExpr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_seq_sum_terms(v, out);
            }
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            for a in args {
                collect_seq_sum_terms(a, out);
            }
        }
        _ => {}
    }
}

pub(super) fn collect_forall_ground_terms(
    expr: &VirExpr,
    bool_vars: &HashSet<String>,
    seen: &mut HashSet<VirExpr>,
    out: &mut Vec<VirExpr>,
) {
    match expr {
        VirExpr::ForallRange { .. } => {}
        VirExpr::Select { array, index } => {
            if !contains_branch_or_let(index) && !is_bool_expr(index, bool_vars)
                && seen.insert((**index).clone()) {
                    out.push((**index).clone());
                }
            collect_forall_ground_terms(array, bool_vars, seen, out);
            collect_forall_ground_terms(index, bool_vars, seen, out);
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            if !contains_branch_or_let(index) && !is_bool_expr(index, bool_vars)
                && seen.insert((**index).clone()) {
                    out.push((**index).clone());
                }
            collect_forall_ground_terms(array, bool_vars, seen, out);
            collect_forall_ground_terms(index, bool_vars, seen, out);
            collect_forall_ground_terms(value, bool_vars, seen, out);
        }
        VirExpr::Var(v) if v.starts_with("__sk_") => {
            if seen.insert(expr.clone()) {
                out.push(expr.clone());
            }
        }
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => {
            collect_forall_ground_terms(a, bool_vars, seen, out);
        }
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
        | VirExpr::Implies(a, b) => {
            collect_forall_ground_terms(a, bool_vars, seen, out);
            collect_forall_ground_terms(b, bool_vars, seen, out);
        }
        VirExpr::Ite(c, t, e) => {
            collect_forall_ground_terms(c, bool_vars, seen, out);
            collect_forall_ground_terms(t, bool_vars, seen, out);
            collect_forall_ground_terms(e, bool_vars, seen, out);
        }
        VirExpr::Let { val, .. } => {
            collect_forall_ground_terms(val, bool_vars, seen, out);
        }
        VirExpr::StructUpdate { base, updates } => {
            collect_forall_ground_terms(base, bool_vars, seen, out);
            for (_, v) in updates {
                collect_forall_ground_terms(v, bool_vars, seen, out);
            }
        }
        VirExpr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_forall_ground_terms(v, bool_vars, seen, out);
            }
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            for a in args {
                collect_forall_ground_terms(a, bool_vars, seen, out);
            }
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            collect_forall_ground_terms(array, bool_vars, seen, out);
            collect_forall_ground_terms(len, bool_vars, seen, out);
        }
        _ => {}
    }
}

/// Collect additive terms (`Add`/`Sub`/`Neg`/`Int * term`) and cancel identical subterms
/// (so `(lo - lo + 1)` -> `1` and `(lo + lo)` -> `2 * lo`).
pub(super) fn simplify_additive_sum(expr: VirExpr) -> VirExpr {
    if contains_branch_or_let(&expr) {
        return expr;
    }
    let mut constant = BigInt::zero();
    let mut terms: Vec<(VirExpr, BigInt)> = Vec::new();
    collect_add_terms(&expr, &BigInt::one(), &mut constant, &mut terms);

    // Combine matching syntactic terms
    let mut combined: Vec<(VirExpr, BigInt)> = Vec::new();
    for (t, c) in terms {
        if let Some((_, existing)) = combined.iter_mut().find(|(et, _)| *et == t) {
            *existing = &*existing + &c;
        } else {
            combined.push((t, c));
        }
    }
    combined.retain(|(_, c)| !c.is_zero());

    let mut result: Option<VirExpr> = None;
    for (t, c) in combined {
        let piece = if c.is_one() {
            t
        } else if c == BigInt::from_i64(-1) {
            VirExpr::Neg(Box::new(t))
        } else {
            VirExpr::mul(VirExpr::Int(c), t)
        };
        result = Some(match result {
            None => piece,
            Some(acc) => VirExpr::add(acc, piece),
        });
    }
    if !constant.is_zero() {
        result = Some(match result {
            None => VirExpr::Int(constant),
            Some(acc) => VirExpr::add(acc, VirExpr::Int(constant)),
        });
    }
    result.unwrap_or_else(|| VirExpr::Int(BigInt::zero()))
}

pub(super) fn collect_add_terms(
    e: &VirExpr,
    scale: &BigInt,
    constant: &mut BigInt,
    terms: &mut Vec<(VirExpr, BigInt)>,
) {
    match e {
        VirExpr::Int(n) => {
            *constant = &*constant + &(n * scale);
        }
        VirExpr::Add(a, b) => {
            collect_add_terms(a, scale, constant, terms);
            collect_add_terms(b, scale, constant, terms);
        }
        VirExpr::Sub(a, b) => {
            collect_add_terms(a, scale, constant, terms);
            collect_add_terms(b, &(-scale), constant, terms);
        }
        VirExpr::Neg(a) => {
            collect_add_terms(a, &(-scale), constant, terms);
        }
        VirExpr::Mul(a, b) => match (a.as_ref(), b.as_ref()) {
            (VirExpr::Int(k), other) | (other, VirExpr::Int(k)) => {
                collect_add_terms(other, &(k * scale), constant, terms);
            }
            _ => terms.push((e.clone(), scale.clone())),
        },
        _ => terms.push((e.clone(), scale.clone())),
    }
}

