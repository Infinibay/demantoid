use super::*;

pub(super) enum LValueStep<'a> {
    Field(String),
    Index(&'a Expr),
}

#[derive(Clone)]
pub(super) enum ResolvedLValueStep {
    Field(String),
    Index(VirExpr),
}

pub(super) fn vir_expr_mentions_any(expr: &VirExpr, names: &HashSet<String>) -> bool {
    match expr {
        VirExpr::Var(v) => names.contains(v),
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Opaque(_) => false,
        VirExpr::Not(e)
        | VirExpr::Neg(e)
        | VirExpr::IsVariant { expr: e, .. }
        | VirExpr::CtorArg { expr: e, .. }
        | VirExpr::Field { base: e, .. } => vir_expr_mentions_any(e, names),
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
        | VirExpr::Implies(a, b)
        | VirExpr::Select { array: a, index: b }
        | VirExpr::CountBool { array: a, len: b, .. }
        | VirExpr::SeqSum { array: a, len: b, .. } => {
            vir_expr_mentions_any(a, names) || vir_expr_mentions_any(b, names)
        }
        VirExpr::Ite(cond, then_e, else_e) => {
            vir_expr_mentions_any(cond, names)
                || vir_expr_mentions_any(then_e, names)
                || vir_expr_mentions_any(else_e, names)
        }
        VirExpr::Let { name, val, body } => {
            vir_expr_mentions_any(val, names)
                || (!names.contains(name) && vir_expr_mentions_any(body, names))
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            vir_expr_mentions_any(array, names)
                || vir_expr_mentions_any(index, names)
                || vir_expr_mentions_any(value, names)
        }
        VirExpr::ForallRange { var, lo, hi, body } => {
            vir_expr_mentions_any(lo, names)
                || vir_expr_mentions_any(hi, names)
                || (!names.contains(var) && vir_expr_mentions_any(body, names))
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().any(|a| vir_expr_mentions_any(a, names))
        }
        VirExpr::StructLit { fields, .. } => {
            fields.iter().any(|(_, v)| vir_expr_mentions_any(v, names))
        }
        VirExpr::StructUpdate { base, updates } => {
            vir_expr_mentions_any(base, names)
                || updates.iter().any(|(_, v)| vir_expr_mentions_any(v, names))
        }
    }
}

pub(super) fn extract_lvalue_path(expr: &Expr) -> Option<(String, Vec<LValueStep<'_>>)> {
    let mut steps = Vec::new();
    let mut cur = expr;
    loop {
        match &cur.kind {
            ExprKind::FieldAccess { base, field, .. } => {
                steps.push(LValueStep::Field(field.clone()));
                cur = base;
            }
            ExprKind::Index { base, index } => {
                steps.push(LValueStep::Index(index));
                cur = base;
            }
            ExprKind::Ident(name) => {
                if steps.is_empty() {
                    return None;
                }
                steps.reverse();
                return Some((name.clone(), steps));
            }
            ExprKind::FieldRef(field) => {
                steps.push(LValueStep::Field(field.clone()));
                steps.reverse();
                return Some(("self".to_string(), steps));
            }
            _ => return None,
        }
    }
}

pub(super) fn is_optional_type_expr(ty: &TypeExpr) -> bool {
    match &ty.kind {
        TypeKind::Optional(_) => true,
        TypeKind::Named { path, .. } => path.last().map(String::as_str) == Some("Option"),
        TypeKind::Mut(inner) => is_optional_type_expr(inner),
        _ => false,
    }
}

pub(super) fn simplify_field_projections(expr: &VirExpr) -> VirExpr {
    match expr {
        VirExpr::Field { base, field } => {
            let sb = simplify_field_projections(base);
            match sb {
                VirExpr::StructUpdate {
                    base: inner,
                    updates,
                } => {
                    for (fname, fval) in updates.into_iter().rev() {
                        if fname == *field {
                            return simplify_field_projections(&fval);
                        }
                    }
                    simplify_field_projections(&VirExpr::Field {
                        base: inner,
                        field: field.clone(),
                    })
                }
                VirExpr::StructLit { fields, .. } => {
                    for (fname, fval) in fields.into_iter().rev() {
                        if fname == *field {
                            return simplify_field_projections(&fval);
                        }
                    }
                    VirExpr::Field {
                        base: Box::new(simplify_field_projections(base)),
                        field: field.clone(),
                    }
                }
                VirExpr::Store { array, .. } if field == "size" || field == "len" => {
                    simplify_field_projections(&VirExpr::Field {
                        base: array,
                        field: field.clone(),
                    })
                }
                other => VirExpr::Field {
                    base: Box::new(other),
                    field: field.clone(),
                },
            }
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::store(
            simplify_field_projections(array),
            simplify_field_projections(index),
            simplify_field_projections(value),
        ),
        VirExpr::Select { array, index } => VirExpr::select(
            simplify_field_projections(array),
            simplify_field_projections(index),
        ),
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(simplify_field_projections(base)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), simplify_field_projections(v)))
                .collect(),
        },
        _ => expr.clone(),
    }
}

