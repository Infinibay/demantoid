use demantoid_ast::*;

fn pattern_binds_name(pat: &Pattern, target: &str) -> bool {
    match pat {
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => false,
        Pattern::Ident(name) => name == target,
        Pattern::Tuple(pats) | Pattern::Or(pats) => {
            pats.iter().any(|p| pattern_binds_name(p, target))
        }
        Pattern::Variant { args, .. } => args.iter().any(|p| pattern_binds_name(p, target)),
    }
}

fn pattern_references_it(pat: &Pattern) -> bool {
    match pat {
        Pattern::Wildcard | Pattern::Ident(_) => false,
        Pattern::Literal(e) => expr_references_unbound_it(e),
        Pattern::Range { start, end, .. } => {
            expr_references_unbound_it(start) || expr_references_unbound_it(end)
        }
        Pattern::Tuple(pats) | Pattern::Or(pats) => pats.iter().any(pattern_references_it),
        Pattern::Variant { args, .. } => args.iter().any(pattern_references_it),
    }
}

pub(crate) fn block_references_unbound_it(stmts: &[Stmt]) -> bool {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Expr(e) => {
                if expr_references_unbound_it(e) {
                    return true;
                }
            }
            StmtKind::TypedLet { name, value, .. } => {
                if expr_references_unbound_it(value) {
                    return true;
                }
                if name == "it" {
                    return false;
                }
            }
            StmtKind::Assign { target, op, value } => {
                if expr_references_unbound_it(value) {
                    return true;
                }
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let ExprKind::Ident(name) = &lhs.kind {
                            if name == "it" {
                                // `it = ...` introduces/shadows `it`, while `it += ...` reads it first.
                                return *op != AssignOp::Assign;
                            }
                        } else if expr_references_unbound_it(lhs) {
                            return true;
                        }
                    }
                    AssignTarget::Tuple(names) => {
                        if names.iter().any(|n| n == "it") {
                            return false;
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        let mut shadows = false;
                        for t in targets {
                            if let ExprKind::Ident(name) = &t.kind {
                                if name == "it" {
                                    shadows = true;
                                }
                            } else if expr_references_unbound_it(t) {
                                return true;
                            }
                        }
                        if shadows {
                            return false;
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        if fields.iter().any(|(_, binding)| binding == "it") {
                            return false;
                        }
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                if value.as_ref().is_some_and(expr_references_unbound_it) {
                    return true;
                }
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    if expr_references_unbound_it(c) {
                        return true;
                    }
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    if expr_references_unbound_it(c) {
                        return true;
                    }
                }
            }
            StmtKind::While {
                cond,
                contracts,
                body,
            } => {
                if expr_references_unbound_it(cond)
                    || contracts.iter().any(|c| expr_references_unbound_it(&c.expr))
                    || block_references_unbound_it(body)
                {
                    return true;
                }
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                if expr_references_unbound_it(iter) || pattern_references_it(pattern) {
                    return true;
                }
                if !pattern_binds_name(pattern, "it") && block_references_unbound_it(body) {
                    return true;
                }
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                if block_references_unbound_it(body) {
                    return true;
                }
            }
        }
    }
    false
}

