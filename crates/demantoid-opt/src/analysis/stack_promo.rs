use std::collections::{HashMap, HashSet};

use demantoid_ast::*;

use super::facts::eval_const_i128;
use super::types::{CollectedFn, ProgramAnalysis, SharedIndex};

// ============================================================================
// Wave 7 (Item #9): MVS Stack Promotion Analysis for Small Non-Escaping Arrays
// ============================================================================

fn eval_const_cap(
    expr: &Expr,
    const_vals: &HashMap<String, i128>,
    const_params: Option<&HashMap<String, i64>>,
    local_consts: &HashMap<String, i64>,
) -> Option<usize> {
    let val: i128 = match &expr.kind {
        ExprKind::FieldAccess { base, field, .. }
            if matches!(
                field.as_str(),
                "to_u64" | "to_i64" | "to_size" | "to_int" | "to_u32" | "to_i32"
            ) =>
        {
            return eval_const_cap(base, const_vals, const_params, local_consts);
        }
        ExprKind::Ident(name) => {
            if let Some(&v) = local_consts.get(name) {
                v as i128
            } else if let Some(v) = const_params.and_then(|m| m.get(name).copied()) {
                v as i128
            } else if let Some(&v) = const_vals.get(name) {
                v
            } else {
                return None;
            }
        }
        _ => eval_const_i128(expr, const_vals)?,
    };
    if val > 0 && val <= 4096 {
        Some(val as usize)
    } else {
        None
    }
}

fn is_array_with_capacity_expr(expr: &Expr) -> Option<&Expr> {
    let ExprKind::Call { callee, args, .. } = &expr.kind else {
        return None;
    };
    if args.len() != 1 {
        return None;
    }
    let ExprKind::FieldAccess { base, field, .. } = &callee.kind else {
        return None;
    };
    if field != "with_capacity" {
        return None;
    }
    let is_arr = match &base.kind {
        ExprKind::Ident(n) => n == "Array",
        ExprKind::Call { callee: inner, .. } => {
            matches!(&inner.kind, ExprKind::Ident(n) if n == "Array")
        }
        _ => false,
    };
    if is_arr {
        Some(&args[0].value)
    } else {
        None
    }
}

