use super::*;

impl<'a> VirLowerer<'a> {
    pub(super) fn collect_body_checks(
        &self,
        expr: &Expr,
        guards: &mut Vec<VirExpr>,
        env: &mut HashMap<String, VirExpr>,
        var_types: &mut HashMap<String, Ty>,
        out: &mut CheckCollector,
    ) {
        match &expr.kind {
            ExprKind::Ident(name) => {
                // Zero-arg implicit `self` call to a verified `impl`/`extend` method
                if !env.contains_key(name) && !var_types.contains_key(name) {
                    if let Some(owner) = var_types.get("self").and_then(ty_owner_name) {
                        let qualified = format!("{owner}.{name}");
                        if self.fn_summaries.contains_key(&qualified) {
                            let self_vir = env
                                .get("self")
                                .cloned()
                                .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                            out.callees_seen.push((qualified.clone(), expr.span));
                            if let Some(lowered_args) = self.resolve_call_args(
                                &qualified,
                                Some(self_vir),
                                &[],
                                None,
                                env,
                                var_types,
                            ) {
                                out.calls.push(CallCheck {
                                    callee: qualified,
                                    args: lowered_args,
                                    guards: guards.clone(),
                                    span: expr.span,
                                });
                            }
                        }
                    }
                }
            }
            ExprKind::Binary { op, left, right } => {
                let pre_left_env = env.clone();
                let pre_left_types = var_types.clone();
                self.collect_body_checks(left, guards, env, var_types, out);
                match op {
                    BinOp::And | BinOp::Implies => {
                        let saved = guards.len();
                        let g =
                            self.lower_expr_internal(left, None, &pre_left_env, &pre_left_types);
                        guards.push(g);
                        self.collect_body_checks(right, guards, env, var_types, out);
                        guards.truncate(saved);
                    }
                    BinOp::Or => {
                        let saved = guards.len();
                        let g =
                            self.lower_expr_internal(left, None, &pre_left_env, &pre_left_types);
                        guards.push(VirExpr::not(g));
                        self.collect_body_checks(right, guards, env, var_types, out);
                        guards.truncate(saved);
                    }
                    BinOp::Div | BinOp::Rem => {
                        let pre_right_env = env.clone();
                        let pre_right_types = var_types.clone();
                        self.collect_body_checks(right, guards, env, var_types, out);
                        let l =
                            self.lower_expr_internal(left, None, &pre_left_env, &pre_left_types);
                        let r =
                            self.lower_expr_internal(right, None, &pre_right_env, &pre_right_types);
                        let lhs_ty = self
                            .infer_expr_ty(left, &pre_left_types)
                            .or_else(|| self.infer_expr_ty(right, &pre_right_types));
                        let rhs_ty = self.infer_expr_ty(right, &pre_right_types);
                        let is_float_div = lhs_ty.as_ref().is_some_and(|t| t.is_float())
                            || rhs_ty.as_ref().is_some_and(|t| t.is_float());
                        if !is_float_div {
                            let signed_min = match lhs_ty {
                                Some(t) => Self::signed_min_for_ty(&t),
                                None => Some(i64_min()),
                            };
                            out.divs.push(DivCheck {
                                lhs: l,
                                rhs: r,
                                signed_min,
                                guards: guards.clone(),
                                span: expr.span,
                            });
                        }
                    }
                    BinOp::Shl | BinOp::Shr => {
                        let pre_right_env = env.clone();
                        let pre_right_types = var_types.clone();
                        self.collect_body_checks(right, guards, env, var_types, out);
                        let l =
                            self.lower_expr_internal(left, None, &pre_left_env, &pre_left_types);
                        let r =
                            self.lower_expr_internal(right, None, &pre_right_env, &pre_right_types);
                        let lhs_ty = self.infer_expr_ty(left, &pre_left_types);
                        let bit_width: i64 = match lhs_ty.as_ref().map(|t| t.base_ty()) {
                            Some(Ty::Int8 | Ty::UInt8) => 8,
                            Some(Ty::Int16 | Ty::UInt16) => 16,
                            Some(Ty::Int32 | Ty::UInt32) => 32,
                            _ => 64,
                        };
                        out.casts.push(CastCheck {
                            expr: r.clone(),
                            min: BigInt::zero(),
                            max: BigInt::from_i64(bit_width - 1),
                            guards: guards.clone(),
                            span: expr.span,
                        });
                        if matches!(op, BinOp::Shl) && !self.in_spec_fn.get() && bit_width < 64 {
                            if let Some((lo, hi)) =
                                lhs_ty.as_ref().and_then(Self::int_range_for_ty)
                            {
                                let mut check_guards = guards.clone();
                                // If `left` is a lossless widening cast (e.g. `buf[i].to_u16`),
                                // propagate the narrower source type's exact range (e.g. `0..=255`).
                                let src_ty = match &left.kind {
                                    ExprKind::FieldAccess { base, field, .. }
                                        if matches!(
                                            field.as_str(),
                                            "to_u16" | "to_u32" | "to_u64" | "to_i16" | "to_i32" | "to_i64"
                                        ) =>
                                    {
                                        self.infer_expr_ty(base, &pre_left_types)
                                            .or_else(|| lhs_ty.clone())
                                    }
                                    _ => lhs_ty.clone(),
                                };
                                if let Some(st) = &src_ty {
                                    if matches!(
                                        l,
                                        VirExpr::Field { .. }
                                            | VirExpr::Select { .. }
                                            | VirExpr::FnCall { .. }
                                    ) {
                                        if let Some(b) = Self::int_bounds_for_ty(st, &l) {
                                            check_guards.push(b);
                                        }
                                    }
                                }
                                out.casts.push(CastCheck {
                                    expr: VirExpr::Shl(Box::new(l), Box::new(r)),
                                    min: lo,
                                    max: hi,
                                    guards: check_guards,
                                    span: expr.span,
                                });
                            }
                        }
                    }
                    BinOp::Add | BinOp::Sub | BinOp::Mul => {
                        let pre_right_env = env.clone();
                        let pre_right_types = var_types.clone();
                        self.collect_body_checks(right, guards, env, var_types, out);
                        if !self.in_spec_fn.get() {
                            let l_ty = self.infer_expr_ty(left, &pre_left_types);
                            let r_ty = self.infer_expr_ty(right, &pre_right_types);
                            let lhs_ty = l_ty.clone().or_else(|| r_ty.clone());
                            if let Some((lo, hi)) =
                                lhs_ty.as_ref().and_then(Self::int_range_for_ty)
                            {
                                let l = self.lower_expr_internal(
                                    left,
                                    None,
                                    &pre_left_env,
                                    &pre_left_types,
                                );
                                let r = self.lower_expr_internal(
                                    right,
                                    None,
                                    &pre_right_env,
                                    &pre_right_types,
                                );
                                let mut check_guards = guards.clone();
                                if let Some(lt) = &l_ty {
                                    if matches!(
                                        l,
                                        VirExpr::Field { .. }
                                            | VirExpr::Select { .. }
                                            | VirExpr::FnCall { .. }
                                    ) {
                                        if let Some(b) = Self::int_bounds_for_ty(lt, &l) {
                                            check_guards.push(b);
                                        }
                                    }
                                }
                                if let Some(rt) = &r_ty {
                                    if matches!(
                                        r,
                                        VirExpr::Field { .. }
                                            | VirExpr::Select { .. }
                                            | VirExpr::FnCall { .. }
                                    ) {
                                        if let Some(b) = Self::int_bounds_for_ty(rt, &r) {
                                            check_guards.push(b);
                                        }
                                    }
                                }
                                let res = match op {
                                    BinOp::Add => VirExpr::add(l, r),
                                    BinOp::Sub => VirExpr::sub(l, r),
                                    BinOp::Mul => VirExpr::mul(l, r),
                                    _ => unreachable!(),
                                };
                                out.casts.push(CastCheck {
                                    expr: res,
                                    min: lo,
                                    max: hi,
                                    guards: check_guards,
                                    span: expr.span,
                                });
                            }
                        }
                    }
                    _ => {
                        self.collect_body_checks(right, guards, env, var_types, out);
                    }
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let _ = self.collect_if_checks(
                    cond,
                    then_branch,
                    elsifs,
                    else_branch.as_deref(),
                    guards,
                    env,
                    var_types,
                    out,
                );
            }
            ExprKind::Match { scrutinee, arms } => {
                let _ = self.collect_match_checks(scrutinee, arms, guards, env, var_types, out);
            }
            ExprKind::Unary { op, expr: inner } => {
                let pre_env = env.clone();
                let pre_types = var_types.clone();
                self.collect_body_checks(inner, guards, env, var_types, out);
                if matches!(op, UnaryOp::Neg) && !self.in_spec_fn.get() {
                    if let Some(ty) = self.infer_expr_ty(inner, &pre_types) {
                        if let Some((lo, hi)) = Self::int_range_for_ty(&ty) {
                            if !Self::is_unsigned_ty(&ty) {
                                let v = self.lower_expr_internal(
                                    inner,
                                    None,
                                    &pre_env,
                                    &pre_types,
                                );
                                out.casts.push(CastCheck {
                                    expr: VirExpr::Neg(Box::new(v)),
                                    min: lo,
                                    max: hi,
                                    guards: guards.clone(),
                                    span: expr.span,
                                });
                            }
                        }
                    }
                }
            }
            ExprKind::Spread(inner) => {
                self.collect_body_checks(inner, guards, env, var_types, out);
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                // Visit subexpressions of callee without double-triggering zero-arg method checks
                match &callee.kind {
                    ExprKind::Ident(_) => {}
                    ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                        self.collect_body_checks(base, guards, env, var_types, out);
                    }
                    _ => {
                        self.collect_body_checks(callee, guards, env, var_types, out);
                    }
                }
                for a in args {
                    self.collect_body_checks(&a.value, guards, env, var_types, out);
                }
                // Check `gpu.barrier!()` call form for divergent control-flow detection
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "barrier!"
                        && matches!(&base.kind, ExprKind::Ident(n) if n == "gpu")
                    {
                        out.gpu_barriers.push(GpuBarrierCheck {
                            guards: guards.clone(),
                            span: expr.span,
                        });
                    }
                }
                // Check `.trunc_div(rhs)` safety
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "trunc_div" && args.len() == 1 {
                        let l = self.lower_expr_internal(base, None, env, var_types);
                        let r = self.lower_expr_internal(&args[0].value, None, env, var_types);
                        let lhs_ty = self.infer_expr_ty(base, var_types);
                        let signed_min = match lhs_ty {
                            Some(t) => Self::signed_min_for_ty(&t),
                            None => Some(i64_min()),
                        };
                        out.divs.push(DivCheck {
                            lhs: l,
                            rhs: r,
                            signed_min,
                            guards: guards.clone(),
                            span: expr.span,
                        });
                    }
                }
                // Check call-site `requires` & recursion/`decreases` for verified/contracted callees
                if let Some((callee_name, receiver)) =
                    self.resolve_verified_callee(callee, None, env, var_types)
                {
                    out.callees_seen.push((callee_name.clone(), expr.span));
                    if let Some(lowered_args) = self.resolve_call_args(
                        &callee_name,
                        receiver,
                        args,
                        None,
                        env,
                        var_types,
                    ) {
                        out.calls.push(CallCheck {
                            callee: callee_name,
                            args: lowered_args,
                            guards: guards.clone(),
                            span: expr.span,
                        });
                    }
                }
                // Check block body if present (havocing block params and variables modified across iterations)
                if let Some(b) = block {
                    let mut blk_env = env.clone();
                    let mut blk_mod = HashSet::new();
                    collect_modified_vars_in_stmts_with_muts(
                        &b.body,
                        Some(&self.mutating_self_fns),
                        &mut blk_mod,
                    );
                    for v in blk_mod {
                        blk_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("blk_loop_{v}"))),
                        );
                    }
                    for bp in &b.params {
                        blk_env.insert(
                            bp.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("bparam_{bp}"))),
                        );
                    }
                    let mut blk_types = var_types.clone();
                    let _ = self.collect_body_checks_block(
                        &b.body,
                        guards,
                        &mut blk_env,
                        &mut blk_types,
                        out,
                    );
                }
                // Havoc any variables mutated by this call
                self.havoc_mut_calls_in_expr(expr, env);
            }
            ExprKind::FieldAccess { base, field, .. } => {
                let pre_base_env = env.clone();
                let pre_base_types = var_types.clone();
                self.collect_body_checks(base, guards, env, var_types, out);
                if field == "barrier!"
                    && matches!(&base.kind, ExprKind::Ident(n) if n == "gpu")
                {
                    out.gpu_barriers.push(GpuBarrierCheck {
                        guards: guards.clone(),
                        span: expr.span,
                    });
                } else if field == "to_u64_exact" {
                    let b_vir =
                        self.lower_expr_internal(base, None, &pre_base_env, &pre_base_types);
                    out.casts.push(CastCheck {
                        expr: b_vir,
                        min: BigInt::zero(),
                        max: u64_max(),
                        guards: guards.clone(),
                        span: expr.span,
                    });
                } else if field == "to_i64_exact"
                    || (field == "to_int"
                        && !self.in_spec_fn.get()
                        && matches!(
                            self.infer_expr_ty(base, &pre_base_types)
                                .as_ref()
                                .map(|t| t.base_ty()),
                            Some(Ty::UInt64)
                        ))
                {
                    let b_vir =
                        self.lower_expr_internal(base, None, &pre_base_env, &pre_base_types);
                    out.casts.push(CastCheck {
                        expr: b_vir,
                        min: i64_min(),
                        max: i64_max(),
                        guards: guards.clone(),
                        span: expr.span,
                    });
                } else if let Some((callee_name, Some(recv_vir))) =
                    self.resolve_verified_callee(expr, None, env, var_types)
                {
                    // Zero-arg verified method call `obj.method` (no parentheses)
                    out.callees_seen.push((callee_name.clone(), expr.span));
                    if let Some(lowered_args) = self.resolve_call_args(
                        &callee_name,
                        Some(recv_vir),
                        &[],
                        None,
                        env,
                        var_types,
                    ) {
                        out.calls.push(CallCheck {
                            callee: callee_name,
                            args: lowered_args,
                            guards: guards.clone(),
                            span: expr.span,
                        });
                    }
                }
            }
            ExprKind::Path { base, .. } => {
                self.collect_body_checks(base, guards, env, var_types, out);
            }
            ExprKind::Index { base, index } => {
                let pre_env = env.clone();
                let pre_types = var_types.clone();
                self.collect_body_checks(base, guards, env, var_types, out);
                self.collect_body_checks(index, guards, env, var_types, out);
                if matches!(
                    self.infer_expr_ty(base, &pre_types)
                        .as_ref()
                        .map(|t| t.base_ty()),
                    Some(Ty::GpuSlice(_))
                ) {
                    let b_vir =
                        self.lower_expr_internal(base, None, &pre_env, &pre_types);
                    let idx_vir =
                        self.lower_expr_internal(index, None, &pre_env, &pre_types);
                    let len_vir = VirExpr::Field {
                        base: Box::new(b_vir),
                        field: "size".to_string(),
                    };
                    let goal = VirExpr::and(
                        VirExpr::ge(idx_vir.clone(), VirExpr::int(0)),
                        VirExpr::lt(idx_vir, len_vir),
                    );
                    out.extra.push(ExtraCheck {
                        name_suffix: format!("gpu_bounds_{}", out.extra.len()),
                        kind: ObligationKind::GpuBoundsSafe,
                        extra_params: Vec::new(),
                        guards: guards.clone(),
                        goal,
                        span: expr.span,
                    });
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.collect_body_checks(s, guards, env, var_types, out);
                }
                if let Some(e) = end {
                    self.collect_body_checks(e, guards, env, var_types, out);
                }
            }
            ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
                for e in elems {
                    self.collect_body_checks(e, guards, env, var_types, out);
                }
            }
            ExprKind::StructUpdate { base, updates } => {
                self.collect_body_checks(base, guards, env, var_types, out);
                for (_, v) in updates {
                    self.collect_body_checks(v, guards, env, var_types, out);
                }
            }
            ExprKind::MapLit(entries) => {
                for (k, v) in entries {
                    self.collect_body_checks(k, guards, env, var_types, out);
                    self.collect_body_checks(v, guards, env, var_types, out);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.collect_body_checks(e, guards, env, var_types, out);
                    }
                }
            }
            ExprKind::OrControl {
                expr: inner,
                fallback,
            } => {
                let pre_env = env.clone();
                let pre_types = var_types.clone();
                self.collect_body_checks(inner, guards, env, var_types, out);
                let (ok_cond, _) = self.lower_or_control_probe(inner, &pre_env, &pre_types);
                let mut fb_env = env.clone();
                let mut fb_types = var_types.clone();
                let fb_saved = guards.len();
                guards.push(VirExpr::not(ok_cond.clone()));
                match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                        self.collect_body_checks(e, guards, &mut fb_env, &mut fb_types, out);
                    }
                    OrFallback::Block(stmts) => {
                        let _ = self.collect_body_checks_block(
                            stmts,
                            guards,
                            &mut fb_env,
                            &mut fb_types,
                            out,
                        );
                    }
                    OrFallback::Return(None) | OrFallback::Break | OrFallback::Next => {}
                }
                guards.truncate(fb_saved);
                // If fallback always returns (e.g. `or return err`), `ok_cond` holds afterwards!
                if matches!(fallback, OrFallback::Return(_)) {
                    guards.push(ok_cond);
                } else {
                    // Merge any mutations from fallback
                    let mut modified = HashSet::new();
                    match fallback {
                        OrFallback::Expr(e) => collect_modified_vars_in_expr_with_muts(
                            e,
                            Some(&self.mutating_self_fns),
                            &mut modified,
                        ),
                        OrFallback::Block(stmts) => collect_modified_vars_in_stmts_with_muts(
                            stmts,
                            Some(&self.mutating_self_fns),
                            &mut modified,
                        ),
                        _ => {}
                    }
                    for v in modified {
                        env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("or_mut_{v}"))),
                        );
                    }
                }
            }
            ExprKind::Forall {
                var, domain, body, ..
            } => {
                self.collect_body_checks(domain, guards, env, var_types, out);
                let mut q_env = env.clone();
                q_env.insert(
                    var.clone(),
                    VirExpr::Opaque(self.fresh_tmp(&format!("forall_{var}"))),
                );
                let mut q_types = var_types.clone();
                self.collect_body_checks(body, guards, &mut q_env, &mut q_types, out);
            }
            ExprKind::Lambda {
                params,
                body,
                block_body,
                ..
            } => {
                // Lambda may be invoked in arbitrary contexts; check without outer path guards
                let mut l_env = env.clone();
                for p in params {
                    l_env.insert(
                        p.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("lam_{p}"))),
                    );
                }
                let mut l_types = var_types.clone();
                let mut empty_guards = Vec::new();
                if let Some(stmts) = block_body {
                    let _ = self.collect_body_checks_block(
                        stmts,
                        &mut empty_guards,
                        &mut l_env,
                        &mut l_types,
                        out,
                    );
                } else {
                    self.collect_body_checks(body, &mut empty_guards, &mut l_env, &mut l_types, out);
                }
            }
            ExprKind::FastMathBlock { body } => {
                let _ = self.collect_body_checks_block(body, guards, env, var_types, out);
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                for arm in arms {
                    let mut a_env = env.clone();
                    let mut a_types = var_types.clone();
                    let _ = self.collect_body_checks_block(
                        &arm.body,
                        guards,
                        &mut a_env,
                        &mut a_types,
                        out,
                    );
                }
                let mut f_env = env.clone();
                let mut f_types = var_types.clone();
                let _ = self.collect_body_checks_block(
                    fallback,
                    guards,
                    &mut f_env,
                    &mut f_types,
                    out,
                );
            }
            ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
                // Trusted/saturating block: havoc any variables it modifies soundly
                let mut modified = HashSet::new();
                collect_modified_vars_in_stmts_with_muts(
                    body,
                    Some(&self.mutating_self_fns),
                    &mut modified,
                );
                for v in modified {
                    env.insert(
                        v.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("trusted_{v}"))),
                    );
                }
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    let mut a_env = env.clone();
                    let mut a_types = var_types.clone();
                    let _ = self.collect_body_checks_block(
                        &arm.body,
                        guards,
                        &mut a_env,
                        &mut a_types,
                        out,
                    );
                }
                let mut f_env = env.clone();
                let mut f_types = var_types.clone();
                let _ = self.collect_body_checks_block(
                    fallback,
                    guards,
                    &mut f_env,
                    &mut f_types,
                    out,
                );
                let mut modified = HashSet::new();
                for arm in arms {
                    collect_modified_vars_in_stmts_with_muts(
                        &arm.body,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                }
                collect_modified_vars_in_stmts_with_muts(
                    fallback,
                    Some(&self.mutating_self_fns),
                    &mut modified,
                );
                for v in modified {
                    env.insert(
                        v.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("cpu_{v}"))),
                    );
                }
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn collect_if_checks(
        &self,
        cond: &IfCond,
        then_branch: &[Stmt],
        elsifs: &[(IfCond, Vec<Stmt>)],
        else_branch: Option<&[Stmt]>,
        guards: &mut Vec<VirExpr>,
        env: &mut HashMap<String, VirExpr>,
        var_types: &mut HashMap<String, Ty>,
        out: &mut CheckCollector,
    ) -> bool {
        let saved_len = guards.len();
        let mut surviving: Vec<(Option<VirExpr>, HashMap<String, VirExpr>)> = Vec::new();
        let mut neg_guards_for_after: Vec<VirExpr> = Vec::new();

        // Main `if` branch
        let (first_cond_vir, mut then_env, first_shadowed) = match cond {
            IfCond::Expr(ce) => {
                let pre_env = env.clone();
                let pre_types = var_types.clone();
                self.collect_body_checks(ce, guards, env, var_types, out);
                let g = self.lower_expr_internal(ce, None, &pre_env, &pre_types);
                (Some(g), env.clone(), Vec::new())
            }
            IfCond::Binding { pattern, value } => {
                self.collect_body_checks(value, guards, env, var_types, out);
                let mut te = env.clone();
                let mut bound = Vec::new();
                collect_pattern_idents(pattern, &mut bound);
                let shadowed: Vec<(String, Option<VirExpr>)> = bound
                    .iter()
                    .map(|b| (b.clone(), env.get(b).cloned()))
                    .collect();
                for b in bound {
                    te.insert(b.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("bind_{b}"))));
                }
                (None, te, shadowed)
            }
        };

        let mut then_types = var_types.clone();
        let then_saved = guards.len();
        if let Some(ref g) = first_cond_vir {
            guards.push(g.clone());
        }
        let then_ret = self.collect_body_checks_block(
            then_branch,
            guards,
            &mut then_env,
            &mut then_types,
            out,
        );
        guards.truncate(then_saved);
        for (b, prev) in first_shadowed {
            if let Some(p) = prev {
                then_env.insert(b, p);
            } else {
                then_env.remove(&b);
            }
        }
        if let Some(g) = first_cond_vir {
            if then_ret {
                neg_guards_for_after.push(VirExpr::not(g.clone()));
            } else {
                surviving.push((Some(g.clone()), then_env));
            }
            guards.push(VirExpr::not(g));
        } else if !then_ret {
            surviving.push((None, then_env));
        }

        // `elsif` branches
        for (ec, eb) in elsifs {
            let (ec_vir, mut eb_env, eb_shadowed) = match ec {
                IfCond::Expr(ce) => {
                    let pre_env = env.clone();
                    let pre_types = var_types.clone();
                    self.collect_body_checks(ce, guards, env, var_types, out);
                    let g = self.lower_expr_internal(ce, None, &pre_env, &pre_types);
                    (Some(g), env.clone(), Vec::new())
                }
                IfCond::Binding { pattern, value } => {
                    self.collect_body_checks(value, guards, env, var_types, out);
                    let mut ee = env.clone();
                    let mut bound = Vec::new();
                    collect_pattern_idents(pattern, &mut bound);
                    let shadowed: Vec<(String, Option<VirExpr>)> = bound
                        .iter()
                        .map(|b| (b.clone(), env.get(b).cloned()))
                        .collect();
                    for b in bound {
                        ee.insert(b.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("bind_{b}"))));
                    }
                    (None, ee, shadowed)
                }
            };
            let mut eb_types = var_types.clone();
            let eb_saved = guards.len();
            if let Some(ref g) = ec_vir {
                guards.push(g.clone());
            }
            let eb_ret =
                self.collect_body_checks_block(eb, guards, &mut eb_env, &mut eb_types, out);
            guards.truncate(eb_saved);
            for (b, prev) in eb_shadowed {
                if let Some(p) = prev {
                    eb_env.insert(b, p);
                } else {
                    eb_env.remove(&b);
                }
            }
            if let Some(g) = ec_vir {
                if eb_ret {
                    neg_guards_for_after.push(VirExpr::not(g.clone()));
                } else {
                    surviving.push((Some(g.clone()), eb_env));
                }
                guards.push(VirExpr::not(g));
            } else if !eb_ret {
                surviving.push((None, eb_env));
            }
        }

        // `else` branch (or implicit fallthrough if absent)
        let else_ret = if let Some(eb) = else_branch {
            let mut eb_env = env.clone();
            let mut eb_types = var_types.clone();
            let r = self.collect_body_checks_block(eb, guards, &mut eb_env, &mut eb_types, out);
            if !r {
                surviving.push((None, eb_env));
            }
            r
        } else {
            surviving.push((None, env.clone()));
            false
        };

        guards.truncate(saved_len);

        // If every branch returned, code after this `if` is unreachable!
        if surviving.is_empty() && else_ret {
            return true;
        }

        // Propagate negation of unconditionally returning branches to subsequent statements!
        // (Only when no surviving earlier branch had an opaque binding condition.)
        if (surviving.len() == 1 && neg_guards_for_after.len() == (1 + elsifs.len()))
            || (!neg_guards_for_after.is_empty() && elsifs.is_empty() && else_branch.is_none())
        {
            guards.extend(neg_guards_for_after);
        } else if else_ret && elsifs.is_empty() && surviving.len() == 1 {
            // `if c { ... } else { return ... }` => `c` holds after!
            if let Some((Some(c), _)) = surviving.first() {
                guards.push(c.clone());
            }
        }

        // Merge surviving branch environments back into `env`!
        self.merge_surviving_envs(env, &surviving);
        false
    }

    pub(super) fn collect_match_checks(
        &self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        guards: &mut Vec<VirExpr>,
        env: &mut HashMap<String, VirExpr>,
        var_types: &mut HashMap<String, Ty>,
        out: &mut CheckCollector,
    ) -> bool {
        let pre_env = env.clone();
        let pre_types = var_types.clone();
        self.collect_body_checks(scrutinee, guards, env, var_types, out);
        let scrut_vir = self.lower_expr_internal(scrutinee, None, &pre_env, &pre_types);
        let saved_len = guards.len();
        let mut surviving: Vec<(Option<VirExpr>, HashMap<String, VirExpr>)> = Vec::new();
        let mut hit_irrefutable = false;

        for arm in arms {
            match &arm.pattern {
                Pattern::Wildcard => {
                    let mut arm_env = env.clone();
                    let mut arm_types = var_types.clone();
                    let ret = self.collect_body_checks_block(
                        &arm.body,
                        guards,
                        &mut arm_env,
                        &mut arm_types,
                        out,
                    );
                    if !ret {
                        surviving.push((None, arm_env));
                    }
                    hit_irrefutable = true;
                    break;
                }
                Pattern::Ident(name) if !self.consts.contains_key(name) => {
                    let prev = env.get(name).cloned();
                    let mut arm_env = env.clone();
                    arm_env.insert(name.clone(), scrut_vir.clone());
                    let mut arm_types = var_types.clone();
                    if let Some(st) = self.infer_expr_ty(scrutinee, &pre_types) {
                        arm_types.insert(name.clone(), st);
                    }
                    let ret = self.collect_body_checks_block(
                        &arm.body,
                        guards,
                        &mut arm_env,
                        &mut arm_types,
                        out,
                    );
                    if !ret {
                        // Restore shadowed outer binding or remove pattern-local binding
                        if let Some(p) = prev {
                            arm_env.insert(name.clone(), p);
                        } else {
                            arm_env.remove(name);
                        }
                        surviving.push((None, arm_env));
                    }
                    hit_irrefutable = true;
                    break;
                }
                pat => {
                    self.collect_pattern_checks(pat, guards, env, var_types, out);
                    let mut arm_env = env.clone();
                    let mut bound = Vec::new();
                    collect_pattern_bound_idents(pat, &self.consts, &mut bound);
                    let prevs: Vec<(String, Option<VirExpr>)> = bound
                        .iter()
                        .map(|b| (b.clone(), env.get(b).cloned()))
                        .collect();
                    for b in &bound {
                        arm_env.insert(
                            b.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("pat_{b}"))),
                        );
                    }
                    let mut arm_types = var_types.clone();
                    let scrut_ty = self.infer_expr_ty(scrutinee, &pre_types);
                    if let Some((cond, bindings)) = self.lower_pattern_match(
                        &scrut_vir,
                        scrut_ty.as_ref(),
                        pat,
                        None,
                        env,
                        var_types,
                    ) {
                        for (bname, bval) in bindings {
                            arm_env.insert(bname, bval);
                        }
                        let arm_saved = guards.len();
                        guards.push(cond.clone());
                        let ret = self.collect_body_checks_block(
                            &arm.body,
                            guards,
                            &mut arm_env,
                            &mut arm_types,
                            out,
                        );
                        guards.truncate(arm_saved);
                        if !ret {
                            for (b, prev) in prevs {
                                if let Some(p) = prev {
                                    arm_env.insert(b, p);
                                } else {
                                    arm_env.remove(&b);
                                }
                            }
                            surviving.push((Some(cond.clone()), arm_env));
                        }
                        guards.push(VirExpr::not(cond));
                    } else {
                        let ret = self.collect_body_checks_block(
                            &arm.body,
                            guards,
                            &mut arm_env,
                            &mut arm_types,
                            out,
                        );
                        if !ret {
                            for (b, prev) in prevs {
                                if let Some(p) = prev {
                                    arm_env.insert(b, p);
                                } else {
                                    arm_env.remove(&b);
                                }
                            }
                            surviving.push((None, arm_env));
                        }
                        if pattern_is_irrefutable(pat, &self.consts) {
                            hit_irrefutable = true;
                            break;
                        }
                    }
                }
            }
        }
        guards.truncate(saved_len);

        if hit_irrefutable && surviving.is_empty() {
            return true;
        }
        if !hit_irrefutable {
            surviving.push((None, env.clone()));
        }
        self.merge_surviving_envs(env, &surviving);
        false
    }

    pub(super) fn merge_surviving_envs(
        &self,
        env: &mut HashMap<String, VirExpr>,
        surviving: &[(Option<VirExpr>, HashMap<String, VirExpr>)],
    ) {
        if surviving.is_empty() {
            return;
        }
        if surviving.len() == 1 {
            *env = surviving[0].1.clone();
            return;
        }
        // Collect all keys that appear in `env` or any surviving branch
        let mut keys: HashSet<String> = env.keys().cloned().collect();
        for (_, branch_env) in surviving {
            for k in branch_env.keys() {
                keys.insert(k.clone());
            }
        }
        let mut sorted_keys: Vec<String> = keys.into_iter().collect();
        sorted_keys.sort();

        for k in sorted_keys {
            let vals: Vec<VirExpr> = surviving
                .iter()
                .map(|(_, be)| {
                    be.get(&k)
                        .cloned()
                        .unwrap_or_else(|| VirExpr::Var(k.clone()))
                })
                .collect();
            if vals.iter().all(|v| *v == vals[0]) {
                env.insert(k, vals.into_iter().next().unwrap());
            } else {
                // Build nested Ite chain from right to left; if any non-last branch has no
                // exact condition, use an opaque bool so the solver explores both values!
                let mut acc = vals.last().unwrap().clone();
                for i in (0..surviving.len() - 1).rev() {
                    let cond = surviving[i]
                        .0
                        .clone()
                        .unwrap_or_else(|| self.opaque_bool(&format!("merge_{k}")));
                    acc = VirExpr::ite(cond, vals[i].clone(), acc);
                }
                env.insert(k, acc);
            }
        }
    }

    pub(super) fn resolve_module_fn_name(&self, base: &Expr, member: &str) -> Option<String> {
        let dotted = Self::extract_dotted_mod_path(base)?;
        let target_mod = self
            .checked
            .import_aliases
            .get(&dotted)
            .cloned()
            .or_else(|| {
                if self.known_modules.contains(&dotted) {
                    Some(dotted.clone())
                } else {
                    None
                }
            })?;
        let qualified = format!("{target_mod}::{member}");
        if self.fn_summaries.contains_key(&qualified) {
            return Some(qualified);
        }
        if self.checked.program.module.as_deref() == Some(target_mod.as_str())
            && self.fn_summaries.contains_key(member)
        {
            return Some(member.to_string());
        }
        None
    }

    pub(super) fn resolve_verified_callee_name_only(&self, callee: &Expr) -> Option<String> {
        match &callee.kind {
            ExprKind::Ident(name) if name != "old" && self.fn_summaries.contains_key(name) => {
                Some(name.clone())
            }
            ExprKind::FieldAccess { base, field, .. } => self.resolve_module_fn_name(base, field),
            ExprKind::Path { base, member } => self.resolve_module_fn_name(base, member),
            _ => None,
        }
    }

    pub(super) fn resolve_verified_callee(
        &self,
        callee: &Expr,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> Option<(String, Option<VirExpr>)> {
        match &callee.kind {
            ExprKind::Ident(name) if name != "old" => {
                // Inside an `impl`/`extend` method, check implicit `self` verified method first
                if let Some(owner) = var_types.get("self").and_then(ty_owner_name) {
                    let qualified = format!("{owner}.{name}");
                    if self.fn_summaries.contains_key(&qualified) {
                        let self_vir = self_replacement
                            .cloned()
                            .or_else(|| env.get("self").cloned())
                            .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                        return Some((qualified, Some(self_vir)));
                    }
                }
                if self.fn_summaries.contains_key(name) {
                    return Some((name.clone(), None));
                }
                None
            }
            ExprKind::FieldAccess { base, field, .. } => {
                let root_is_local = Self::extract_dotted_mod_path(base)
                    .and_then(|d| d.split('.').next().map(str::to_string))
                    .is_some_and(|r| env.contains_key(&r) || var_types.contains_key(&r));
                if !root_is_local {
                    if let Some(mod_fn) = self.resolve_module_fn_name(base, field) {
                        return Some((mod_fn, None));
                    }
                }
                // Check receiver type for verified `impl`/`extend` methods (`obj.method(...)`)
                if let Some(owner) = self.infer_expr_ty(base, var_types).and_then(|t| ty_owner_name(&t)) {
                    let qualified = format!("{owner}.{field}");
                    if self.fn_summaries.contains_key(&qualified) {
                        let recv_vir =
                            self.lower_expr_internal(base, self_replacement, env, var_types);
                        return Some((qualified, Some(recv_vir)));
                    }
                }
                None
            }
            ExprKind::Path { base, member } => self
                .resolve_module_fn_name(base, member)
                .map(|n| (n, None)),
            _ => None,
        }
    }

    pub(super) fn collect_pattern_checks(
        &self,
        pat: &Pattern,
        guards: &mut Vec<VirExpr>,
        env: &mut HashMap<String, VirExpr>,
        var_types: &mut HashMap<String, Ty>,
        out: &mut CheckCollector,
    ) {
        match pat {
            Pattern::Literal(e) => {
                self.collect_body_checks(e, guards, env, var_types, out);
            }
            Pattern::Range { start, end, .. } => {
                self.collect_body_checks(start, guards, env, var_types, out);
                self.collect_body_checks(end, guards, env, var_types, out);
            }
            Pattern::Or(pats) | Pattern::Tuple(pats) => {
                for p in pats {
                    self.collect_pattern_checks(p, guards, env, var_types, out);
                }
            }
            Pattern::Variant { args, .. } => {
                for p in args {
                    self.collect_pattern_checks(p, guards, env, var_types, out);
                }
            }
            _ => {}
        }
    }
}
