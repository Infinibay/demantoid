use demantoid_ast::*;

use super::types::CollectedFn;

pub(super) fn check_strict_tail_recursion(f: &CollectedFn<'_>) -> bool {
    let mut tail_calls = 0usize;
    let mut non_tail_calls = 0usize;
    match &f.decl.body {
        Some(FnBody::Expr(e)) => {
            count_self_calls_expr(
                e,
                &f.decl.name,
                f.owner.is_some(),
                true,
                &mut tail_calls,
                &mut non_tail_calls,
            );
        }
        Some(FnBody::Block(stmts)) => {
            count_self_calls_stmts(
                stmts,
                &f.decl.name,
                f.owner.is_some(),
                true,
                &mut tail_calls,
                &mut non_tail_calls,
            );
        }
        None => return false,
    }
    tail_calls > 0 && non_tail_calls == 0
}

fn is_self_call_callee(callee: &Expr, fn_name: &str, is_method: bool) -> bool {
    match &callee.kind {
        ExprKind::Ident(n) => n == fn_name,
        ExprKind::FieldAccess { base, field, .. } if is_method => {
            field == fn_name && matches!(&base.kind, ExprKind::Ident(b) if b == "self")
        }
        _ => false,
    }
}

fn count_self_calls_stmts(
    stmts: &[Stmt],
    fn_name: &str,
    is_method: bool,
    in_tail: bool,
    tail_calls: &mut usize,
    non_tail_calls: &mut usize,
) {
    let last_idx = stmts.len().saturating_sub(1);
    for (idx, stmt) in stmts.iter().enumerate() {
        let stmt_tail = in_tail && idx == last_idx;
        match &stmt.kind {
            StmtKind::Expr(e) => {
                count_self_calls_expr(e, fn_name, is_method, stmt_tail, tail_calls, non_tail_calls);
            }
            StmtKind::Return { value, guard } => {
                if let Some(g) = guard {
                    let ge = match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => e,
                    };
                    count_self_calls_expr(ge, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
                if let Some(v) = value {
                    count_self_calls_expr(v, fn_name, is_method, true, tail_calls, non_tail_calls);
                }
            }
            StmtKind::TypedLet { value, .. } => {
                count_self_calls_expr(value, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::Assign { target, value, .. } => {
                match target {
                    AssignTarget::Expr(lhs) => {
                        count_self_calls_expr(
                            lhs,
                            fn_name,
                            is_method,
                            false,
                            tail_calls,
                            non_tail_calls,
                        );
                    }
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            count_self_calls_expr(
                                t,
                                fn_name,
                                is_method,
                                false,
                                tail_calls,
                                non_tail_calls,
                            );
                        }
                    }
                    AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                }
                count_self_calls_expr(value, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::While { cond, body, .. } => {
                count_self_calls_expr(cond, fn_name, is_method, false, tail_calls, non_tail_calls);
                count_self_calls_stmts(body, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(g) = guard {
                    let ge = match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => e,
                    };
                    count_self_calls_expr(ge, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
            }
            StmtKind::Defer(body) => {
                count_self_calls_stmts(body, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::For { iter, body, .. } => {
                count_self_calls_expr(iter, fn_name, is_method, false, tail_calls, non_tail_calls);
                count_self_calls_stmts(body, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::Proof(_) => {}
        }
    }
}

fn count_self_calls_expr(
    expr: &Expr,
    fn_name: &str,
    is_method: bool,
    in_tail: bool,
    tail_calls: &mut usize,
    non_tail_calls: &mut usize,
) {
    match &expr.kind {
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            if is_self_call_callee(callee, fn_name, is_method) && block.is_none() {
                if in_tail {
                    *tail_calls += 1;
                } else {
                    *non_tail_calls += 1;
                }
            } else {
                count_self_calls_expr(callee, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            for a in args {
                count_self_calls_expr(&a.value, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            if let Some(blk) = block {
                count_self_calls_stmts(&blk.body, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                    count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
            }
            count_self_calls_stmts(then_branch, fn_name, is_method, in_tail, tail_calls, non_tail_calls);
            for (c, b) in elsifs {
                match c {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
                    }
                }
                count_self_calls_stmts(b, fn_name, is_method, in_tail, tail_calls, non_tail_calls);
            }
            if let Some(eb) = else_branch {
                count_self_calls_stmts(eb, fn_name, is_method, in_tail, tail_calls, non_tail_calls);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            count_self_calls_expr(scrutinee, fn_name, is_method, false, tail_calls, non_tail_calls);
            for arm in arms {
                count_self_calls_pattern(
                    &arm.pattern,
                    fn_name,
                    is_method,
                    tail_calls,
                    non_tail_calls,
                );
                count_self_calls_stmts(&arm.body, fn_name, is_method, in_tail, tail_calls, non_tail_calls);
            }
        }
        ExprKind::Unary { expr, .. } => {
            count_self_calls_expr(expr, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::Binary { left, right, .. } => {
            count_self_calls_expr(left, fn_name, is_method, false, tail_calls, non_tail_calls);
            count_self_calls_expr(right, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::Index { base, index } => {
            count_self_calls_expr(base, fn_name, is_method, false, tail_calls, non_tail_calls);
            count_self_calls_expr(index, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            count_self_calls_expr(base, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
            for e in es {
                count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                count_self_calls_expr(s, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            if let Some(e) = end {
                count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::OrControl { expr, fallback } => {
            count_self_calls_expr(expr, fn_name, is_method, false, tail_calls, non_tail_calls);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
                OrFallback::Block(stmts) => {
                    count_self_calls_stmts(
                        stmts,
                        fn_name,
                        is_method,
                        false,
                        tail_calls,
                        non_tail_calls,
                    );
                }
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
            }
        }
        ExprKind::Lambda {
            body, block_body, ..
        } => {
            count_self_calls_expr(body, fn_name, is_method, false, tail_calls, non_tail_calls);
            if let Some(stmts) = block_body {
                count_self_calls_stmts(stmts, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::TrustedBlock { body, .. }
        | ExprKind::SaturatingBlock { body }
        | ExprKind::FastMathBlock { body } => {
            count_self_calls_stmts(body, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                count_self_calls_stmts(
                    &arm.body,
                    fn_name,
                    is_method,
                    false,
                    tail_calls,
                    non_tail_calls,
                );
            }
            count_self_calls_stmts(
                fallback,
                fn_name,
                is_method,
                false,
                tail_calls,
                non_tail_calls,
            );
        }
        ExprKind::DispatchGpu { arms, fallback } => {
            for arm in arms {
                count_self_calls_stmts(
                    &arm.body,
                    fn_name,
                    is_method,
                    false,
                    tail_calls,
                    non_tail_calls,
                );
            }
            count_self_calls_stmts(
                fallback,
                fn_name,
                is_method,
                false,
                tail_calls,
                non_tail_calls,
            );
        }
        ExprKind::Forall { domain, body, .. } => {
            count_self_calls_expr(domain, fn_name, is_method, false, tail_calls, non_tail_calls);
            count_self_calls_expr(body, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::BoolLit(_)
        | ExprKind::Nil
        | ExprKind::StringLit(_)
        | ExprKind::Symbol(_)
        | ExprKind::Ident(_)
        | ExprKind::FieldRef(_) => {}
        ExprKind::StructUpdate { base, updates } => {
            count_self_calls_expr(base, fn_name, is_method, false, tail_calls, non_tail_calls);
            for (_, v) in updates {
                count_self_calls_expr(v, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                count_self_calls_expr(k, fn_name, is_method, false, tail_calls, non_tail_calls);
                count_self_calls_expr(v, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::Yield(args) => {
            for a in args {
                count_self_calls_expr(a, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::Spread(inner) => {
            count_self_calls_expr(inner, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::InlineAsm(asm) => {
            for op in &asm.operands {
                if let AsmOperand::In { expr, .. } = op {
                    count_self_calls_expr(expr, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
            }
        }
        ExprKind::MethodRef { receiver, .. } => {
            count_self_calls_expr(receiver, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
    }
}

fn count_self_calls_pattern(
    pat: &Pattern,
    fn_name: &str,
    is_method: bool,
    tail_calls: &mut usize,
    non_tail_calls: &mut usize,
) {
    match pat {
        Pattern::Literal(e) => {
            count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        Pattern::Range { start, end, .. } => {
            count_self_calls_expr(start, fn_name, is_method, false, tail_calls, non_tail_calls);
            count_self_calls_expr(end, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        Pattern::Or(ps) | Pattern::Tuple(ps) => {
            for p in ps {
                count_self_calls_pattern(p, fn_name, is_method, tail_calls, non_tail_calls);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                count_self_calls_pattern(a, fn_name, is_method, tail_calls, non_tail_calls);
            }
        }
        Pattern::Wildcard | Pattern::Ident(_) => {}
    }
}