pub(super) fn extract_count_bool_lambda(expr: &Expr) -> Option<bool> {
    let ExprKind::Lambda {
        params,
        body,
        block_body: None,
        ..
    } = &expr.kind
    else {
        return None;
    };
    if params.len() != 1 {
        return None;
    }
    let p = &params[0];
    match &body.kind {
        ExprKind::Ident(n) if n == p => Some(true),
        ExprKind::Unary {
            op: UnaryOp::Not,
            expr: inner,
        } if matches!(&inner.kind, ExprKind::Ident(n) if n == p) => Some(false),
        ExprKind::Binary {
            op: BinOp::Eq,
            left,
            right,
        } => match (&left.kind, &right.kind) {
            (ExprKind::Ident(n), ExprKind::BoolLit(b))
            | (ExprKind::BoolLit(b), ExprKind::Ident(n))
                if n == p =>
            {
                Some(*b)
            }
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn extract_sum_field_lambda(expr: &Expr) -> Option<Option<String>> {
    let ExprKind::Lambda {
        params,
        body,
        block_body: None,
        ..
    } = &expr.kind
    else {
        return None;
    };
    if params.len() != 1 {
        return None;
    }
    let p = &params[0];
    // Strip only lossless integer widening wrappers (`.to_int` / `.to_i128`);
    // NEVER strip `.to_i64` which truncates/wraps `UInt64` values!
    let inner = match &body.kind {
        ExprKind::FieldAccess { base, field, .. }
            if field == "to_int" || field == "to_i128" =>
        {
            base.as_ref()
        }
        _ => body.as_ref(),
    };
    match &inner.kind {
        ExprKind::Ident(n) if n == p => Some(None),
        ExprKind::FieldAccess { base, field, .. }
            if matches!(&base.kind, ExprKind::Ident(n) if n == p) =>
        {
            Some(Some(field.clone()))
        }
        _ => None,
    }
}

/// Collect variables modified on paths that can reach the loop back-edge (`iter_mod`)
/// vs paths that reach `break` (`break_mod`). Returns `(always_exits_loop, has_break)`.
pub(super) fn collect_backedge_modified_vars_with_muts(
    stmts: &[Stmt],
    mut_fns: Option<&HashSet<String>>,
    consts: &HashMap<String, (TypeExpr, Expr)>,
    iter_mod: &mut HashSet<String>,
    break_mod: &mut HashSet<String>,
) -> (bool, bool) {
    let (exits, has_break, _) =
        collect_backedge_modified_vars_inner(stmts, mut_fns, consts, iter_mod, break_mod);
    (exits, has_break)
}

/// Returns `(always_exits_loop_or_continues, has_break, has_next)`.
pub(super) fn collect_backedge_modified_vars_inner(
    stmts: &[Stmt],
    mut_fns: Option<&HashSet<String>>,
    consts: &HashMap<String, (TypeExpr, Expr)>,
    iter_mod: &mut HashSet<String>,
    break_mod: &mut HashSet<String>,
) -> (bool, bool, bool) {
    let mut path_mod = HashSet::new();
    let mut has_break = false;
    let mut has_next = false;
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    let (vb, vn) = expr_scan_loop_ctrl(v);
                    if vb {
                        has_break = true;
                        break_mod.extend(path_mod.iter().cloned());
                    }
                    if vn {
                        has_next = true;
                        iter_mod.extend(path_mod.iter().cloned());
                    }
                }
                match guard {
                    None => {
                        // Unconditional return exits the function; prior mutations on this path
                        // do NOT reach the loop back-edge (unless an earlier `next` already flushed them).
                        return (true, has_break, has_next);
                    }
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => {
                        collect_modified_vars_in_expr_with_muts(c, mut_fns, &mut path_mod);
                        let (cb, cn) = expr_scan_loop_ctrl(c);
                        if cb {
                            has_break = true;
                            break_mod.extend(path_mod.iter().cloned());
                        }
                        if cn {
                            has_next = true;
                            iter_mod.extend(path_mod.iter().cloned());
                        }
                    }
                }
            }
            StmtKind::Break { guard } => {
                has_break = true;
                match guard {
                    None => {
                        break_mod.extend(path_mod);
                        return (true, true, has_next);
                    }
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => {
                        collect_modified_vars_in_expr_with_muts(c, mut_fns, &mut path_mod);
                        let (_, cn) = expr_scan_loop_ctrl(c);
                        if cn {
                            has_next = true;
                            iter_mod.extend(path_mod.iter().cloned());
                        }
                        break_mod.extend(path_mod.iter().cloned());
                    }
                }
            }
            StmtKind::Next { guard } => {
                has_next = true;
                match guard {
                    None => {
                        iter_mod.extend(path_mod);
                        return (true, has_break, true);
                    }
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => {
                        collect_modified_vars_in_expr_with_muts(c, mut_fns, &mut path_mod);
                        let (cb, _) = expr_scan_loop_ctrl(c);
                        if cb {
                            has_break = true;
                            break_mod.extend(path_mod.iter().cloned());
                        }
                        iter_mod.extend(path_mod.iter().cloned());
                    }
                }
            }
            StmtKind::Expr(Expr {
                kind:
                    ExprKind::If {
                        cond,
                        then_branch,
                        elsifs,
                        else_branch,
                    },
                ..
            }) => {
                match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        collect_modified_vars_in_expr_with_muts(e, mut_fns, &mut path_mod);
                        let (cb, cn) = expr_scan_loop_ctrl(e);
                        if cb {
                            has_break = true;
                            break_mod.extend(path_mod.iter().cloned());
                        }
                        if cn {
                            has_next = true;
                            iter_mod.extend(path_mod.iter().cloned());
                        }
                    }
                }
                let mut all_exit = true;
                let mut surviving_mods = HashSet::new();

                let mut tb_iter = HashSet::new();
                let (tb_exits, tb_brk, tb_nxt) = collect_backedge_modified_vars_inner(
                    then_branch,
                    mut_fns,
                    consts,
                    &mut tb_iter,
                    break_mod,
                );
                if tb_brk {
                    has_break = true;
                    break_mod.extend(path_mod.iter().cloned());
                }
                if tb_nxt {
                    has_next = true;
                    iter_mod.extend(path_mod.iter().cloned());
                }
                if !tb_exits {
                    all_exit = false;
                    surviving_mods.extend(tb_iter);
                } else {
                    iter_mod.extend(tb_iter);
                }

                for (ec, eb) in elsifs {
                    match ec {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            collect_modified_vars_in_expr_with_muts(e, mut_fns, &mut path_mod);
                            let (cb, cn) = expr_scan_loop_ctrl(e);
                            if cb {
                                has_break = true;
                                break_mod.extend(path_mod.iter().cloned());
                            }
                            if cn {
                                has_next = true;
                                iter_mod.extend(path_mod.iter().cloned());
                            }
                        }
                    }
                    let mut eb_iter = HashSet::new();
                    let (eb_exits, eb_brk, eb_nxt) = collect_backedge_modified_vars_inner(
                        eb,
                        mut_fns,
                        consts,
                        &mut eb_iter,
                        break_mod,
                    );
                    if eb_brk {
                        has_break = true;
                        break_mod.extend(path_mod.iter().cloned());
                    }
                    if eb_nxt {
                        has_next = true;
                        iter_mod.extend(path_mod.iter().cloned());
                    }
                    if !eb_exits {
                        all_exit = false;
                        surviving_mods.extend(eb_iter);
                    } else {
                        iter_mod.extend(eb_iter);
                    }
                }

                if let Some(eb) = else_branch {
                    let mut el_iter = HashSet::new();
                    let (el_exits, el_brk, el_nxt) = collect_backedge_modified_vars_inner(
                        eb,
                        mut_fns,
                        consts,
                        &mut el_iter,
                        break_mod,
                    );
                    if el_brk {
                        has_break = true;
                        break_mod.extend(path_mod.iter().cloned());
                    }
                    if el_nxt {
                        has_next = true;
                        iter_mod.extend(path_mod.iter().cloned());
                    }
                    if !el_exits {
                        all_exit = false;
                        surviving_mods.extend(el_iter);
                    } else {
                        iter_mod.extend(el_iter);
                    }
                } else {
                    all_exit = false;
                }

                if all_exit {
                    return (true, has_break, has_next);
                }
                path_mod.extend(surviving_mods);
            }
            StmtKind::Expr(Expr {
                kind: ExprKind::Match { scrutinee, arms },
                ..
            }) => {
                collect_modified_vars_in_expr_with_muts(scrutinee, mut_fns, &mut path_mod);
                let (sb, sn) = expr_scan_loop_ctrl(scrutinee);
                if sb {
                    has_break = true;
                    break_mod.extend(path_mod.iter().cloned());
                }
                if sn {
                    has_next = true;
                    iter_mod.extend(path_mod.iter().cloned());
                }
                // Soundness: a `match` only exits unconditionally if at least one arm has an
                // irrefutable pattern (otherwise unmatched values fall through!) AND every
                // reachable arm exits.
                let mut all_arms_exit = true;
                let mut has_irrefutable = false;
                let mut surviving_mods = HashSet::new();
                for arm in arms {
                    if pattern_is_irrefutable(&arm.pattern, consts) {
                        has_irrefutable = true;
                    }
                    let mut a_iter = HashSet::new();
                    let (a_exits, a_brk, a_nxt) = collect_backedge_modified_vars_inner(
                        &arm.body,
                        mut_fns,
                        consts,
                        &mut a_iter,
                        break_mod,
                    );
                    if a_brk {
                        has_break = true;
                        break_mod.extend(path_mod.iter().cloned());
                    }
                    if a_nxt {
                        has_next = true;
                        iter_mod.extend(path_mod.iter().cloned());
                    }
                    if !a_exits {
                        all_arms_exit = false;
                        surviving_mods.extend(a_iter);
                    } else {
                        iter_mod.extend(a_iter);
                    }
                    if has_irrefutable {
                        break;
                    }
                }
                if has_irrefutable && all_arms_exit {
                    return (true, has_break, has_next);
                }
                path_mod.extend(surviving_mods);
            }
            _ => {
                collect_modified_vars_in_stmts_with_muts(
                    std::slice::from_ref(stmt),
                    mut_fns,
                    &mut path_mod,
                );
                let (sb, sn) = stmts_scan_loop_ctrl(std::slice::from_ref(stmt));
                if sb {
                    has_break = true;
                    break_mod.extend(path_mod.iter().cloned());
                }
                if sn {
                    has_next = true;
                    iter_mod.extend(path_mod.iter().cloned());
                }
            }
        }
    }
    iter_mod.extend(path_mod);
    (false, has_break, has_next)
}