pub(super) fn collect_const_param_vals(
    all_fns: &[CollectedFn<'_>],
    index: &SharedIndex<'_>,
    recursive_fns: &HashSet<String>,
    analysis: &ProgramAnalysis,
) -> HashMap<String, HashMap<String, i64>> {
    // Only sound for internal functions in programs with `main`.
    if !index.known_free_fns.contains("main") {
        return HashMap::new();
    }

    // Collect any function name whose address may be taken (used outside call callee position).
    let mut addr_taken: HashSet<String> = HashSet::new();
    fn mark_addr_taken_expr(e: &Expr, in_callee: bool, out: &mut HashSet<String>) {
        match &e.kind {
            ExprKind::Ident(n) => {
                if !in_callee {
                    out.insert(n.clone());
                }
            }
            ExprKind::FieldAccess { base, field, .. } => {
                mark_addr_taken_expr(base, false, out);
                if !in_callee {
                    out.insert(field.clone());
                }
            }
            ExprKind::MethodRef { receiver, method } => {
                mark_addr_taken_expr(receiver, false, out);
                out.insert(method.clone());
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                mark_addr_taken_expr(callee, true, out);
                for a in args {
                    mark_addr_taken_expr(&a.value, false, out);
                }
                if let Some(b) = block {
                    for s in &b.body {
                        mark_addr_taken_stmt(s, out);
                    }
                }
            }
            ExprKind::Binary { left, right, .. } => {
                mark_addr_taken_expr(left, false, out);
                mark_addr_taken_expr(right, false, out);
            }
            ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => {
                mark_addr_taken_expr(expr, false, out);
            }
            ExprKind::Index { base, index } => {
                mark_addr_taken_expr(base, false, out);
                mark_addr_taken_expr(index, false, out);
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                for x in es {
                    mark_addr_taken_expr(x, false, out);
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                match cond.as_ref() {
                    IfCond::Expr(c) | IfCond::Binding { value: c, .. } => {
                        mark_addr_taken_expr(c, false, out)
                    }
                }
                for s in then_branch {
                    mark_addr_taken_stmt(s, out);
                }
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            mark_addr_taken_expr(e, false, out)
                        }
                    }
                    for s in b {
                        mark_addr_taken_stmt(s, out);
                    }
                }
                if let Some(eb) = else_branch {
                    for s in eb {
                        mark_addr_taken_stmt(s, out);
                    }
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                mark_addr_taken_expr(scrutinee, false, out);
                for arm in arms {
                    for s in &arm.body {
                        mark_addr_taken_stmt(s, out);
                    }
                }
            }
            ExprKind::Lambda {
                body, block_body, ..
            } => {
                mark_addr_taken_expr(body, false, out);
                if let Some(stmts) = block_body {
                    for s in stmts {
                        mark_addr_taken_stmt(s, out);
                    }
                }
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                for s in body {
                    mark_addr_taken_stmt(s, out);
                }
            }
            _ => {}
        }
    }
    fn mark_addr_taken_stmt(s: &Stmt, out: &mut HashSet<String>) {
        match &s.kind {
            StmtKind::Expr(e)
            | StmtKind::TypedLet { value: e, .. }
            | StmtKind::Assign { value: e, .. } => mark_addr_taken_expr(e, false, out),
            StmtKind::Return { value, .. } => {
                if let Some(v) = value {
                    mark_addr_taken_expr(v, false, out);
                }
            }
            StmtKind::While { cond, body, .. } => {
                mark_addr_taken_expr(cond, false, out);
                for st in body {
                    mark_addr_taken_stmt(st, out);
                }
            }
            StmtKind::For { iter, body, .. } => {
                mark_addr_taken_expr(iter, false, out);
                for st in body {
                    mark_addr_taken_stmt(st, out);
                }
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                for st in body {
                    mark_addr_taken_stmt(st, out);
                }
            }
            StmtKind::Break { .. } | StmtKind::Next { .. } => {}
        }
    }

    // Lattice: None = unseen, Some(Some(k)) = unique const k, Some(None) = varying
    let mut lattice: HashMap<(String, usize), Option<i64>> = HashMap::new();
    fn visit_calls_expr(
        e: &Expr,
        const_vals: &HashMap<String, i128>,
        known_free_fns: &HashSet<String>,
        lattice: &mut HashMap<(String, usize), Option<i64>>,
    ) {
        match &e.kind {
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                if let ExprKind::Ident(fname) = &callee.kind {
                    if known_free_fns.contains(fname) {
                        for (idx, a) in args.iter().enumerate() {
                            if a.name.is_some() {
                                lattice.insert((fname.clone(), idx), None);
                            } else if let Some(v) = eval_const_i128(&a.value, const_vals)
                                .and_then(|x| i64::try_from(x).ok())
                            {
                                lattice
                                    .entry((fname.clone(), idx))
                                    .and_modify(|cur| {
                                        if *cur != Some(v) {
                                            *cur = None;
                                        }
                                    })
                                    .or_insert(Some(v));
                            } else {
                                lattice.insert((fname.clone(), idx), None);
                            }
                        }
                    }
                }
                visit_calls_expr(callee, const_vals, known_free_fns, lattice);
                for a in args {
                    visit_calls_expr(&a.value, const_vals, known_free_fns, lattice);
                }
                if let Some(b) = block {
                    for s in &b.body {
                        visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                    }
                }
            }
            ExprKind::Binary { left, right, .. } => {
                visit_calls_expr(left, const_vals, known_free_fns, lattice);
                visit_calls_expr(right, const_vals, known_free_fns, lattice);
            }
            ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => {
                visit_calls_expr(expr, const_vals, known_free_fns, lattice);
            }
            ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                visit_calls_expr(base, const_vals, known_free_fns, lattice);
            }
            ExprKind::Index { base, index } => {
                visit_calls_expr(base, const_vals, known_free_fns, lattice);
                visit_calls_expr(index, const_vals, known_free_fns, lattice);
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                for x in es {
                    visit_calls_expr(x, const_vals, known_free_fns, lattice);
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                match cond.as_ref() {
                    IfCond::Expr(c) | IfCond::Binding { value: c, .. } => {
                        visit_calls_expr(c, const_vals, known_free_fns, lattice)
                    }
                }
                for s in then_branch {
                    visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                }
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            visit_calls_expr(e, const_vals, known_free_fns, lattice)
                        }
                    }
                    for s in b {
                        visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                    }
                }
                if let Some(eb) = else_branch {
                    for s in eb {
                        visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                    }
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                visit_calls_expr(scrutinee, const_vals, known_free_fns, lattice);
                for arm in arms {
                    for s in &arm.body {
                        visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                    }
                }
            }
            ExprKind::Lambda {
                body, block_body, ..
            } => {
                visit_calls_expr(body, const_vals, known_free_fns, lattice);
                if let Some(stmts) = block_body {
                    for s in stmts {
                        visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                    }
                }
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                for s in body {
                    visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                }
            }
            _ => {}
        }
    }
    fn visit_calls_stmt(
        s: &Stmt,
        const_vals: &HashMap<String, i128>,
        known_free_fns: &HashSet<String>,
        lattice: &mut HashMap<(String, usize), Option<i64>>,
    ) {
        match &s.kind {
            StmtKind::Expr(e)
            | StmtKind::TypedLet { value: e, .. }
            | StmtKind::Assign { value: e, .. } => {
                visit_calls_expr(e, const_vals, known_free_fns, lattice)
            }
            StmtKind::Return { value, .. } => {
                if let Some(v) = value {
                    visit_calls_expr(v, const_vals, known_free_fns, lattice);
                }
            }
            StmtKind::While { cond, body, .. } => {
                visit_calls_expr(cond, const_vals, known_free_fns, lattice);
                for st in body {
                    visit_calls_stmt(st, const_vals, known_free_fns, lattice);
                }
            }
            StmtKind::For { iter, body, .. } => {
                visit_calls_expr(iter, const_vals, known_free_fns, lattice);
                for st in body {
                    visit_calls_stmt(st, const_vals, known_free_fns, lattice);
                }
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                for st in body {
                    visit_calls_stmt(st, const_vals, known_free_fns, lattice);
                }
            }
            StmtKind::Break { .. } | StmtKind::Next { .. } => {}
        }
    }

    for f in all_fns {
        if let Some(body) = &f.decl.body {
            match body {
                FnBody::Expr(e) => {
                    mark_addr_taken_expr(e, false, &mut addr_taken);
                    visit_calls_expr(e, &index.const_vals, &index.known_free_fns, &mut lattice);
                }
                FnBody::Block(stmts) => {
                    for s in stmts {
                        mark_addr_taken_stmt(s, &mut addr_taken);
                        visit_calls_stmt(s, &index.const_vals, &index.known_free_fns, &mut lattice);
                    }
                }
            }
        }
    }

    let mut out: HashMap<String, HashMap<String, i64>> = HashMap::new();
    for f in all_fns {
        if f.owner.is_some()
            || f.is_generic
            || f.decl.name == "main"
            || recursive_fns.contains(&f.key)
            || addr_taken.contains(&f.decl.name)
        {
            continue;
        }
        let Some(info) = analysis.fn_info.get(&f.key) else {
            continue;
        };
        if !info.can_internalize {
            continue;
        }
        let mut f_consts = HashMap::new();
        for (idx, p) in f.decl.params.iter().enumerate() {
            if let Param::Regular {
                mode,
                name,
                default: None,
                ..
            } = p
            {
                if *mode != ParamMode::Mut && !info.mutated_params.contains(name) {
                    if let Some(Some(k)) = lattice.get(&(f.decl.name.clone(), idx)) {
                        f_consts.insert(name.clone(), *k);
                    }
                }
            }
        }
        if !f_consts.is_empty() {
            out.insert(f.key.clone(), f_consts);
        }
    }
    out
}

