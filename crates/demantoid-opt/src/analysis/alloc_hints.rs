//! Compiler Allocation Intelligence (DME Phase 2):
//! Infers loop-driven growth patterns for local `Array` and `String` bindings so LLVM codegen
//! can pre-reserve capacity (`with_capacity`) and eliminate repeated intermediate `realloc` storms.

use std::collections::HashMap;

use demantoid_ast::*;

use super::facts::eval_const_i128;
use super::types::{CollectedFn, ContainerAllocHint, ProgramAnalysis, SharedIndex};

const DEFAULT_DYNAMIC_ARRAY_CAP: usize = 64;
const DEFAULT_DYNAMIC_STRING_CAP: usize = 128;
const MAX_INFERRED_CAP: usize = 1_048_576;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CandidateKind {
    EmptyArray,
    EmptyString,
}

pub(super) fn compute_container_alloc_hints(
    all_fns: &[CollectedFn<'_>],
    index: &SharedIndex<'_>,
    analysis: &mut ProgramAnalysis,
) {
    for cf in all_fns {
        if cf.no_alloc || cf.is_generic {
            continue;
        }
        let Some(FnBody::Block(stmts)) = &cf.decl.body else {
            continue;
        };
        let Some(info) = analysis.fn_info.get(&cf.key) else {
            continue;
        };
        let hints = analyze_fn_body(stmts, &index.const_vals, &info.stack_promoted_arrays);
        if !hints.is_empty() {
            if let Some(info_mut) = analysis.fn_info.get_mut(&cf.key) {
                info_mut.container_alloc_hints = hints;
            }
        }
    }
}

fn analyze_fn_body(
    body: &[Stmt],
    const_vals: &HashMap<String, i128>,
    already_stack: &HashMap<String, usize>,
) -> HashMap<String, ContainerAllocHint> {
    let mut candidates: HashMap<String, CandidateKind> = HashMap::new();
    let mut local_consts: HashMap<String, i128> = const_vals.clone();
    let mut hints: HashMap<String, ContainerAllocHint> = HashMap::new();

    collect_candidates_and_loop_growth(
        body,
        &mut local_consts,
        &mut candidates,
        already_stack,
        None,
        &mut hints,
    );
    hints
}

fn is_empty_array_ctor(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::ArrayLit(elems) => elems.is_empty(),
        ExprKind::Call { callee, args, .. } if args.is_empty() => {
            if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                if field == "new" {
                    return match &base.kind {
                        ExprKind::Ident(n) => n == "Array",
                        ExprKind::Call { callee: inner, .. } => {
                            matches!(&inner.kind, ExprKind::Ident(n) if n == "Array")
                        }
                        _ => false,
                    };
                }
            }
            false
        }
        _ => false,
    }
}

fn is_empty_string_ctor(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::StringLit(s) => s.is_empty(),
        ExprKind::Call { callee, args, .. } if args.is_empty() => {
            if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                if field == "new" {
                    return matches!(&base.kind, ExprKind::Ident(n) if n == "String");
                }
            }
            false
        }
        _ => false,
    }
}

fn extract_assign_ident(target: &AssignTarget) -> Option<&str> {
    let AssignTarget::Expr(lhs) = target else {
        return None;
    };
    match &lhs.kind {
        ExprKind::Ident(name) => Some(name.as_str()),
        ExprKind::Unary {
            op: UnaryOp::Mut,
            expr,
        } => match &expr.kind {
            ExprKind::Ident(name) => Some(name.as_str()),
            _ => None,
        },
        _ => None,
    }
}

fn eval_const_loop_iters(iter: &Expr, consts: &HashMap<String, i128>) -> Option<usize> {
    let ExprKind::Range {
        start,
        end,
        inclusive,
    } = &iter.kind
    else {
        return None;
    };
    let lo = eval_const_i128(start.as_deref()?, consts)?;
    let hi = eval_const_i128(end.as_deref()?, consts)?;
    let count = if *inclusive {
        hi.checked_sub(lo)?.checked_add(1)?
    } else {
        hi.checked_sub(lo)?
    };
    if count <= 0 {
        return None;
    }
    usize::try_from(count).ok()
}