pub(super) fn ty_owner_name(ty: &Ty) -> Option<String> {
    match ty.base_ty() {
        Ty::Struct { name, .. } => Some(name.clone()),
        Ty::Enum(name) => Some(name.clone()),
        Ty::Int128 => Some("Int128".to_string()),
        Ty::Int64 => Some("Int64".to_string()),
        Ty::Int32 => Some("Int32".to_string()),
        Ty::Int16 => Some("Int16".to_string()),
        Ty::Int8 => Some("Int8".to_string()),
        Ty::UInt128 => Some("UInt128".to_string()),
        Ty::UInt64 => Some("UInt64".to_string()),
        Ty::UInt32 => Some("UInt32".to_string()),
        Ty::UInt16 => Some("UInt16".to_string()),
        Ty::UInt8 => Some("UInt8".to_string()),
        Ty::Bool => Some("Bool".to_string()),
        _ => None,
    }
}

pub(super) fn format_type_owner(ty: &TypeExpr) -> String {
    match &ty.kind {
        TypeKind::Named { path, .. } => path.join("::"),
        TypeKind::Mut(inner) => format_type_owner(inner),
        other => format!("{other:?}"),
    }
}

pub(super) fn int_min_max_for_ty(ty: &Ty) -> Option<(BigInt, BigInt)> {
    match ty {
        Ty::UInt128 => Some((BigInt::zero(), BigInt::from_u128(u128::MAX))),
        Ty::Int128 => Some((BigInt::from_i128(i128::MIN), BigInt::from_i128(i128::MAX))),
        Ty::UInt64 => Some((BigInt::zero(), u64_max())),
        Ty::Int64 => Some((i64_min(), i64_max())),
        Ty::UInt32 => Some((BigInt::zero(), BigInt::from_u64(u32::MAX as u64))),
        Ty::Int32 => Some((
            BigInt::from_i64(i32::MIN as i64),
            BigInt::from_i64(i32::MAX as i64),
        )),
        Ty::UInt16 => Some((BigInt::zero(), BigInt::from_i64(u16::MAX as i64))),
        Ty::Int16 => Some((
            BigInt::from_i64(i16::MIN as i64),
            BigInt::from_i64(i16::MAX as i64),
        )),
        Ty::UInt8 => Some((BigInt::zero(), BigInt::from_i64(255))),
        Ty::Int8 => Some((BigInt::from_i64(-128), BigInt::from_i64(127))),
        _ => None,
    }
}