/// Checks whether a `mut` parameter `pname` of `f` is guaranteed never to grow/reallocate
/// or be reassigned inside `f` (e.g. `advance!(mut bodies, dt)` only indexes `bodies[i]`).
pub(super) fn is_non_growing_mut_param(f: &FnDecl, pname: &str) -> bool {
    fn check_expr(e: &Expr, pname: &str) -> bool {
        match &e.kind {
            ExprKind::Ident(n) => n != pname,
            ExprKind::Index { base, index } => {
                let base_ok = matches!(&base.kind, ExprKind::Ident(n) if n == pname)
                    || check_expr(base, pname);
                base_ok && check_expr(index, pname)
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if matches!(&base.kind, ExprKind::Ident(n) if n == pname) {
                    matches!(field.as_str(), "len" | "is_empty?" | "empty?")
                } else {
                    check_expr(base, pname)
                }
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                let callee_ok = match &callee.kind {
                    ExprKind::FieldAccess { base, field, .. }
                        if matches!(&base.kind, ExprKind::Ident(n) if n == pname) =>
                    {
                        matches!(field.as_str(), "len" | "is_empty?" | "empty?" | "get")
                    }
                    _ => check_expr(callee, pname),
                };
                callee_ok
                    && args.iter().all(|a| check_expr(&a.value, pname))
                    && block
                        .as_ref()
                        .is_none_or(|b| b.body.iter().all(|s| check_stmt(s, pname)))
            }
            ExprKind::Binary { left, right, .. } => {
                check_expr(left, pname) && check_expr(right, pname)
            }
            ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => check_expr(expr, pname),
            ExprKind::Range { start, end, .. } => {
                start.as_ref().is_none_or(|s| check_expr(s, pname))
                    && end.as_ref().is_none_or(|en| check_expr(en, pname))
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                es.iter().all(|x| check_expr(x, pname))
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let cond_ok = match cond.as_ref() {
                    IfCond::Expr(c) | IfCond::Binding { value: c, .. } => check_expr(c, pname),
                };
                cond_ok
                    && then_branch.iter().all(|s| check_stmt(s, pname))
                    && elsifs.iter().all(|(c, b)| {
                        let ok = match c {
                            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                                check_expr(e, pname)
                            }
                        };
                        ok && b.iter().all(|s| check_stmt(s, pname))
                    })
                    && else_branch
                        .as_ref()
                        .is_none_or(|eb| eb.iter().all(|s| check_stmt(s, pname)))
            }
            ExprKind::Match { scrutinee, arms } => {
                check_expr(scrutinee, pname)
                    && arms
                        .iter()
                        .all(|a| a.body.iter().all(|s| check_stmt(s, pname)))
            }
            ExprKind::StructUpdate { base, updates } => {
                check_expr(base, pname) && updates.iter().all(|(_, v)| check_expr(v, pname))
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => body.iter().all(|s| check_stmt(s, pname)),
            ExprKind::InlineAsm(_) => false,
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::StringLit(_)
            | ExprKind::Symbol(_)
            | ExprKind::Nil
            | ExprKind::FieldRef(_) => true,
            _ => false,
        }
    }
    fn check_stmt(s: &Stmt, pname: &str) -> bool {
        match &s.kind {
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => check_expr(e, pname),
            StmtKind::Assign { target, value, .. } => {
                let target_ok = match target {
                    AssignTarget::Expr(e) => {
                        // Direct reassignment `pname = ...` is disallowed; `pname[i] = ...` or `pname[i].x = ...` is allowed.
                        if matches!(&e.kind, ExprKind::Ident(n) if n == pname) {
                            false
                        } else {
                            check_expr(e, pname)
                        }
                    }
                    AssignTarget::Multi(es) => es.iter().all(|e| {
                        !matches!(&e.kind, ExprKind::Ident(n) if n == pname)
                            && check_expr(e, pname)
                    }),
                    AssignTarget::Tuple(names) => !names.iter().any(|n| n == pname),
                    AssignTarget::StructFields(fs) => !fs.iter().any(|(_, b)| b == pname),
                };
                target_ok && check_expr(value, pname)
            }
            StmtKind::Return { value, guard } => {
                value.as_ref().is_none_or(|v| check_expr(v, pname))
                    && guard.as_ref().is_none_or(|g| match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => check_expr(e, pname),
                    })
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                guard.as_ref().is_none_or(|g| match g {
                    PostfixGuard::If(e) | PostfixGuard::Unless(e) => check_expr(e, pname),
                })
            }
            StmtKind::While { cond, body, .. } => {
                check_expr(cond, pname) && body.iter().all(|st| check_stmt(st, pname))
            }
            StmtKind::For { iter, body, .. } => {
                check_expr(iter, pname) && body.iter().all(|st| check_stmt(st, pname))
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                body.iter().all(|st| check_stmt(st, pname))
            }
        }
    }
    match &f.body {
        Some(FnBody::Expr(e)) => check_expr(e, pname),
        Some(FnBody::Block(stmts)) => stmts.iter().all(|s| check_stmt(s, pname)),
        None => false,
    }
}

