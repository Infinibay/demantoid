use super::*;

pub(super) fn unfold_expr(
    expr: &VirExpr,
    fns: &HashMap<String, VirFnSummary>,
    active: &mut HashSet<String>,
    depth: usize,
) -> VirExpr {
    match expr {
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) | VirExpr::Opaque(_) => {
            expr.clone()
        }
        VirExpr::Neg(a) => VirExpr::Neg(Box::new(unfold_expr(a, fns, active, depth))),
        VirExpr::Not(a) => VirExpr::Not(Box::new(unfold_expr(a, fns, active, depth))),
        VirExpr::Add(a, b) => VirExpr::add(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Sub(a, b) => VirExpr::sub(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Mul(a, b) => VirExpr::mul(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::TDiv(a, b) => VirExpr::tdiv(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::TMod(a, b) => VirExpr::tmod(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::BitAnd(a, b) => VirExpr::BitAnd(
            Box::new(unfold_expr(a, fns, active, depth)),
            Box::new(unfold_expr(b, fns, active, depth)),
        ),
        VirExpr::BitOr(a, b) => VirExpr::BitOr(
            Box::new(unfold_expr(a, fns, active, depth)),
            Box::new(unfold_expr(b, fns, active, depth)),
        ),
        VirExpr::BitXor(a, b) => VirExpr::BitXor(
            Box::new(unfold_expr(a, fns, active, depth)),
            Box::new(unfold_expr(b, fns, active, depth)),
        ),
        VirExpr::Shl(a, b) => VirExpr::Shl(
            Box::new(unfold_expr(a, fns, active, depth)),
            Box::new(unfold_expr(b, fns, active, depth)),
        ),
        VirExpr::Shr(a, b) => VirExpr::Shr(
            Box::new(unfold_expr(a, fns, active, depth)),
            Box::new(unfold_expr(b, fns, active, depth)),
        ),
        VirExpr::Eq(a, b) => VirExpr::eq(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Ne(a, b) => VirExpr::ne(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Lt(a, b) => VirExpr::lt(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Le(a, b) => VirExpr::le(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Gt(a, b) => VirExpr::gt(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Ge(a, b) => VirExpr::ge(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::And(a, b) => VirExpr::and(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Or(a, b) => VirExpr::or(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Implies(a, b) => VirExpr::implies(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Ite(c, t, e) => VirExpr::ite(
            unfold_expr(c, fns, active, depth),
            unfold_expr(t, fns, active, depth),
            unfold_expr(e, fns, active, depth),
        ),
        VirExpr::Let { name, val, body } => VirExpr::Let {
            name: name.clone(),
            val: Box::new(unfold_expr(val, fns, active, depth)),
            body: Box::new(unfold_expr(body, fns, active, depth)),
        },
        VirExpr::Field { base, field } => VirExpr::Field {
            base: Box::new(unfold_expr(base, fns, active, depth)),
            field: field.clone(),
        },
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(unfold_expr(base, fns, active, depth)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), unfold_expr(v, fns, active, depth)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), unfold_expr(v, fns, active, depth)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args
                .iter()
                .map(|a| unfold_expr(a, fns, active, depth))
                .collect(),
        },
        VirExpr::IsVariant { expr, tag } => VirExpr::IsVariant {
            expr: Box::new(unfold_expr(expr, fns, active, depth)),
            tag: tag.clone(),
        },
        VirExpr::CtorArg { expr, tag, index } => VirExpr::CtorArg {
            expr: Box::new(unfold_expr(expr, fns, active, depth)),
            tag: tag.clone(),
            index: *index,
        },
        VirExpr::Select { array, index } => VirExpr::Select {
            array: Box::new(unfold_expr(array, fns, active, depth)),
            index: Box::new(unfold_expr(index, fns, active, depth)),
        },
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::Store {
            array: Box::new(unfold_expr(array, fns, active, depth)),
            index: Box::new(unfold_expr(index, fns, active, depth)),
            value: Box::new(unfold_expr(value, fns, active, depth)),
        },
        VirExpr::ForallRange { var, lo, hi, body } => VirExpr::ForallRange {
            var: var.clone(),
            lo: Box::new(unfold_expr(lo, fns, active, depth)),
            hi: Box::new(unfold_expr(hi, fns, active, depth)),
            body: Box::new(unfold_expr(body, fns, active, depth)),
        },
        VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
            array: Box::new(unfold_expr(array, fns, active, depth)),
            len: Box::new(unfold_expr(len, fns, active, depth)),
            target: *target,
        },
        VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
            array: Box::new(unfold_expr(array, fns, active, depth)),
            len: Box::new(unfold_expr(len, fns, active, depth)),
            field: field.clone(),
        },
        VirExpr::FnCall { name, args } => {
            let u_args: Vec<VirExpr> = args
                .iter()
                .map(|a| unfold_expr(a, fns, active, depth))
                .collect();
            if depth < 4 && !active.contains(name) {
                if let Some(summary) = fns.get(name) {
                    if let Some(body) = &summary.pure_body {
                        if summary.params.len() == u_args.len() && !contains_opaque(body) {
                            let mut subst = HashMap::new();
                            for ((pname, _), arg_e) in summary.params.iter().zip(u_args.iter()) {
                                subst.insert(pname.clone(), arg_e.clone());
                            }
                            let inlined = subst_capture_avoiding(body, &subst);
                            active.insert(name.clone());
                            let res = unfold_expr(&inlined, fns, active, depth + 1);
                            active.remove(name);
                            return res;
                        }
                    }
                }
            }
            VirExpr::FnCall {
                name: name.clone(),
                args: u_args,
            }
        }
    }
}

pub(super) fn collect_call_summaries(
    expr: &VirExpr,
    fns: &HashMap<String, VirFnSummary>,
    path_cond: &mut Vec<VirExpr>,
    out: &mut Vec<VirExpr>,
    fresh_id: &mut usize,
) {
    match expr {
        VirExpr::FnCall { name, args } => {
            for a in args {
                collect_call_summaries(a, fns, path_cond, out, fresh_id);
            }
            if let Some(summary) = fns.get(name) {
                if summary.params.len() == args.len() && !summary.ensures.is_empty() {
                    let call_id = *fresh_id;
                    *fresh_id += 1;
                    let suffix = format!("call_{call_id}");

                    let mut param_subst = HashMap::new();
                    for ((pname, _), arg_e) in summary.params.iter().zip(args.iter()) {
                        param_subst.insert(pname.clone(), arg_e.clone());
                    }
                    let mut full_subst = param_subst.clone();
                    full_subst.insert(summary.ret_binding.clone(), expr.clone());

                    let mut pre_conds = path_cond.clone();
                    for pref in &summary.param_refinements {
                        let f_pref = freshen_opaques(pref, &suffix);
                        pre_conds.push(subst_capture_avoiding(&f_pref, &param_subst));
                    }
                    for req in &summary.requires {
                        let f_req = freshen_opaques(req, &suffix);
                        pre_conds.push(subst_capture_avoiding(&f_req, &param_subst));
                    }

                    for ens in &summary.ensures {
                        let f_ens = freshen_opaques(ens, &suffix);
                        let post = subst_capture_avoiding(&f_ens, &full_subst);
                        out.push(implies_all(&pre_conds, post));
                    }
                }
            }
        }
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => {
            collect_call_summaries(a, fns, path_cond, out, fresh_id);
        }
        VirExpr::And(a, b) => {
            collect_call_summaries(a, fns, path_cond, out, fresh_id);
            path_cond.push((**a).clone());
            collect_call_summaries(b, fns, path_cond, out, fresh_id);
            path_cond.pop();
        }
        VirExpr::Or(a, b) => {
            collect_call_summaries(a, fns, path_cond, out, fresh_id);
            path_cond.push(VirExpr::not((**a).clone()));
            collect_call_summaries(b, fns, path_cond, out, fresh_id);
            path_cond.pop();
        }
        VirExpr::Implies(a, b) => {
            collect_call_summaries(a, fns, path_cond, out, fresh_id);
            path_cond.push((**a).clone());
            collect_call_summaries(b, fns, path_cond, out, fresh_id);
            path_cond.pop();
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
        | VirExpr::Ge(a, b) => {
            collect_call_summaries(a, fns, path_cond, out, fresh_id);
            collect_call_summaries(b, fns, path_cond, out, fresh_id);
        }
        VirExpr::Ite(c, t, e) => {
            collect_call_summaries(c, fns, path_cond, out, fresh_id);
            path_cond.push((**c).clone());
            collect_call_summaries(t, fns, path_cond, out, fresh_id);
            path_cond.pop();
            path_cond.push(VirExpr::not((**c).clone()));
            collect_call_summaries(e, fns, path_cond, out, fresh_id);
            path_cond.pop();
        }
        VirExpr::Let { name, val, body } => {
            collect_call_summaries(val, fns, path_cond, out, fresh_id);
            let mut local_path = Vec::new();
            let mut local_out = Vec::new();
            collect_call_summaries(body, fns, &mut local_path, &mut local_out, fresh_id);
            if let Some(conj) = and_all(local_out) {
                let scoped = VirExpr::Let {
                    name: name.clone(),
                    val: val.clone(),
                    body: Box::new(conj),
                };
                out.push(implies_all(path_cond, scoped));
            }
        }
        VirExpr::StructUpdate { base, updates } => {
            collect_call_summaries(base, fns, path_cond, out, fresh_id);
            for (_, v) in updates {
                collect_call_summaries(v, fns, path_cond, out, fresh_id);
            }
        }
        VirExpr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_call_summaries(v, fns, path_cond, out, fresh_id);
            }
        }
        VirExpr::Ctor { args, .. } => {
            for a in args {
                collect_call_summaries(a, fns, path_cond, out, fresh_id);
            }
        }
        VirExpr::Select { array, index } => {
            collect_call_summaries(array, fns, path_cond, out, fresh_id);
            collect_call_summaries(index, fns, path_cond, out, fresh_id);
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            collect_call_summaries(array, fns, path_cond, out, fresh_id);
            collect_call_summaries(index, fns, path_cond, out, fresh_id);
            collect_call_summaries(value, fns, path_cond, out, fresh_id);
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            collect_call_summaries(array, fns, path_cond, out, fresh_id);
            collect_call_summaries(len, fns, path_cond, out, fresh_id);
        }
        VirExpr::ForallRange { lo, hi, .. } => {
            collect_call_summaries(lo, fns, path_cond, out, fresh_id);
            collect_call_summaries(hi, fns, path_cond, out, fresh_id);
        }
        _ => {}
    }
}