fn eval_const_while_iters(
    cond: &Expr,
    body: &[Stmt],
    consts: &HashMap<String, i128>,
) -> Option<usize> {
    let ExprKind::Binary { op, left, right } = &cond.kind else {
        return None;
    };
    if !matches!(op, BinOp::Lt | BinOp::Le) {
        return None;
    }
    let ExprKind::Ident(var) = &left.kind else {
        return None;
    };
    let start = *consts.get(var)?;
    let bound = eval_const_i128(right, consts)?;
    // Verify the loop body increments `var` by +1 at top level (e.g. `i += 1` or `i = i + 1`).
    let has_unit_inc = body.iter().any(|s| match &s.kind {
        StmtKind::Assign {
            target: AssignTarget::Expr(lhs),
            op: AssignOp::AddAssign,
            value,
        } if matches!(&lhs.kind, ExprKind::Ident(n) if n == var) => {
            eval_const_i128(value, consts) == Some(1)
        }
        StmtKind::Assign {
            target: AssignTarget::Expr(lhs),
            op: AssignOp::Assign,
            value,
        } if matches!(&lhs.kind, ExprKind::Ident(n) if n == var) => {
            if let ExprKind::Binary {
                op: BinOp::Add,
                left: al,
                right: ar,
            } = &value.kind
            {
                (matches!(&al.kind, ExprKind::Ident(n) if n == var)
                    && eval_const_i128(ar, consts) == Some(1))
                    || (matches!(&ar.kind, ExprKind::Ident(n) if n == var)
                        && eval_const_i128(al, consts) == Some(1))
            } else {
                false
            }
        }
        _ => false,
    });
    if !has_unit_inc {
        return None;
    }
    let count = if *op == BinOp::Le {
        bound.checked_sub(start)?.checked_add(1)?
    } else {
        bound.checked_sub(start)?
    };
    if count <= 0 {
        return None;
    }
    usize::try_from(count).ok()
}

fn collect_candidates_and_loop_growth(
    stmts: &[Stmt],
    local_consts: &mut HashMap<String, i128>,
    candidates: &mut HashMap<String, CandidateKind>,
    already_stack: &HashMap<String, usize>,
    loop_iters: Option<Option<usize>>,
    hints: &mut HashMap<String, ContainerAllocHint>,
) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::TypedLet { name, value, .. } => {
                if loop_iters.is_none() {
                    if let Some(v) = eval_const_i128(value, local_consts) {
                        local_consts.insert(name.clone(), v);
                    }
                    if !already_stack.contains_key(name) {
                        if is_empty_array_ctor(value) {
                            candidates.insert(name.clone(), CandidateKind::EmptyArray);
                        } else if is_empty_string_ctor(value) {
                            candidates.insert(name.clone(), CandidateKind::EmptyString);
                        }
                    }
                }
                if let Some(iters) = loop_iters {
                    scan_expr_for_growth(value, candidates, iters, hints);
                }
            }
            StmtKind::Assign { target, op, value } => {
                if *op == AssignOp::Assign {
                    if let Some(name) = extract_assign_ident(target) {
                        if loop_iters.is_none() && !candidates.contains_key(name) {
                            if let Some(v) = eval_const_i128(value, local_consts) {
                                local_consts.insert(name.to_string(), v);
                            }
                            if !already_stack.contains_key(name) {
                                if is_empty_array_ctor(value) {
                                    candidates.insert(name.to_string(), CandidateKind::EmptyArray);
                                } else if is_empty_string_ctor(value) {
                                    candidates.insert(name.to_string(), CandidateKind::EmptyString);
                                }
                            }
                        } else if loop_iters.is_none() {
                            local_consts.remove(name);
                            candidates.remove(name);
                        }
                    }
                }
                if let Some(iters) = loop_iters {
                    scan_expr_for_growth(value, candidates, iters, hints);
                }
            }
            StmtKind::Expr(e) => {
                if let Some(iters) = loop_iters {
                    scan_expr_for_growth(e, candidates, iters, hints);
                }
            }
            StmtKind::For { iter, body, .. } => {
                let const_iters = eval_const_loop_iters(iter, local_consts);
                let nested_iters = match loop_iters {
                    None => Some(const_iters),
                    Some(Some(outer)) => Some(const_iters.and_then(|inner| outer.checked_mul(inner))),
                    Some(None) => Some(None),
                };
                collect_candidates_and_loop_growth(
                    body,
                    local_consts,
                    candidates,
                    already_stack,
                    nested_iters,
                    hints,
                );
            }
            StmtKind::While { cond, body, .. } => {
                let const_iters = eval_const_while_iters(cond, body, local_consts);
                let nested_iters = match loop_iters {
                    None => Some(const_iters),
                    Some(Some(outer)) => Some(const_iters.and_then(|inner| outer.checked_mul(inner))),
                    Some(None) => Some(None),
                };
                collect_candidates_and_loop_growth(
                    body,
                    local_consts,
                    candidates,
                    already_stack,
                    nested_iters,
                    hints,
                );
            }
            _ => {}
        }
    }
}