pub(super) fn compute_stack_promoted_arrays(
    all_fns: &[CollectedFn<'_>],
    index: &SharedIndex<'_>,
    recursive_fns: &HashSet<String>,
    analysis: &mut ProgramAnalysis,
) {
    let const_params = collect_const_param_vals(all_fns, index, recursive_fns, analysis);

    let mut non_growing_mut_params: HashSet<(String, String)> = HashSet::new();
    for f in all_fns {
        if f.is_generic {
            continue;
        }
        for p in &f.decl.params {
            if let Param::Regular {
                mode: ParamMode::Mut,
                name,
                ..
            } = p
            {
                if is_non_growing_mut_param(f.decl, name) {
                    non_growing_mut_params.insert((f.key.clone(), name.clone()));
                }
            }
        }
    }

    for f in all_fns {
        if f.is_generic || recursive_fns.contains(&f.key) {
            continue;
        }
        let Some(FnBody::Block(stmts)) = &f.decl.body else {
            continue;
        };
        let fn_const_params = const_params.get(&f.key);
        let param_names: HashSet<&str> = f
            .decl
            .params
            .iter()
            .filter_map(|p| match p {
                Param::Regular { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();

        // Collect top-level scalar integer initializations (e.g. `i = 0`, `n = 10`)
        let mut local_init_ints: HashMap<String, (usize, i64)> = HashMap::new();
        let mut local_consts: HashMap<String, i64> = HashMap::new();
        let mut mutated_locals: HashSet<String> = HashSet::new();
        let mut candidates: Vec<(String, usize, bool, usize)> = Vec::new();
        let mut seen_vars: HashSet<String> = HashSet::new();

        for (idx, stmt) in stmts.iter().enumerate() {
            match &stmt.kind {
                StmtKind::TypedLet { name, value, .. } => {
                    if !param_names.contains(name.as_str()) && seen_vars.insert(name.clone()) {
                        if let Some(cap_expr) = is_array_with_capacity_expr(value) {
                            if let Some(cap) = eval_const_cap(
                                cap_expr,
                                &index.const_vals,
                                fn_const_params,
                                &local_consts,
                            ) {
                                candidates.push((name.clone(), cap, false, idx));
                            }
                        } else if let ExprKind::ArrayLit(elems) = &value.kind {
                            if !elems.is_empty()
                                && elems.len() <= 4096
                                && !elems.iter().any(|e| matches!(e.kind, ExprKind::Spread(_)))
                            {
                                candidates.push((name.clone(), elems.len(), true, idx));
                            }
                        } else if let Some(v) = eval_const_i128(value, &index.const_vals)
                            .and_then(|x| i64::try_from(x).ok())
                        {
                            local_init_ints.insert(name.clone(), (idx, v));
                            local_consts.insert(name.clone(), v);
                        }
                    } else {
                        mutated_locals.insert(name.clone());
                        local_consts.remove(name);
                    }
                }
                StmtKind::Assign {
                    target: AssignTarget::Expr(lhs),
                    op,
                    value,
                } => {
                    let lhs_ident = match &lhs.kind {
                        ExprKind::Ident(name) => Some(name),
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            expr: inner,
                        } => match &inner.kind {
                            ExprKind::Ident(name) => Some(name),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some(name) = lhs_ident {
                        if *op == AssignOp::Assign
                            && !param_names.contains(name.as_str())
                            && seen_vars.insert(name.clone())
                        {
                            if let Some(cap_expr) = is_array_with_capacity_expr(value) {
                                if let Some(cap) = eval_const_cap(
                                    cap_expr,
                                    &index.const_vals,
                                    fn_const_params,
                                    &local_consts,
                                ) {
                                    candidates.push((name.clone(), cap, false, idx));
                                }
                            } else if let ExprKind::ArrayLit(elems) = &value.kind {
                                if !elems.is_empty()
                                    && elems.len() <= 4096
                                    && !elems.iter().any(|e| matches!(e.kind, ExprKind::Spread(_)))
                                {
                                    candidates.push((name.clone(), elems.len(), true, idx));
                                }
                            } else if let Some(v) = eval_const_i128(value, &index.const_vals)
                                .and_then(|x| i64::try_from(x).ok())
                            {
                                local_init_ints.insert(name.clone(), (idx, v));
                                local_consts.insert(name.clone(), v);
                            }
                        } else {
                            mutated_locals.insert(name.clone());
                            local_consts.remove(name);
                        }
                    }
                }
                _ => {}
            }
        }

        if candidates.is_empty() {
            continue;
        }

        let mut promoted: HashMap<String, usize> = HashMap::new();
        for (var, cap, is_literal, decl_idx) in candidates {
            if check_stack_promotable_array(
                stmts,
                &var,
                cap,
                is_literal,
                decl_idx,
                index,
                fn_const_params,
                &local_consts,
                &local_init_ints,
                &non_growing_mut_params,
                analysis,
            ) {
                promoted.insert(var, cap);
            }
        }
        if !promoted.is_empty() {
            if let Some(info) = analysis.fn_info.get_mut(&f.key) {
                info.stack_promoted_arrays = promoted;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn check_stack_promotable_array(
    stmts: &[Stmt],
    var: &str,
    cap: usize,
    is_literal: bool,
    decl_idx: usize,
    index: &SharedIndex<'_>,
    fn_const_params: Option<&HashMap<String, i64>>,
    local_consts: &HashMap<String, i64>,
    local_init_ints: &HashMap<String, (usize, i64)>,
    non_growing_mut_params: &HashSet<(String, String)>,
    analysis: &ProgramAnalysis,
) -> bool {
    struct ScanCtx<'a> {
        var: &'a str,
        index: &'a SharedIndex<'a>,
        non_growing_mut_params: &'a HashSet<(String, String)>,
        analysis: &'a ProgramAnalysis,
        escaped: bool,
        reassigned: bool,
        push_count: usize,
    }

    fn scan_expr(e: &Expr, ctx: &mut ScanCtx<'_>) {
        if ctx.escaped || ctx.reassigned {
            return;
        }
        match &e.kind {
            ExprKind::Ident(n) => {
                if n == ctx.var {
                    // Bare use of `var` in value position (return, literal, unknown call, etc.) escapes!
                    ctx.escaped = true;
                }
            }
            ExprKind::Index { base, index } => {
                if !matches!(&base.kind, ExprKind::Ident(n) if n == ctx.var) {
                    scan_expr(base, ctx);
                }
                scan_expr(index, ctx);
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if matches!(&base.kind, ExprKind::Ident(n) if n == ctx.var) {
                    if !matches!(field.as_str(), "len" | "is_empty?" | "empty?") {
                        ctx.escaped = true;
                    }
                } else {
                    scan_expr(base, ctx);
                }
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                // Method call on `var`: `var.push!(...)`, `var.len`, `var.get(...)`, etc.
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if matches!(&base.kind, ExprKind::Ident(n) if n == ctx.var) {
                        match field.as_str() {
                            "push!" => {
                                ctx.push_count += 1;
                                for a in args {
                                    scan_expr(&a.value, ctx);
                                }
                                if block.is_some() {
                                    ctx.escaped = true;
                                }
                                return;
                            }
                            "len" | "is_empty?" | "empty?" | "get" | "pop!" | "clear!"
                            | "first" | "last" => {
                                for a in args {
                                    scan_expr(&a.value, ctx);
                                }
                                if block.is_some() {
                                    ctx.escaped = true;
                                }
                                return;
                            }
                            _ => {
                                // `as_ptr`, `extend_bytes!`, `reserve!`, `resize!`, unknown method -> reject!
                                ctx.escaped = true;
                                return;
                            }
                        }
                    }
                }

                // Direct call to a known internal Demantoid free function passing `var` as an argument
                if let ExprKind::Ident(fname) = &callee.kind {
                    if ctx.index.known_free_fns.contains(fname) && block.is_none() {
                        if let (Some(modes), Some(callee_info)) = (
                            ctx.index.fn_param_modes.get(fname),
                            ctx.analysis.fn_info.get(fname),
                        ) {
                            for (i, a) in args.iter().enumerate() {
                                let arg_var = match &a.value.kind {
                                    ExprKind::Ident(n) => Some(n.as_str()),
                                    ExprKind::Unary {
                                        op: UnaryOp::Mut,
                                        expr: inner,
                                    } => match &inner.kind {
                                        ExprKind::Ident(n) => Some(n.as_str()),
                                        _ => None,
                                    },
                                    _ => None,
                                };
                                if a.name.is_none() && arg_var == Some(ctx.var) {
                                    if let Some((mode, pname)) = modes.get(i) {
                                        let safe_borrow = *mode == ParamMode::Borrow
                                            && callee_info.readonly_params.contains(pname)
                                            && callee_info.non_capturing_params.contains(pname);
                                        let safe_mut = *mode == ParamMode::Mut
                                            && callee_info.non_capturing_params.contains(pname)
                                            && ctx
                                                .non_growing_mut_params
                                                .contains(&(fname.clone(), pname.clone()));
                                        if safe_borrow || safe_mut {
                                            continue;
                                        }
                                    }
                                    ctx.escaped = true;
                                    return;
                                }
                                scan_expr(&a.value, ctx);
                            }
                            return;
                        }
                    }
                }

                scan_expr(callee, ctx);
                for a in args {
                    scan_expr(&a.value, ctx);
                }
                if let Some(b) = block {
                    for s in &b.body {
                        scan_stmt(s, ctx);
                    }
                }
            }
            ExprKind::Binary { left, right, .. } => {
                scan_expr(left, ctx);
                scan_expr(right, ctx);
            }
            ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => scan_expr(expr, ctx),
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    scan_expr(s, ctx);
                }
                if let Some(en) = end {
                    scan_expr(en, ctx);
                }
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                for x in es {
                    scan_expr(x, ctx);
                }
            }
            ExprKind::MapLit(pairs) => {
                for (k, v) in pairs {
                    scan_expr(k, ctx);
                    scan_expr(v, ctx);
                }
            }
            ExprKind::StructUpdate { base, updates } => {
                scan_expr(base, ctx);
                for (_, v) in updates {
                    scan_expr(v, ctx);
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                match cond.as_ref() {
                    IfCond::Expr(c) | IfCond::Binding { value: c, .. } => scan_expr(c, ctx),
                }
                for s in then_branch {
                    scan_stmt(s, ctx);
                }
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => scan_expr(e, ctx),
                    }
                    for s in b {
                        scan_stmt(s, ctx);
                    }
                }
                if let Some(eb) = else_branch {
                    for s in eb {
                        scan_stmt(s, ctx);
                    }
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                scan_expr(scrutinee, ctx);
                for arm in arms {
                    for s in &arm.body {
                        scan_stmt(s, ctx);
                    }
                }
            }
            ExprKind::OrControl { expr, fallback } => {
                scan_expr(expr, ctx);
                match fallback {
                    OrFallback::Return(Some(v)) => scan_expr(v, ctx),
                    OrFallback::Block(body) => {
                        for s in body {
                            scan_stmt(s, ctx);
                        }
                    }
                    _ => {}
                }
            }
            ExprKind::Lambda {
                body, block_body, ..
            } => {
                scan_expr(body, ctx);
                if let Some(stmts) = block_body {
                    for s in stmts {
                        scan_stmt(s, ctx);
                    }
                }
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                for s in body {
                    scan_stmt(s, ctx);
                }
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    for s in &arm.body {
                        scan_stmt(s, ctx);
                    }
                }
                for s in fallback {
                    scan_stmt(s, ctx);
                }
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                for arm in arms {
                    for s in &arm.body {
                        scan_stmt(s, ctx);
                    }
                }
                for s in fallback {
                    scan_stmt(s, ctx);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(ex) = p {
                        scan_expr(ex, ctx);
                    }
                }
            }
            ExprKind::Forall { domain, body, .. } => {
                scan_expr(domain, ctx);
                scan_expr(body, ctx);
            }
            ExprKind::Path { base, .. } | ExprKind::MethodRef { receiver: base, .. } => {
                scan_expr(base, ctx);
            }
            ExprKind::InlineAsm(asm) => {
                for op in &asm.operands {
                    if let AsmOperand::In { expr, .. } = op {
                        scan_expr(expr, ctx);
                    }
                }
            }
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::StringLit(_)
            | ExprKind::Symbol(_)
            | ExprKind::Nil
            | ExprKind::FieldRef(_) => {}
        }
    }

    fn scan_stmt(s: &Stmt, ctx: &mut ScanCtx<'_>) {
        if ctx.escaped || ctx.reassigned {
            return;
        }
        match &s.kind {
            StmtKind::Expr(e) => scan_expr(e, ctx),
            StmtKind::TypedLet { name, value, .. } => {
                if name == ctx.var {
                    ctx.reassigned = true;
                }
                scan_expr(value, ctx);
            }
            StmtKind::Assign { target, value, .. } => {
                match target {
                    AssignTarget::Expr(lhs) => {
                        if matches!(&lhs.kind, ExprKind::Ident(n) if n == ctx.var) {
                            ctx.reassigned = true;
                        } else {
                            scan_expr(lhs, ctx);
                        }
                    }
                    AssignTarget::Multi(es) => {
                        for lhs in es {
                            if matches!(&lhs.kind, ExprKind::Ident(n) if n == ctx.var) {
                                ctx.reassigned = true;
                            } else {
                                scan_expr(lhs, ctx);
                            }
                        }
                    }
                    AssignTarget::Tuple(names) => {
                        if names.iter().any(|n| n == ctx.var) {
                            ctx.reassigned = true;
                        }
                    }
                    AssignTarget::StructFields(fs) => {
                        if fs.iter().any(|(_, b)| b == ctx.var) {
                            ctx.reassigned = true;
                        }
                    }
                }
                scan_expr(value, ctx);
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    scan_expr(v, ctx);
                }
                if let Some(g) = guard {
                    match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => scan_expr(e, ctx),
                    }
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(g) = guard {
                    match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => scan_expr(e, ctx),
                    }
                }
            }
            StmtKind::While { cond, body, .. } => {
                scan_expr(cond, ctx);
                for st in body {
                    scan_stmt(st, ctx);
                }
            }
            StmtKind::For { iter, body, .. } => {
                if !matches!(&iter.kind, ExprKind::Ident(n) if n == ctx.var) {
                    scan_expr(iter, ctx);
                }
                for st in body {
                    scan_stmt(st, ctx);
                }
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                for st in body {
                    scan_stmt(st, ctx);
                }
            }
        }
    }

    fn is_direct_push_stmt(s: &Stmt, var: &str) -> bool {
        let StmtKind::Expr(e) = &s.kind else {
            return false;
        };
        let ExprKind::Call { callee, .. } = &e.kind else {
            return false;
        };
        matches!(
            &callee.kind,
            ExprKind::FieldAccess { base, field, .. }
                if field == "push!" && matches!(&base.kind, ExprKind::Ident(n) if n == var)
        )
    }

    fn count_pushes_in_stmt(s: &Stmt, var: &str) -> usize {
        let mut count = 0usize;
        fn walk_expr(e: &Expr, var: &str, count: &mut usize) {
            match &e.kind {
                ExprKind::Call {
                    callee,
                    args,
                    block,
                    ..
                } => {
                    if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                        if field == "push!" && matches!(&base.kind, ExprKind::Ident(n) if n == var)
                        {
                            *count += 1;
                        }
                    }
                    walk_expr(callee, var, count);
                    for a in args {
                        walk_expr(&a.value, var, count);
                    }
                    if let Some(b) = block {
                        for st in &b.body {
                            walk_stmt(st, var, count);
                        }
                    }
                }
                ExprKind::Binary { left, right, .. } => {
                    walk_expr(left, var, count);
                    walk_expr(right, var, count);
                }
                ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => walk_expr(expr, var, count),
                ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                    walk_expr(base, var, count)
                }
                ExprKind::Index { base, index } => {
                    walk_expr(base, var, count);
                    walk_expr(index, var, count);
                }
                ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                } => {
                    match cond.as_ref() {
                        IfCond::Expr(c) | IfCond::Binding { value: c, .. } => {
                            walk_expr(c, var, count)
                        }
                    }
                    for st in then_branch {
                        walk_stmt(st, var, count);
                    }
                    for (c, b) in elsifs {
                        match c {
                            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                                walk_expr(e, var, count)
                            }
                        }
                        for st in b {
                            walk_stmt(st, var, count);
                        }
                    }
                    if let Some(eb) = else_branch {
                        for st in eb {
                            walk_stmt(st, var, count);
                        }
                    }
                }
                ExprKind::Match { scrutinee, arms } => {
                    walk_expr(scrutinee, var, count);
                    for a in arms {
                        for st in &a.body {
                            walk_stmt(st, var, count);
                        }
                    }
                }
                _ => {}
            }
        }
        fn walk_stmt(s: &Stmt, var: &str, count: &mut usize) {
            match &s.kind {
                StmtKind::Expr(e)
                | StmtKind::TypedLet { value: e, .. }
                | StmtKind::Assign { value: e, .. } => walk_expr(e, var, count),
                StmtKind::Return { value, .. } => {
                    if let Some(v) = value {
                        walk_expr(v, var, count);
                    }
                }
                StmtKind::While { cond, body, .. } => {
                    walk_expr(cond, var, count);
                    for st in body {
                        walk_stmt(st, var, count);
                    }
                }
                StmtKind::For { iter, body, .. } => {
                    walk_expr(iter, var, count);
                    for st in body {
                        walk_stmt(st, var, count);
                    }
                }
                StmtKind::Defer(body) | StmtKind::Proof(body) => {
                    for st in body {
                        walk_stmt(st, var, count);
                    }
                }
                StmtKind::Break { .. } | StmtKind::Next { .. } => {}
            }
        }
        walk_stmt(s, var, &mut count);
        count
    }

    // 1. Escape & reassignment scan on all statements after `decl_idx`.
    let mut ctx = ScanCtx {
        var,
        index,
        non_growing_mut_params,
        analysis,
        escaped: false,
        reassigned: false,
        push_count: 0,
    };
    for stmt in &stmts[decl_idx + 1..] {
        scan_stmt(stmt, &mut ctx);
        if ctx.escaped || ctx.reassigned {
            return false;
        }
    }

    // 2. Capacity bound check:
    if is_literal {
        return ctx.push_count == 0;
    }

    // For `with_capacity(cap)`:
    let mut straight_line_pushes = 0usize;
    let mut loop_push_loops = 0usize;
    let mut loop_push_bound_ok = true;

    for (rel_idx, stmt) in stmts[decl_idx + 1..].iter().enumerate() {
        let abs_idx = decl_idx + 1 + rel_idx;
        let stmt_pushes = count_pushes_in_stmt(stmt, var);
        if stmt_pushes == 0 {
            continue;
        }
        if is_direct_push_stmt(stmt, var) && stmt_pushes == 1 {
            straight_line_pushes += 1;
            continue;
        }
        // Check if this is a single counted `while i < N` or `for i in 0...N` loop with 1 push!
        match &stmt.kind {
            StmtKind::While { cond, body, .. } if stmt_pushes == 1 => {
                loop_push_loops += 1;
                let mut ok = false;
                if let ExprKind::Binary {
                    op: BinOp::Lt,
                    left,
                    right,
                } = &cond.kind
                {
                    if let ExprKind::Ident(iv) = &left.kind {
                        if let Some(bound_n) =
                            eval_const_cap(right, &index.const_vals, fn_const_params, local_consts)
                        {
                            // Verify `iv` was initialized to 0 before this loop and not reassigned between init and loop
                            let init_zero = local_init_ints
                                .get(iv)
                                .is_some_and(|&(init_idx, v)| init_idx < abs_idx && v == 0);
                            // Verify top-level body has 1 direct push! and 1 `iv += 1` (and no other mutations to `iv`)
                            let has_direct_push =
                                body.iter().any(|bs| is_direct_push_stmt(bs, var));
                            let mut inc_count = 0usize;
                            let mut bad_iv_mut = false;
                            for bs in body {
                                if let StmtKind::Assign {
                                    target: AssignTarget::Expr(lhs),
                                    op,
                                    value,
                                } = &bs.kind
                                {
                                    if matches!(&lhs.kind, ExprKind::Ident(n) if n == iv) {
                                        if *op == AssignOp::AddAssign
                                            && eval_const_i128(value, &index.const_vals) == Some(1)
                                        {
                                            inc_count += 1;
                                        } else {
                                            bad_iv_mut = true;
                                        }
                                    }
                                }
                            }
                            if init_zero
                                && has_direct_push
                                && inc_count == 1
                                && !bad_iv_mut
                                && bound_n <= cap
                            {
                                ok = true;
                            }
                        }
                    }
                }
                if !ok {
                    loop_push_bound_ok = false;
                }
            }
            StmtKind::For { iter, body, .. } if stmt_pushes == 1 => {
                loop_push_loops += 1;
                let mut ok = false;
                if let ExprKind::Range {
                    start: Some(s),
                    end: Some(e),
                    inclusive,
                } = &iter.kind
                {
                    let start_zero = eval_const_i128(s, &index.const_vals) == Some(0);
                    if let Some(end_n) =
                        eval_const_cap(e, &index.const_vals, fn_const_params, local_consts)
                    {
                        let trips = if *inclusive { end_n + 1 } else { end_n };
                        let has_direct_push = body.iter().any(|bs| is_direct_push_stmt(bs, var));
                        if start_zero && has_direct_push && trips <= cap {
                            ok = true;
                        }
                    }
                }
                if !ok {
                    loop_push_bound_ok = false;
                }
            }
            _ => {
                // Any other push inside an if/match/nested loop -> reject!
                return false;
            }
        }
    }

    if loop_push_loops > 0 {
        loop_push_loops == 1 && straight_line_pushes == 0 && loop_push_bound_ok
    } else {
        straight_line_pushes <= cap
    }
}