pub(super) fn is_cheap_vir(e: &VirExpr) -> bool {
    matches!(
        e,
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) | VirExpr::Opaque(_)
    )
}

pub(super) fn is_struct_vir(e: &VirExpr) -> bool {
    match e {
        VirExpr::StructUpdate { .. }
        | VirExpr::StructLit { .. }
        | VirExpr::Store { .. }
        | VirExpr::Ctor { .. } => true,
        VirExpr::Ite(_, t, el) => is_struct_vir(t) || is_struct_vir(el),
        VirExpr::Let { body, .. } => is_struct_vir(body),
        _ => false,
    }
}

pub(super) fn pattern_is_irrefutable(
    pat: &Pattern,
    consts: &HashMap<String, (TypeExpr, Expr)>,
) -> bool {
    match pat {
        Pattern::Wildcard => true,
        Pattern::Ident(name) => !consts.contains_key(name),
        Pattern::Tuple(pats) => pats.iter().all(|p| pattern_is_irrefutable(p, consts)),
        Pattern::Or(pats) => pats.iter().any(|p| pattern_is_irrefutable(p, consts)),
        Pattern::Literal(_) | Pattern::Range { .. } | Pattern::Variant { .. } => false,
    }
}

pub(super) fn collect_pattern_bound_idents(
    pat: &Pattern,
    consts: &HashMap<String, (TypeExpr, Expr)>,
    out: &mut Vec<String>,
) {
    match pat {
        Pattern::Ident(name) => {
            if !consts.contains_key(name) {
                out.push(name.clone());
            }
        }
        Pattern::Tuple(pats) | Pattern::Or(pats) => {
            for p in pats {
                collect_pattern_bound_idents(p, consts, out);
            }
        }
        Pattern::Variant { args, .. } => {
            for p in args {
                collect_pattern_bound_idents(p, consts, out);
            }
        }
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
    }
}

pub(super) fn collect_pattern_idents(pat: &Pattern, out: &mut Vec<String>) {
    match pat {
        Pattern::Ident(name) => out.push(name.clone()),
        Pattern::Tuple(pats) | Pattern::Or(pats) => {
            for p in pats {
                collect_pattern_idents(p, out);
            }
        }
        Pattern::Variant { args, .. } => {
            for p in args {
                collect_pattern_idents(p, out);
            }
        }
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
    }
}

pub(super) fn extract_root_ident(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Ident(name) => Some(name.clone()),
        ExprKind::FieldRef(_) => Some("self".to_string()),
        ExprKind::FieldAccess { base, .. }
        | ExprKind::Index { base, .. }
        | ExprKind::Path { base, .. } => extract_root_ident(base),
        ExprKind::Unary { expr: inner, .. } => extract_root_ident(inner),
        _ => None,
    }
}