fn scan_expr_for_growth(
    expr: &Expr,
    candidates: &HashMap<String, CandidateKind>,
    iters: Option<usize>,
    hints: &mut HashMap<String, ContainerAllocHint>,
) {
    match &expr.kind {
        ExprKind::Binary {
            op: BinOp::Shl,
            left,
            right,
        } => {
            if let ExprKind::Ident(name) = &left.kind {
                record_string_growth(name, Some(right), candidates, iters, hints);
            }
        }
        ExprKind::If {
            then_branch,
            elsifs,
            else_branch,
            ..
        } => {
            for s in then_branch {
                if let StmtKind::Expr(e) = &s.kind {
                    scan_expr_for_growth(e, candidates, iters, hints);
                }
            }
            for (_, eb) in elsifs {
                for s in eb {
                    if let StmtKind::Expr(e) = &s.kind {
                        scan_expr_for_growth(e, candidates, iters, hints);
                    }
                }
            }
            if let Some(eb) = else_branch {
                for s in eb {
                    if let StmtKind::Expr(e) = &s.kind {
                        scan_expr_for_growth(e, candidates, iters, hints);
                    }
                }
            }
        }
        ExprKind::Match { arms, .. } => {
            for arm in arms {
                for s in &arm.body {
                    if let StmtKind::Expr(e) = &s.kind {
                        scan_expr_for_growth(e, candidates, iters, hints);
                    }
                }
            }
        }
        ExprKind::Call { callee, args, .. } => {
            if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                if let ExprKind::Ident(name) = &base.kind {
                    match field.as_str() {
                        "push!" => {
                            if let Some(&kind) = candidates.get(name) {
                                match kind {
                                    CandidateKind::EmptyArray => {
                                        record_array_growth(name, iters, hints);
                                    }
                                    CandidateKind::EmptyString => {
                                        let arg0 = args.first().map(|a| &a.value);
                                        record_string_growth(name, arg0, candidates, iters, hints);
                                    }
                                }
                            }
                        }
                        "push_str!" | "push_byte!" | "push_char!" | "push_i64!" | "push_u64!" => {
                            let arg0 = if field == "push_byte!" || field == "push_char!" {
                                None
                            } else {
                                args.first().map(|a| &a.value)
                            };
                            record_string_growth(name, arg0, candidates, iters, hints);
                        }
                        _ => {}
                    }
                }
            }
            for a in args {
                scan_expr_for_growth(&a.value, candidates, iters, hints);
            }
        }
        _ => {}
    }
}

fn record_array_growth(
    name: &str,
    iters: Option<usize>,
    hints: &mut HashMap<String, ContainerAllocHint>,
) {
    let est = match iters {
        Some(n) => n.clamp(16, MAX_INFERRED_CAP),
        None => DEFAULT_DYNAMIC_ARRAY_CAP,
    };
    hints
        .entry(name.to_string())
        .and_modify(|h| {
            if let ContainerAllocHint::ArrayPreReserve(cur) = h {
                *cur = (*cur).max(est);
            }
        })
        .or_insert(ContainerAllocHint::ArrayPreReserve(est));
}

fn record_string_growth(
    name: &str,
    arg: Option<&Expr>,
    candidates: &HashMap<String, CandidateKind>,
    iters: Option<usize>,
    hints: &mut HashMap<String, ContainerAllocHint>,
) {
    if candidates.get(name) != Some(&CandidateKind::EmptyString) {
        return;
    }
    let step_bytes = match arg.map(|e| &e.kind) {
        Some(ExprKind::StringLit(s)) => s.len().max(1),
        None => 1,
        _ => 8,
    };
    let est = match iters {
        Some(n) => n.saturating_mul(step_bytes).clamp(64, MAX_INFERRED_CAP),
        None => DEFAULT_DYNAMIC_STRING_CAP,
    };
    hints
        .entry(name.to_string())
        .and_modify(|h| {
            if let ContainerAllocHint::StringPreReserve(cur) = h {
                *cur = (*cur).max(est);
            }
        })
        .or_insert(ContainerAllocHint::StringPreReserve(est));
}
