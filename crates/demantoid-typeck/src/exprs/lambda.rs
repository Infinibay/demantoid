use std::collections::{HashMap, HashSet};

use demantoid_ast::*;

use crate::{Checker, FnCtx, Origin, Ty, VarInfo};

impl Checker {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn check_lambda(
        &mut self,
        params: &[String],
        param_types: &[Option<TypeExpr>],
        ret_ty: Option<&TypeExpr>,
        body: &Expr,
        block_body: Option<&[Stmt]>,
        expected: Option<&Ty>,
        outer_env: &HashMap<String, VarInfo>,
        outer_ctx: &FnCtx,
    ) -> (Ty, Origin) {
        self.check_lambda_inner(
            params,
            param_types,
            ret_ty,
            body,
            block_body,
            expected,
            outer_env,
            outer_ctx,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn check_lambda_scoped(
        &mut self,
        params: &[String],
        param_types: &[Option<TypeExpr>],
        ret_ty: Option<&TypeExpr>,
        body: &Expr,
        block_body: Option<&[Stmt]>,
        expected: Option<&Ty>,
        outer_env: &HashMap<String, VarInfo>,
        outer_ctx: &FnCtx,
    ) -> (Ty, Origin) {
        self.check_lambda_inner(
            params,
            param_types,
            ret_ty,
            body,
            block_body,
            expected,
            outer_env,
            outer_ctx,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn check_lambda_inner(
        &mut self,
        params: &[String],
        param_types: &[Option<TypeExpr>],
        ret_ty: Option<&TypeExpr>,
        body: &Expr,
        block_body: Option<&[Stmt]>,
        expected: Option<&Ty>,
        outer_env: &HashMap<String, VarInfo>,
        outer_ctx: &FnCtx,
        allow_scoped_captures: bool,
    ) -> (Ty, Origin) {
        let (exp_params, exp_ret): (Option<&[Ty]>, Option<&Ty>) = match expected.map(Ty::base_ty) {
            Some(Ty::Fn {
                params: ep,
                ret: er,
            }) => (Some(ep.as_slice()), Some(er.as_ref())),
            _ => (None, None),
        };

        let mut resolved_params = Vec::with_capacity(params.len());
        let mut inner_env: HashMap<String, VarInfo> = HashMap::new();
        for (i, pname) in params.iter().enumerate() {
            let pty = param_types
                .get(i)
                .and_then(|o| o.as_ref())
                .map(|te| self.resolve_type(te))
                .or_else(|| exp_params.and_then(|ep| ep.get(i).cloned()))
                .unwrap_or(Ty::Unknown);
            inner_env.insert(pname.clone(), VarInfo::new(pty.clone(), Origin::Param));
            resolved_params.push(pty);
        }

        // Detect attempts to capture outer local variables (lambdas compile to zero-alloc fn ptrs)
        // Scoped iterator/collection methods allow read-only borrowed captures without escaping!
        if allow_scoped_captures {
            for (k, v) in outer_env {
                if !inner_env.contains_key(k) {
                    let mut ro = v.clone();
                    ro.is_immutable_param = true;
                    inner_env.insert(k.clone(), ro);
                }
            }
        } else {
            let mut bound: HashSet<String> = params.iter().cloned().collect();
            let mut captured: Vec<(String, Span)> = Vec::new();
            if let Some(stmts) = block_body {
                Self::find_captured_in_stmts(stmts, &mut bound, outer_env, &mut captured);
            } else {
                Self::find_captured_in_expr(body, &bound, outer_env, &mut captured);
            }
            for (cname, cspan) in captured {
                self.errors.push(
                    Diagnostic::new(
                        format!(
                            "cannot capture local variable `{cname}` inside a `Fn` lambda (lambdas compile to zero-allocation function pointers; pass context explicitly as a parameter)"
                        ),
                        cspan,
                    )
                    .with_code("T0012")
                    .with_label(format!("`{cname}` is captured from outer scope"))
                    .with_help(format!(
                        "pass `{cname}` explicitly as a parameter to the lambda instead of capturing it"
                    )),
                );
            }
        }

        let declared_ret = ret_ty
            .map(|r| self.resolve_type(r))
            .or_else(|| exp_ret.cloned())
            .unwrap_or(Ty::Unknown);
        let lambda_ctx = FnCtx {
            self_struct: None,
            ret_ty: declared_ret.clone(),
            in_loop: false,
            uses_clause: None,
            in_trusted: outer_ctx.in_trusted,
            in_locked_block: outer_ctx.in_locked_block,
        };

        let inferred_ret = if let Some(stmts) = block_body {
            let mut tail_ty = Ty::Unit;
            let len = stmts.len();
            for (idx, s) in stmts.iter().enumerate() {
                let is_tail = idx + 1 == len;
                if is_tail {
                    if let StmtKind::Expr(e) = &s.kind {
                        let exp = if matches!(declared_ret, Ty::Unit | Ty::Unknown) {
                            None
                        } else {
                            Some(&declared_ret)
                        };
                        let (t, orig) =
                            self.check_expr_with_expected(e, exp, &mut inner_env, &lambda_ctx);
                        if !matches!(lambda_ctx.ret_ty, Ty::Unit) {
                            self.check_return_safety(&t, orig, e.span, &lambda_ctx);
                        }
                        tail_ty = t;
                        continue;
                    }
                }
                self.check_stmt(s, &mut inner_env, &lambda_ctx, is_tail);
            }
            if matches!(declared_ret, Ty::Unknown) {
                tail_ty
            } else {
                declared_ret
            }
        } else {
            let exp = if matches!(declared_ret, Ty::Unit | Ty::Unknown) {
                None
            } else {
                Some(&declared_ret)
            };
            let (t, orig) = self.check_expr_with_expected(body, exp, &mut inner_env, &lambda_ctx);
            if !matches!(lambda_ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                self.check_return_safety(&t, orig, body.span, &lambda_ctx);
            }
            if matches!(declared_ret, Ty::Unknown) {
                t
            } else {
                declared_ret
            }
        };

        (
            Ty::Fn {
                params: resolved_params,
                ret: Box::new(inferred_ret),
            },
            Origin::StaticLit,
        )
    }

    pub(crate) fn find_captured_in_stmts(
        stmts: &[Stmt],
        bound: &mut HashSet<String>,
        outer_env: &HashMap<String, VarInfo>,
        out: &mut Vec<(String, Span)>,
    ) {
        for s in stmts {
            match &s.kind {
                StmtKind::Expr(e) => Self::find_captured_in_expr(e, bound, outer_env, out),
                StmtKind::TypedLet { name, value, .. } => {
                    Self::find_captured_in_expr(value, bound, outer_env, out);
                    bound.insert(name.clone());
                }
                StmtKind::Assign { target, op, value } => {
                    Self::find_captured_in_expr(value, bound, outer_env, out);
                    match target {
                        AssignTarget::Expr(Expr {
                            kind: ExprKind::Ident(n),
                            span,
                        }) => {
                            if *op == AssignOp::Assign && !bound.contains(n) && !outer_env.contains_key(n) {
                                bound.insert(n.clone());
                            } else if !bound.contains(n) && outer_env.contains_key(n) {
                                out.push((n.clone(), *span));
                            }
                        }
                        AssignTarget::Expr(e) => Self::find_captured_in_expr(e, bound, outer_env, out),
                        AssignTarget::Tuple(names) => {
                            for n in names {
                                bound.insert(n.clone());
                            }
                        }
                        AssignTarget::Multi(exprs) => {
                            for e in exprs {
                                Self::find_captured_in_expr(e, bound, outer_env, out);
                            }
                        }
                        AssignTarget::StructFields(fields) => {
                            for (_, b) in fields {
                                bound.insert(b.clone());
                            }
                        }
                    }
                }
                StmtKind::Return { value, guard } => {
                    if let Some(v) = value {
                        Self::find_captured_in_expr(v, bound, outer_env, out);
                    }
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        Self::find_captured_in_expr(c, bound, outer_env, out);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        Self::find_captured_in_expr(c, bound, outer_env, out);
                    }
                }
                StmtKind::While { cond, body, .. } => {
                    Self::find_captured_in_expr(cond, bound, outer_env, out);
                    let mut inner = bound.clone();
                    Self::find_captured_in_stmts(body, &mut inner, outer_env, out);
                }
                StmtKind::For {
                    pattern,
                    iter,
                    body,
                } => {
                    Self::find_captured_in_expr(iter, bound, outer_env, out);
                    let mut inner = bound.clone();
                    Self::collect_pattern_names(pattern, &mut inner);
                    Self::find_captured_in_stmts(body, &mut inner, outer_env, out);
                }
                StmtKind::Defer(body) | StmtKind::Proof(body) => {
                    let mut inner = bound.clone();
                    Self::find_captured_in_stmts(body, &mut inner, outer_env, out);
                }
            }
        }
    }

    pub(crate) fn collect_pattern_names(pat: &Pattern, out: &mut HashSet<String>) {
        match pat {
            Pattern::Ident(n) => {
                out.insert(n.clone());
            }
            Pattern::Tuple(ps) | Pattern::Or(ps) => {
                for p in ps {
                    Self::collect_pattern_names(p, out);
                }
            }
            Pattern::Variant { args, .. } => {
                for p in args {
                    Self::collect_pattern_names(p, out);
                }
            }
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
        }
    }

    pub(crate) fn find_captured_in_expr(
        expr: &Expr,
        bound: &HashSet<String>,
        outer_env: &HashMap<String, VarInfo>,
        out: &mut Vec<(String, Span)>,
    ) {
        match &expr.kind {
            ExprKind::Ident(n) => {
                if !bound.contains(n)
                    && outer_env.contains_key(n)
                    && !out.iter().any(|(existing, _)| existing == n)
                {
                    out.push((n.clone(), expr.span));
                }
            }
            ExprKind::FieldRef(f) => {
                let tagged = format!("@{f}");
                if outer_env.contains_key("self") && !out.iter().any(|(e, _)| e == &tagged) {
                    out.push((tagged, expr.span));
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        Self::find_captured_in_expr(e, bound, outer_env, out);
                    }
                }
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                for e in es {
                    Self::find_captured_in_expr(e, bound, outer_env, out);
                }
            }
            ExprKind::Unary { expr: e, .. } | ExprKind::Spread(e) => {
                Self::find_captured_in_expr(e, bound, outer_env, out);
            }
            ExprKind::Binary { left, right, .. } => {
                Self::find_captured_in_expr(left, bound, outer_env, out);
                Self::find_captured_in_expr(right, bound, outer_env, out);
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    Self::find_captured_in_expr(s, bound, outer_env, out);
                }
                if let Some(e) = end {
                    Self::find_captured_in_expr(e, bound, outer_env, out);
                }
            }
            ExprKind::Path { base, .. } | ExprKind::FieldAccess { base, .. } => {
                Self::find_captured_in_expr(base, bound, outer_env, out);
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                Self::find_captured_in_expr(callee, bound, outer_env, out);
                for a in args {
                    Self::find_captured_in_expr(&a.value, bound, outer_env, out);
                }
                if let Some(b) = block {
                    let mut inner = bound.clone();
                    for p in &b.params {
                        inner.insert(p.clone());
                    }
                    Self::find_captured_in_stmts(&b.body, &mut inner, outer_env, out);
                }
            }
            ExprKind::Index { base, index } => {
                Self::find_captured_in_expr(base, bound, outer_env, out);
                Self::find_captured_in_expr(index, bound, outer_env, out);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let mut tbound = bound.clone();
                match cond.as_ref() {
                    IfCond::Expr(e) => Self::find_captured_in_expr(e, bound, outer_env, out),
                    IfCond::Binding { pattern, value } => {
                        Self::find_captured_in_expr(value, bound, outer_env, out);
                        Self::collect_pattern_names(pattern, &mut tbound);
                    }
                }
                Self::find_captured_in_stmts(then_branch, &mut tbound, outer_env, out);
                for (c, b) in elsifs {
                    let mut eb = bound.clone();
                    match c {
                        IfCond::Expr(e) => Self::find_captured_in_expr(e, bound, outer_env, out),
                        IfCond::Binding { pattern, value } => {
                            Self::find_captured_in_expr(value, bound, outer_env, out);
                            Self::collect_pattern_names(pattern, &mut eb);
                        }
                    }
                    Self::find_captured_in_stmts(b, &mut eb, outer_env, out);
                }
                if let Some(eb) = else_branch {
                    let mut b = bound.clone();
                    Self::find_captured_in_stmts(eb, &mut b, outer_env, out);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                Self::find_captured_in_expr(scrutinee, bound, outer_env, out);
                for arm in arms {
                    let mut ab = bound.clone();
                    Self::collect_pattern_names(&arm.pattern, &mut ab);
                    Self::find_captured_in_stmts(&arm.body, &mut ab, outer_env, out);
                }
            }
            ExprKind::OrControl { expr: e, fallback } => {
                Self::find_captured_in_expr(e, bound, outer_env, out);
                match fallback {
                    OrFallback::Return(Some(fe)) | OrFallback::Expr(fe) => {
                        Self::find_captured_in_expr(fe, bound, outer_env, out);
                    }
                    OrFallback::Block(stmts) => {
                        let mut b = bound.clone();
                        Self::find_captured_in_stmts(stmts, &mut b, outer_env, out);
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
                let mut inner = bound.clone();
                for p in params {
                    inner.insert(p.clone());
                }
                if let Some(stmts) = block_body {
                    Self::find_captured_in_stmts(stmts, &mut inner, outer_env, out);
                } else {
                    Self::find_captured_in_expr(body, &inner, outer_env, out);
                }
            }
            ExprKind::InlineAsm(asm) => {
                for op in &asm.operands {
                    if let AsmOperand::In { expr, .. } = op {
                        Self::find_captured_in_expr(expr, bound, outer_env, out);
                    }
                }
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                let mut b = bound.clone();
                Self::find_captured_in_stmts(body, &mut b, outer_env, out);
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    let mut b = bound.clone();
                    Self::find_captured_in_stmts(&arm.body, &mut b, outer_env, out);
                }
                let mut b = bound.clone();
                Self::find_captured_in_stmts(fallback, &mut b, outer_env, out);
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                for arm in arms {
                    let mut b = bound.clone();
                    Self::find_captured_in_stmts(&arm.body, &mut b, outer_env, out);
                }
                let mut b = bound.clone();
                Self::find_captured_in_stmts(fallback, &mut b, outer_env, out);
            }
            ExprKind::Forall { var, domain, body } => {
                Self::find_captured_in_expr(domain, bound, outer_env, out);
                let mut inner = bound.clone();
                inner.insert(var.clone());
                Self::find_captured_in_expr(body, &inner, outer_env, out);
            }
            ExprKind::StructUpdate { base, updates } => {
                Self::find_captured_in_expr(base, bound, outer_env, out);
                for (_, e) in updates {
                    Self::find_captured_in_expr(e, bound, outer_env, out);
                }
            }
            ExprKind::MapLit(pairs) => {
                for (k, v) in pairs {
                    Self::find_captured_in_expr(k, bound, outer_env, out);
                    Self::find_captured_in_expr(v, bound, outer_env, out);
                }
            }
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::Nil
            | ExprKind::StringLit(_)
            | ExprKind::Symbol(_) => {}
            ExprKind::MethodRef { receiver, .. } => {
                Self::find_captured_in_expr(receiver, bound, outer_env, out);
            }
        }
    }
}