pub(super) fn body_mutates_field_ref(body: Option<&FnBody>) -> bool {
    let Some(body) = body else {
        return false;
    };
    let mut modified = HashSet::new();
    match body {
        FnBody::Expr(e) => collect_modified_vars_in_expr(e, &mut modified),
        FnBody::Block(stmts) => collect_modified_vars_in_stmts(stmts, &mut modified),
    }
    modified.contains("self")
}

pub(super) fn body_calls_mutating_self_fn(body: &FnBody, mut_fns: &HashSet<String>) -> bool {
    let mut modified = HashSet::new();
    match body {
        FnBody::Expr(e) => collect_modified_vars_in_expr_with_muts(e, Some(mut_fns), &mut modified),
        FnBody::Block(stmts) => {
            collect_modified_vars_in_stmts_with_muts(stmts, Some(mut_fns), &mut modified)
        }
    }
    modified.contains("self")
}

pub(super) fn collect_modified_vars_in_stmts(stmts: &[Stmt], out: &mut HashSet<String>) {
    collect_modified_vars_in_stmts_with_muts(stmts, None, out);
}

pub(super) fn collect_modified_vars_in_stmts_with_muts(
    stmts: &[Stmt],
    mut_fns: Option<&HashSet<String>>,
    out: &mut HashSet<String>,
) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Expr(e) => collect_modified_vars_in_expr_with_muts(e, mut_fns, out),
            StmtKind::TypedLet { name, value, .. } => {
                out.insert(name.clone());
                collect_modified_vars_in_expr_with_muts(value, mut_fns, out);
            }
            StmtKind::Assign { target, value, .. } => {
                collect_modified_vars_in_expr_with_muts(value, mut_fns, out);
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let Some(root) = extract_root_ident(lhs) {
                            out.insert(root);
                        }
                        collect_modified_vars_in_expr_with_muts(lhs, mut_fns, out);
                    }
                    AssignTarget::Tuple(names) => {
                        for n in names {
                            out.insert(n.clone());
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        for lhs in targets {
                            if let Some(root) = extract_root_ident(lhs) {
                                out.insert(root);
                            }
                            collect_modified_vars_in_expr_with_muts(lhs, mut_fns, out);
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        for (_, local) in fields {
                            out.insert(local.clone());
                        }
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(e) = value {
                    collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
                }
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    collect_modified_vars_in_expr_with_muts(c, mut_fns, out);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    collect_modified_vars_in_expr_with_muts(c, mut_fns, out);
                }
            }
            StmtKind::While { cond, body, .. } => {
                collect_modified_vars_in_expr_with_muts(cond, mut_fns, out);
                collect_modified_vars_in_stmts_with_muts(body, mut_fns, out);
            }
            StmtKind::For { iter, body, .. } => {
                collect_modified_vars_in_expr_with_muts(iter, mut_fns, out);
                collect_modified_vars_in_stmts_with_muts(body, mut_fns, out);
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                collect_modified_vars_in_stmts_with_muts(body, mut_fns, out);
            }
        }
    }
}

pub(super) fn collect_modified_vars_in_if_with_muts(
    cond: &IfCond,
    then_branch: &[Stmt],
    elsifs: &[(IfCond, Vec<Stmt>)],
    else_branch: Option<&[Stmt]>,
    mut_fns: Option<&HashSet<String>>,
    out: &mut HashSet<String>,
) {
    match cond {
        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
            collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
        }
    }
    collect_modified_vars_in_stmts_with_muts(then_branch, mut_fns, out);
    for (c, b) in elsifs {
        match c {
            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
            }
        }
        collect_modified_vars_in_stmts_with_muts(b, mut_fns, out);
    }
    if let Some(eb) = else_branch {
        collect_modified_vars_in_stmts_with_muts(eb, mut_fns, out);
    }
}

pub(super) fn collect_modified_vars_in_expr(expr: &Expr, out: &mut HashSet<String>) {
    collect_modified_vars_in_expr_with_muts(expr, None, out);
}

