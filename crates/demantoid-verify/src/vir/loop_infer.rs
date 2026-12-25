//! Automatic inference of obvious `decreases` measures and simple counter `invariant`s
//! for `while` loops inside `verified` functions.
//!
//! All inferred clauses are still passed through the exact LIA prover (init, preservation,
//! termination) — inference NEVER bypasses soundness; it only removes boilerplate for
//! straightforward counting loops.

use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::Ty;

use super::VirExpr;

pub(super) struct InferredLoopContracts {
    pub invariants: Vec<ContractClause>,
    pub decreases: Vec<ContractClause>,
}

/// Attempts to infer obvious `invariant` and/or `decreases` clauses for a `while` loop
/// when the user omitted them. Never overrides user-written clauses of the same kind.
pub(super) fn infer_while_contracts(
    cond: &Expr,
    existing_contracts: &[ContractClause],
    body: &[Stmt],
    local_env: &HashMap<String, VirExpr>,
    _local_types: &HashMap<String, Ty>,
    iter_mod: &HashSet<String>,
    has_break: bool,
) -> InferredLoopContracts {
    let has_user_inv = existing_contracts
        .iter()
        .any(|c| matches!(c.kind, ContractKind::Invariant));
    let has_user_dec = existing_contracts
        .iter()
        .any(|c| matches!(c.kind, ContractKind::Decreases));

    let mut out = InferredLoopContracts {
        invariants: Vec::new(),
        decreases: Vec::new(),
    };
    if has_user_inv && has_user_dec {
        return out;
    }

    let ExprKind::Binary { op, left, right } = &cond.kind else {
        return out;
    };

    // Helper: check that an expression does not mention any loop-modified variable.
    let is_loop_invariant_expr = |e: &Expr| -> bool {
        let mut refs = HashSet::new();
        collect_expr_idents(e, &mut refs);
        refs.iter().all(|v| !iter_mod.contains(v))
    };

    match op {
        // Pattern 1: `while var < bound` or `while var <= bound` with positive step `var += k` / `var = var + k`
        BinOp::Lt | BinOp::Le => {
            if let ExprKind::Ident(var) = &left.kind {
                if is_loop_invariant_expr(right) {
                    if let Some(step) = find_monotonic_step(body, var, true) {
                        let span = cond.span;
                        if !has_user_dec {
                            // For `var < bound` with step `k`, after `var += k` we have `var' <= bound + k - 1`,
                            // so `bound + (k - 1) - var` is guaranteed >= 0 and strictly decreasing!
                            let extra = if *op == BinOp::Lt { step - 1 } else { step };
                            let bound_expr = if extra == 0 {
                                right.as_ref().clone()
                            } else {
                                mk_bin(
                                    BinOp::Add,
                                    right.as_ref().clone(),
                                    mk_int_lit(&extra.to_string(), span),
                                    span,
                                )
                            };
                            let dec_expr =
                                mk_bin(BinOp::Sub, bound_expr, mk_ident(var, span), span);
                            out.decreases.push(ContractClause {
                                kind: ContractKind::Decreases,
                                expr: dec_expr,
                                span,
                            });
                        }
                        if !has_user_inv && !has_break {
                            let starts_at_zero = matches!(
                                local_env.get(var),
                                Some(VirExpr::Int(n)) if n.is_zero()
                            );
                            if starts_at_zero {
                                let ge_zero = mk_bin(
                                    BinOp::Ge,
                                    mk_ident(var, span),
                                    mk_int_lit("0", span),
                                    span,
                                );
                                let inv_expr = if *op == BinOp::Lt && step == 1 {
                                    let bound_ge_zero = mk_bin(
                                        BinOp::Ge,
                                        right.as_ref().clone(),
                                        mk_int_lit("0", span),
                                        span,
                                    );
                                    let var_le_bound = mk_bin(
                                        BinOp::Le,
                                        mk_ident(var, span),
                                        right.as_ref().clone(),
                                        span,
                                    );
                                    let imp =
                                        mk_bin(BinOp::Implies, bound_ge_zero, var_le_bound, span);
                                    mk_bin(BinOp::And, ge_zero, imp, span)
                                } else {
                                    ge_zero
                                };
                                out.invariants.push(ContractClause {
                                    kind: ContractKind::Invariant,
                                    expr: inv_expr,
                                    span,
                                });
                            }
                        }
                    }
                }
            }
        }
        // Pattern 2: `while var > bound` or `while var >= bound` with negative step `var -= k` / `var = var - k`
        BinOp::Gt | BinOp::Ge => {
            if let ExprKind::Ident(var) = &left.kind {
                if is_loop_invariant_expr(right) {
                    if let Some(step) = find_monotonic_step(body, var, false) {
                        let span = cond.span;
                        let bound_is_zero = matches!(
                            &right.kind,
                            ExprKind::IntLit(s) if parse_pos_int_lit(s) == Some(0)
                        );
                        if !has_user_dec {
                            let extra = if *op == BinOp::Gt { step - 1 } else { step };
                            let base_expr = if bound_is_zero {
                                mk_ident(var, span)
                            } else {
                                mk_bin(
                                    BinOp::Sub,
                                    mk_ident(var, span),
                                    right.as_ref().clone(),
                                    span,
                                )
                            };
                            let dec_expr = if extra == 0 {
                                base_expr
                            } else {
                                mk_bin(
                                    BinOp::Add,
                                    base_expr,
                                    mk_int_lit(&extra.to_string(), span),
                                    span,
                                )
                            };
                            out.decreases.push(ContractClause {
                                kind: ContractKind::Decreases,
                                expr: dec_expr,
                                span,
                            });
                        }
                        if !has_user_inv
                            && !has_break
                            && *op == BinOp::Gt
                            && bound_is_zero
                            && step == 1
                        {
                            let ge_zero = mk_bin(
                                BinOp::Ge,
                                mk_ident(var, span),
                                mk_int_lit("0", span),
                                span,
                            );
                            out.invariants.push(ContractClause {
                                kind: ContractKind::Invariant,
                                expr: ge_zero,
                                span,
                            });
                        }
                    }
                }
            }
        }
        _ => {}
    }

    out
}