fn expr_references_unbound_it(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Ident(name) => name == "it",
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::BoolLit(_)
        | ExprKind::Nil
        | ExprKind::StringLit(_)
        | ExprKind::Symbol(_)
        | ExprKind::FieldRef(_) => false,
        ExprKind::InterpolatedString(parts) => parts.iter().any(|p| match p {
            StringPart::Literal(_) => false,
            StringPart::Expr(e) => expr_references_unbound_it(e),
        }),
        ExprKind::ArrayLit(elems) | ExprKind::Tuple(elems) | ExprKind::Yield(elems) => {
            elems.iter().any(expr_references_unbound_it)
        }
        ExprKind::MapLit(entries) => entries
            .iter()
            .any(|(k, v)| expr_references_unbound_it(k) || expr_references_unbound_it(v)),
        ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => expr_references_unbound_it(expr),
        ExprKind::Binary { left, right, .. } => {
            expr_references_unbound_it(left) || expr_references_unbound_it(right)
        }
        ExprKind::Range { start, end, .. } => {
            start.as_deref().is_some_and(expr_references_unbound_it)
                || end.as_deref().is_some_and(expr_references_unbound_it)
        }
        ExprKind::Path { base, .. }
        | ExprKind::FieldAccess { base, .. }
        | ExprKind::MethodRef { receiver: base, .. } => {
            expr_references_unbound_it(base)
        }
        ExprKind::Index { base, index } => {
            expr_references_unbound_it(base) || expr_references_unbound_it(index)
        }
        ExprKind::StructUpdate { base, updates } => {
            expr_references_unbound_it(base)
                || updates.iter().any(|(_, v)| expr_references_unbound_it(v))
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            // A direct call `it(...)` (e.g. RSpec `describe("...") do it("...") do ... end end`)
            // invokes a function named `it`, rather than referencing an implicit `it` block parameter.
            let callee_is_it_fn_call = matches!(&callee.kind, ExprKind::Ident(n) if n == "it");
            if (!callee_is_it_fn_call && expr_references_unbound_it(callee))
                || args.iter().any(|a| expr_references_unbound_it(&a.value))
            {
                return true;
            }
            if let Some(b) = block {
                if !b.params.iter().any(|p| p == "it") && block_references_unbound_it(&b.body) {
                    return true;
                }
            }
            false
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let check_cond_binds_it = |c: &IfCond| -> Option<bool> {
                match c {
                    IfCond::Expr(e) => {
                        if expr_references_unbound_it(e) {
                            None
                        } else {
                            Some(false)
                        }
                    }
                    IfCond::Binding { pattern, value } => {
                        if expr_references_unbound_it(value) || pattern_references_it(pattern) {
                            None
                        } else {
                            Some(pattern_binds_name(pattern, "it"))
                        }
                    }
                }
            };
            let Some(then_bound) = check_cond_binds_it(cond.as_ref()) else {
                return true;
            };
            if !then_bound && block_references_unbound_it(then_branch) {
                return true;
            }
            for (ec, eb) in elsifs {
                let Some(eb_bound) = check_cond_binds_it(ec) else {
                    return true;
                };
                if !eb_bound && block_references_unbound_it(eb) {
                    return true;
                }
            }
            if let Some(eb) = else_branch {
                if block_references_unbound_it(eb) {
                    return true;
                }
            }
            false
        }
        ExprKind::Match { scrutinee, arms } => {
            if expr_references_unbound_it(scrutinee) {
                return true;
            }
            for arm in arms {
                if pattern_references_it(&arm.pattern) {
                    return true;
                }
                if !pattern_binds_name(&arm.pattern, "it") && block_references_unbound_it(&arm.body)
                {
                    return true;
                }
            }
            false
        }
        ExprKind::OrControl { expr, fallback } => {
            if expr_references_unbound_it(expr) {
                return true;
            }
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => expr_references_unbound_it(e),
                OrFallback::Block(stmts) => block_references_unbound_it(stmts),
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => false,
            }
        }
        ExprKind::Lambda {
            params,
            body,
            block_body,
            ..
        } => {
            !params.iter().any(|p| p == "it")
                && (expr_references_unbound_it(body)
                    || block_body
                        .as_ref()
                        .is_some_and(|s| block_references_unbound_it(s)))
        }
        ExprKind::InlineAsm(asm) => asm.operands.iter().any(|op| match op {
            AsmOperand::In { expr, .. } => expr_references_unbound_it(expr),
            AsmOperand::Out { .. } => false,
        }),
        ExprKind::TrustedBlock { body, .. }
        | ExprKind::SaturatingBlock { body }
        | ExprKind::FastMathBlock { body } => {
            block_references_unbound_it(body)
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            arms.iter().any(|a| block_references_unbound_it(&a.body))
                || block_references_unbound_it(fallback)
        }
        ExprKind::DispatchGpu { arms, fallback } => {
            arms.iter().any(|a| block_references_unbound_it(&a.body))
                || block_references_unbound_it(fallback)
        }
        ExprKind::Forall { var, domain, body } => {
            expr_references_unbound_it(domain) || (var != "it" && expr_references_unbound_it(body))
        }
    }
}