pub(super) fn collect_modified_vars_in_expr_with_muts(
    expr: &Expr,
    mut_fns: Option<&HashSet<String>>,
    out: &mut HashSet<String>,
) {
    match &expr.kind {
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => collect_modified_vars_in_if_with_muts(
            cond,
            then_branch,
            elsifs,
            else_branch.as_deref(),
            mut_fns,
            out,
        ),
        ExprKind::Match { scrutinee, arms } => {
            collect_modified_vars_in_expr_with_muts(scrutinee, mut_fns, out);
            for arm in arms {
                collect_modified_vars_in_stmts_with_muts(&arm.body, mut_fns, out);
            }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            collect_modified_vars_in_expr_with_muts(callee, mut_fns, out);
            if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                if field.ends_with('!') || mut_fns.is_some_and(|mf| mf.contains(field)) {
                    if let Some(root) = extract_root_ident(base) {
                        out.insert(root);
                    }
                }
            } else if let ExprKind::Ident(name) = &callee.kind {
                if name.ends_with('!') || mut_fns.is_some_and(|mf| mf.contains(name)) {
                    out.insert("self".to_string());
                }
            }
            for a in args {
                if let ExprKind::Unary {
                    op: UnaryOp::Mut,
                    expr: inner,
                } = &a.value.kind
                {
                    if let Some(root) = extract_root_ident(inner) {
                        out.insert(root);
                    }
                }
                collect_modified_vars_in_expr_with_muts(&a.value, mut_fns, out);
            }
            if let Some(b) = block {
                collect_modified_vars_in_stmts_with_muts(&b.body, mut_fns, out);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            collect_modified_vars_in_expr_with_muts(left, mut_fns, out);
            collect_modified_vars_in_expr_with_muts(right, mut_fns, out);
        }
        ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
            collect_modified_vars_in_expr_with_muts(inner, mut_fns, out);
        }
        ExprKind::FieldAccess { base, field, .. } => {
            collect_modified_vars_in_expr_with_muts(base, mut_fns, out);
            if field.ends_with('!') || mut_fns.is_some_and(|mf| mf.contains(field)) {
                if let Some(root) = extract_root_ident(base) {
                    out.insert(root);
                }
            }
        }
        ExprKind::Path { base, .. } => {
            collect_modified_vars_in_expr_with_muts(base, mut_fns, out);
        }
        ExprKind::Ident(name) => {
            if name.ends_with('!') || mut_fns.is_some_and(|mf| mf.contains(name)) {
                out.insert("self".to_string());
            }
        }
        ExprKind::Index { base, index } => {
            collect_modified_vars_in_expr_with_muts(base, mut_fns, out);
            collect_modified_vars_in_expr_with_muts(index, mut_fns, out);
        }
        ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
            for e in elems {
                collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
            }
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_modified_vars_in_expr_with_muts(base, mut_fns, out);
            for (_, v) in updates {
                collect_modified_vars_in_expr_with_muts(v, mut_fns, out);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                collect_modified_vars_in_expr_with_muts(k, mut_fns, out);
                collect_modified_vars_in_expr_with_muts(v, mut_fns, out);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_modified_vars_in_expr_with_muts(s, mut_fns, out);
            }
            if let Some(e) = end {
                collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
            }
        }
        ExprKind::OrControl { expr, fallback } => {
            collect_modified_vars_in_expr_with_muts(expr, mut_fns, out);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    collect_modified_vars_in_expr_with_muts(e, mut_fns, out);
                }
                OrFallback::Block(stmts) => {
                    collect_modified_vars_in_stmts_with_muts(stmts, mut_fns, out)
                }
                _ => {}
            }
        }
        ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
            collect_modified_vars_in_stmts_with_muts(body, mut_fns, out);
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                collect_modified_vars_in_stmts_with_muts(&arm.body, mut_fns, out);
            }
            collect_modified_vars_in_stmts_with_muts(fallback, mut_fns, out);
        }
        _ => {}
    }
}

pub(super) fn stmts_can_return(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match &s.kind {
        StmtKind::Return { .. } => true,
        StmtKind::Break { guard } | StmtKind::Next { guard } => match guard {
            Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => expr_can_return(c),
            None => false,
        },
        StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => expr_can_return(e),
        StmtKind::Assign { target, value, .. } => {
            let target_ret = match target {
                AssignTarget::Expr(e) => expr_can_return(e),
                AssignTarget::Multi(ts) => ts.iter().any(expr_can_return),
                _ => false,
            };
            target_ret || expr_can_return(value)
        }
        StmtKind::While { cond, body, .. } => expr_can_return(cond) || stmts_can_return(body),
        StmtKind::For { iter, body, .. } => expr_can_return(iter) || stmts_can_return(body),
        StmtKind::Defer(body) => stmts_can_return(body),
        _ => false,
    })
}

/// Scan statements (within the current loop scope — NOT descending into nested `while`/`for`
/// loops or `do` blocks, which bind their own `break`/`next`) for `(has_break, has_next)`.
pub(super) fn stmts_scan_loop_ctrl(stmts: &[Stmt]) -> (bool, bool) {
    let mut brk = false;
    let mut nxt = false;
    for s in stmts {
        let (sb, sn) = match &s.kind {
            StmtKind::Break { guard } => {
                let (_, gn) = match guard {
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => expr_scan_loop_ctrl(c),
                    None => (false, false),
                };
                (true, gn)
            }
            StmtKind::Next { guard } => {
                let (gb, _) = match guard {
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => expr_scan_loop_ctrl(c),
                    None => (false, false),
                };
                (gb, true)
            }
            StmtKind::Return { value, guard } => {
                let (vb, vn) = value
                    .as_ref()
                    .map(expr_scan_loop_ctrl)
                    .unwrap_or((false, false));
                let (gb, gn) = match guard {
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => expr_scan_loop_ctrl(c),
                    None => (false, false),
                };
                (vb || gb, vn || gn)
            }
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => expr_scan_loop_ctrl(e),
            StmtKind::Assign { target, value, .. } => {
                let (mut tb, mut tn) = expr_scan_loop_ctrl(value);
                match target {
                    AssignTarget::Expr(e) => {
                        let (eb, en) = expr_scan_loop_ctrl(e);
                        tb |= eb;
                        tn |= en;
                    }
                    AssignTarget::Multi(ts) => {
                        for t in ts {
                            let (eb, en) = expr_scan_loop_ctrl(t);
                            tb |= eb;
                            tn |= en;
                        }
                    }
                    _ => {}
                }
                (tb, tn)
            }
            // Inner loops bind their own `break`/`next`; only their `iter` expr is evaluated in outer scope.
            StmtKind::While { .. } => (false, false),
            StmtKind::For { iter, .. } => expr_scan_loop_ctrl(iter),
            StmtKind::Defer(body) => stmts_scan_loop_ctrl(body),
            StmtKind::Proof(_) => (false, false),
        };
        brk |= sb;
        nxt |= sn;
        if brk && nxt {
            break;
        }
    }
    (brk, nxt)
}