fn assign_target_ident(target: &AssignTarget) -> Option<&str> {
    if let AssignTarget::Expr(e) = target {
        if let ExprKind::Ident(name) = &e.kind {
            return Some(name.as_str());
        }
    }
    None
}

/// Checks whether `body` updates `var` unconditionally at top level via a single constant step
/// (`var += k` / `var = var + k` when `increasing == true`, or `-=` / `-` when `false`)
/// and does not assign `var` anywhere else.
fn find_monotonic_step(body: &[Stmt], var: &str, increasing: bool) -> Option<u64> {
    let mut found_step: Option<u64> = None;
    for stmt in body {
        match &stmt.kind {
            StmtKind::Assign {
                target,
                op,
                value,
            } => {
                if assign_target_ident(target) == Some(var) {
                    let step = match (op, increasing) {
                        (AssignOp::AddAssign, true) | (AssignOp::SubAssign, false) => {
                            extract_pos_const(value)
                        }
                        (AssignOp::Assign, inc) => match &value.kind {
                            ExprKind::Binary {
                                op: bop,
                                left,
                                right,
                            } if matches!(&left.kind, ExprKind::Ident(n) if n == var)
                                && ((*bop == BinOp::Add && inc)
                                    || (*bop == BinOp::Sub && !inc)) =>
                            {
                                extract_pos_const(right)
                            }
                            _ => None,
                        },
                        _ => None,
                    };
                    let k = step?;
                    if k == 0 || found_step.is_some() {
                        return None;
                    }
                    found_step = Some(k);
                }
            }
            StmtKind::Expr(e) => {
                if expr_modifies_var_or_jumps(e, var) {
                    return None;
                }
            }
            StmtKind::Return { .. } | StmtKind::Break { .. } | StmtKind::Next { .. } => {
                return None;
            }
            _ => {}
        }
    }
    found_step
}

fn if_cond_modifies_var_or_jumps(cond: &IfCond, var: &str) -> bool {
    match cond {
        IfCond::Expr(e) => expr_modifies_var_or_jumps(e, var),
        IfCond::Binding { value, .. } => expr_modifies_var_or_jumps(value, var),
    }
}

fn expr_modifies_var_or_jumps(e: &Expr, var: &str) -> bool {
    match &e.kind {
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            if_cond_modifies_var_or_jumps(cond, var)
                || stmts_modify_var_or_next(then_branch, var)
                || elsifs.iter().any(|(c, b)| {
                    if_cond_modifies_var_or_jumps(c, var) || stmts_modify_var_or_next(b, var)
                })
                || else_branch
                    .as_ref()
                    .is_some_and(|b| stmts_modify_var_or_next(b, var))
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_modifies_var_or_jumps(scrutinee, var)
                || arms.iter().any(|a| stmts_modify_var_or_next(&a.body, var))
        }
        _ => false,
    }
}

fn stmts_modify_var_or_next(stmts: &[Stmt], var: &str) -> bool {
    for s in stmts {
        match &s.kind {
            StmtKind::Assign { target, .. } => {
                if assign_target_ident(target) == Some(var) {
                    return true;
                }
            }
            StmtKind::Next { .. } => return true,
            StmtKind::Expr(e) if expr_modifies_var_or_jumps(e, var) => return true,
            _ => {}
        }
    }
    false
}

fn extract_pos_const(e: &Expr) -> Option<u64> {
    match &e.kind {
        ExprKind::IntLit(s) => parse_pos_int_lit(s),
        _ => None,
    }
}

fn parse_pos_int_lit(s: &str) -> Option<u64> {
    let core = s.split('_').next().unwrap_or(s);
    if let Some(hex) = core.strip_prefix("0x").or_else(|| core.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok()
    } else if let Some(bin) = core.strip_prefix("0b").or_else(|| core.strip_prefix("0B")) {
        u64::from_str_radix(bin, 2).ok()
    } else if let Some(oct) = core.strip_prefix("0o").or_else(|| core.strip_prefix("0O")) {
        u64::from_str_radix(oct, 8).ok()
    } else {
        core.parse::<u64>().ok()
    }
}

fn collect_expr_idents(e: &Expr, out: &mut HashSet<String>) {
    match &e.kind {
        ExprKind::Ident(name) => {
            out.insert(name.clone());
        }
        ExprKind::Unary { expr, .. } => collect_expr_idents(expr, out),
        ExprKind::Binary { left, right, .. } => {
            collect_expr_idents(left, out);
            collect_expr_idents(right, out);
        }
        ExprKind::FieldAccess { base, .. } => collect_expr_idents(base, out),
        ExprKind::Call { callee, args, .. } => {
            collect_expr_idents(callee, out);
            for a in args {
                collect_expr_idents(&a.value, out);
            }
        }
        ExprKind::Index { base, index } => {
            collect_expr_idents(base, out);
            collect_expr_idents(index, out);
        }
        _ => {}
    }
}

fn mk_ident(name: &str, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Ident(name.to_string()),
        span,
    }
}

fn mk_int_lit(val: &str, span: Span) -> Expr {
    Expr {
        kind: ExprKind::IntLit(val.to_string()),
        span,
    }
}

fn mk_bin(op: BinOp, left: Expr, right: Expr, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        span,
    }
}