pub(super) fn if_cond_scan_loop_ctrl(cond: &IfCond) -> (bool, bool) {
    match cond {
        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => expr_scan_loop_ctrl(e),
    }
}

pub(super) fn expr_scan_loop_ctrl(expr: &Expr) -> (bool, bool) {
    match &expr.kind {
        ExprKind::OrControl { expr: inner, fallback } => {
            let (mut b, mut n) = expr_scan_loop_ctrl(inner);
            match fallback {
                OrFallback::Break => b = true,
                OrFallback::Next => n = true,
                OrFallback::Return(opt_e) => {
                    if let Some(re) = opt_e {
                        let (rb, rn) = expr_scan_loop_ctrl(re);
                        b |= rb;
                        n |= rn;
                    }
                }
                OrFallback::Expr(fe) => {
                    let (fb, fn_) = expr_scan_loop_ctrl(fe);
                    b |= fb;
                    n |= fn_;
                }
                OrFallback::Block(stmts) => {
                    let (bb, bn) = stmts_scan_loop_ctrl(stmts);
                    b |= bb;
                    n |= bn;
                }
            }
            (b, n)
        }
        ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => expr_scan_loop_ctrl(inner),
        ExprKind::Binary { left, right, .. } => {
            let (lb, ln) = expr_scan_loop_ctrl(left);
            let (rb, rn) = expr_scan_loop_ctrl(right);
            (lb || rb, ln || rn)
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let (mut b, mut n) = if_cond_scan_loop_ctrl(cond);
            let (tb, tn) = stmts_scan_loop_ctrl(then_branch);
            b |= tb;
            n |= tn;
            for (ec, eb) in elsifs {
                let (cb, cn) = if_cond_scan_loop_ctrl(ec);
                let (bb, bn) = stmts_scan_loop_ctrl(eb);
                b |= cb | bb;
                n |= cn | bn;
            }
            if let Some(eb) = else_branch {
                let (bb, bn) = stmts_scan_loop_ctrl(eb);
                b |= bb;
                n |= bn;
            }
            (b, n)
        }
        ExprKind::Match { scrutinee, arms } => {
            let (mut b, mut n) = expr_scan_loop_ctrl(scrutinee);
            for arm in arms {
                let (ab, an) = stmts_scan_loop_ctrl(&arm.body);
                b |= ab;
                n |= an;
            }
            (b, n)
        }
        ExprKind::Call { callee, args, .. } => {
            // Note: do NOT descend into `block` (`do ... end`), which binds its own `break`/`next`.
            let (mut b, mut n) = expr_scan_loop_ctrl(callee);
            for a in args {
                let (ab, an) = expr_scan_loop_ctrl(&a.value);
                b |= ab;
                n |= an;
            }
            (b, n)
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            expr_scan_loop_ctrl(base)
        }
        ExprKind::Index { base, index } => {
            let (bb, bn) = expr_scan_loop_ctrl(base);
            let (ib, in_) = expr_scan_loop_ctrl(index);
            (bb || ib, bn || in_)
        }
        ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
            let (mut b, mut n) = (false, false);
            for el in elems {
                let (eb, en) = expr_scan_loop_ctrl(el);
                b |= eb;
                n |= en;
            }
            (b, n)
        }
        ExprKind::StructUpdate { base, updates } => {
            let (mut b, mut n) = expr_scan_loop_ctrl(base);
            for (_, v) in updates {
                let (vb, vn) = expr_scan_loop_ctrl(v);
                b |= vb;
                n |= vn;
            }
            (b, n)
        }
        ExprKind::MapLit(entries) => {
            let (mut b, mut n) = (false, false);
            for (k, v) in entries {
                let (kb, kn) = expr_scan_loop_ctrl(k);
                let (vb, vn) = expr_scan_loop_ctrl(v);
                b |= kb | vb;
                n |= kn | vn;
            }
            (b, n)
        }
        ExprKind::Range { start, end, .. } => {
            let (sb, sn) = start
                .as_deref()
                .map(expr_scan_loop_ctrl)
                .unwrap_or((false, false));
            let (eb, en) = end
                .as_deref()
                .map(expr_scan_loop_ctrl)
                .unwrap_or((false, false));
            (sb || eb, sn || en)
        }
        ExprKind::InterpolatedString(parts) => {
            let (mut b, mut n) = (false, false);
            for p in parts {
                if let StringPart::Expr(e) = p {
                    let (eb, en) = expr_scan_loop_ctrl(e);
                    b |= eb;
                    n |= en;
                }
            }
            (b, n)
        }
        ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
            stmts_scan_loop_ctrl(body)
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            let (mut b, mut n) = stmts_scan_loop_ctrl(fallback);
            for arm in arms {
                let (ab, an) = stmts_scan_loop_ctrl(&arm.body);
                b |= ab;
                n |= an;
            }
            (b, n)
        }
        _ => (false, false),
    }
}

pub(super) fn stmts_can_loop_ctrl(stmts: &[Stmt]) -> bool {
    let (b, n) = stmts_scan_loop_ctrl(stmts);
    b || n
}

pub(super) fn if_cond_can_loop_ctrl(cond: &IfCond) -> bool {
    let (b, n) = if_cond_scan_loop_ctrl(cond);
    b || n
}

pub(super) fn expr_can_loop_ctrl(expr: &Expr) -> bool {
    let (b, n) = expr_scan_loop_ctrl(expr);
    b || n
}

pub(super) fn if_cond_can_return(cond: &IfCond) -> bool {
    match cond {
        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => expr_can_return(e),
    }
}

pub(super) fn expr_can_return(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Unary {
            op: UnaryOp::Try, ..
        } => true,
        ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => expr_can_return(inner),
        ExprKind::Binary { left, right, .. } => expr_can_return(left) || expr_can_return(right),
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            if_cond_can_return(cond)
                || stmts_can_return(then_branch)
                || elsifs
                    .iter()
                    .any(|(c, b)| if_cond_can_return(c) || stmts_can_return(b))
                || else_branch
                    .as_deref()
                    .map(stmts_can_return)
                    .unwrap_or(false)
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_can_return(scrutinee) || arms.iter().any(|a| stmts_can_return(&a.body))
        }
        ExprKind::OrControl { expr, fallback } => {
            expr_can_return(expr)
                || match fallback {
                    OrFallback::Return(_) => true,
                    OrFallback::Expr(e) => expr_can_return(e),
                    OrFallback::Block(stmts) => stmts_can_return(stmts),
                    OrFallback::Break | OrFallback::Next => false,
                }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            expr_can_return(callee)
                || args.iter().any(|a| expr_can_return(&a.value))
                || block
                    .as_ref()
                    .map(|b| stmts_can_return(&b.body))
                    .unwrap_or(false)
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => expr_can_return(base),
        ExprKind::Index { base, index } => expr_can_return(base) || expr_can_return(index),
        ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
            elems.iter().any(expr_can_return)
        }
        ExprKind::StructUpdate { base, updates } => {
            expr_can_return(base) || updates.iter().any(|(_, v)| expr_can_return(v))
        }
        ExprKind::MapLit(entries) => entries
            .iter()
            .any(|(k, v)| expr_can_return(k) || expr_can_return(v)),
        ExprKind::Range { start, end, .. } => {
            start.as_deref().map(expr_can_return).unwrap_or(false)
                || end.as_deref().map(expr_can_return).unwrap_or(false)
        }
        ExprKind::InterpolatedString(parts) => parts.iter().any(|p| match p {
            StringPart::Expr(e) => expr_can_return(e),
            StringPart::Literal(_) => false,
        }),
        ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
            stmts_can_return(body)
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            stmts_can_return(fallback) || arms.iter().any(|a| stmts_can_return(&a.body))
        }
        _ => false,
    }
}

pub(super) fn can_reach(
    graph: &HashMap<String, Vec<(String, Span)>>,
    from: &str,
    target: &str,
    visited: &mut HashSet<String>,
) -> bool {
    if from == target {
        return true;
    }
    if !visited.insert(from.to_string()) {
        return false;
    }
    if let Some(edges) = graph.get(from) {
        for (next, _) in edges {
            if can_reach(graph, next, target, visited) {
                return true;
            }
        }
    }
    false
}

pub fn parse_int_lit(raw: &str) -> BigInt {
    // Strip known type suffixes (e.g. `_u8`, `_i64`, `_u64`, `_usize`, etc.)
    let suffixes = [
        "_i128", "_u128", "_i64", "_u64", "_i32", "_u32", "_i16", "_u16", "_i8", "_u8",
        "_isize", "_usize", "_size",
    ];
    let mut s = raw.trim();
    for suf in suffixes {
        if let Some(stripped) = s.strip_suffix(suf) {
            s = stripped;
            break;
        }
    }
    let cleaned: String = s.chars().filter(|&c| c != '_').collect();
    if let Some(hex) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        BigInt::parse_radix(hex, 16).unwrap_or_else(BigInt::zero)
    } else if let Some(bin) = cleaned
        .strip_prefix("0b")
        .or_else(|| cleaned.strip_prefix("0B"))
    {
        BigInt::parse_radix(bin, 2).unwrap_or_else(BigInt::zero)
    } else if let Some(oct) = cleaned
        .strip_prefix("0o")
        .or_else(|| cleaned.strip_prefix("0O"))
    {
        BigInt::parse_radix(oct, 8).unwrap_or_else(BigInt::zero)
    } else {
        BigInt::parse_radix(&cleaned, 10).unwrap_or_else(BigInt::zero)
    }
}
