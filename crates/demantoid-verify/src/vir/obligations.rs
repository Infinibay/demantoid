use super::*;

impl<'a> VirLowerer<'a> {
    #[allow(clippy::type_complexity)]
    pub(super) fn build_fn_summary(
        &self,
        entry: &FnEntry<'a>,
        include_pure_body: bool,
        include_ensures: bool,
    ) -> (
        VirFnSummary,
        Vec<(String, ParamMode, Option<Expr>)>,
        Vec<VirExpr>,
    ) {
        let f = entry.decl;
        let mut params = Vec::new();
        let mut param_info = Vec::new();
        let mut mut_params = Vec::new();
        let mut param_refinements = Vec::new();
        let mut init_env = HashMap::new();
        let mut var_types = HashMap::new();
        let mut fn_const_env = HashMap::new();
        let mut fn_var_type_exprs = HashMap::new();

        let mut const_generic_names: HashSet<String> = HashSet::new();
        for g in entry.impl_generics.iter().chain(f.generics.iter()) {
            if let GenericParam::Const { name, ty, .. } = g {
                const_generic_names.insert(name.clone());
                init_env.insert(name.clone(), VirExpr::Var(name.clone()));
                fn_const_env.insert(name.clone(), VirExpr::Var(name.clone()));
                let g_ty = self.resolve_type_expr_to_ty(ty).unwrap_or(Ty::UInt64);
                var_types.insert(name.clone(), g_ty);
            }
        }

        if let Some(owner_ty) = entry.owner_ty {
            let vty = self.vir_type(owner_ty);
            params.push(("self".to_string(), vty));
            let self_mut = f.name.ends_with('!')
                || body_mutates_field_ref(f.body.as_ref())
                || self.mutating_self_fns.contains(&entry.full_name);
            let mode = if self_mut {
                ParamMode::Mut
            } else {
                ParamMode::Borrow
            };
            param_info.push(("self".to_string(), mode, None));
            if self_mut {
                mut_params.push("self".to_string());
            }
            init_env.insert("self".to_string(), VirExpr::Var("self".to_string()));
            fn_var_type_exprs.insert("self".to_string(), owner_ty.clone());
            let st_ty = self
                .resolve_type_expr_to_ty(owner_ty)
                .unwrap_or(Ty::Unknown);
            var_types.insert("self".to_string(), st_ty);
        }

        for p in &f.params {
            if let Param::Regular {
                mode,
                name,
                ty,
                default,
                ..
            } = p
            {
                let vty = self.vir_type(ty);
                params.push((name.clone(), vty));
                param_info.push((name.clone(), *mode, default.clone()));
                init_env.insert(name.clone(), VirExpr::Var(name.clone()));
                fn_var_type_exprs.insert(name.clone(), ty.clone());
                let p_ty = self.resolve_type_expr_to_ty(ty).unwrap_or(Ty::Unknown);
                var_types.insert(name.clone(), p_ty);
                if *mode == ParamMode::Mut {
                    mut_params.push(name.clone());
                }
                let raw_name = self.resolve_type_name(ty);
                if self.refinements.contains_key(&raw_name) {
                    self.collect_refinement_preds(
                        &raw_name,
                        &VirExpr::Var(name.clone()),
                        &mut param_refinements,
                        &mut HashSet::new(),
                    );
                }
            }
        }

        let prev_vte = std::mem::replace(
            &mut *self.current_var_type_exprs.borrow_mut(),
            fn_var_type_exprs,
        );
        let prev_cenv = std::mem::replace(
            &mut *self.current_const_env.borrow_mut(),
            fn_const_env,
        );

        let ret_binding = f
            .ret
            .as_ref()
            .and_then(|r| r.binding.clone())
            .unwrap_or_else(|| "result".to_string());
        let ret_ty = f
            .ret
            .as_ref()
            .map(|r| self.vir_type(&r.ty))
            .unwrap_or(VirType::Unit);

        let requires: Vec<VirExpr> = f
            .contracts
            .iter()
            .filter(|c| matches!(c.kind, ContractKind::Requires))
            .map(|c| self.lower_expr_internal(&c.expr, None, &init_env, &var_types))
            .collect();

        let has_mut_params = !mut_params.is_empty();
        // Never expose `ensures` containing `mut` param post-state in `VirFnSummary`,
        // because `solver.rs` instantiates `ensures` with a single argument per param
        // (which would turn `x == old(x) + 1` into the contradictory `x == x + 1`!).
        let mut ensures: Vec<VirExpr> = if include_ensures && !has_mut_params {
            f.contracts
                .iter()
                .filter(|c| matches!(c.kind, ContractKind::Ensures))
                .map(|c| self.lower_expr_internal(&c.expr, None, &init_env, &var_types))
                .collect()
        } else {
            Vec::new()
        };

        // Include refined return type predicate(s) in ensures
        if include_ensures && !has_mut_params {
            if let Some(ret_spec) = &f.ret {
                let raw_ret = self.resolve_type_name(&ret_spec.ty);
                if self.refinements.contains_key(&raw_ret) {
                    self.collect_refinement_preds(
                        &raw_ret,
                        &VirExpr::Var(ret_binding.clone()),
                        &mut ensures,
                        &mut HashSet::new(),
                    );
                }
            }
        }

        let decreases: Vec<VirExpr> = f
            .contracts
            .iter()
            .filter(|c| matches!(c.kind, ContractKind::Decreases))
            .map(|c| self.lower_expr_internal(&c.expr, None, &init_env, &var_types))
            .collect();

        let ret_is_optional = f
            .ret
            .as_ref()
            .map(|r| is_optional_type_expr(&r.ty))
            .unwrap_or(false);

        let pure_body = if include_pure_body && mut_params.is_empty() {
            f.body.as_ref().map(|b| {
                let wrap = |val: VirExpr,
                            ast_opt: Option<&Expr>,
                            _env: &HashMap<String, VirExpr>,
                            types: &HashMap<String, Ty>| {
                    if ret_is_optional {
                        self.maybe_wrap_optional(val, ast_opt, types)
                    } else {
                        val
                    }
                };
                self.lower_fn_body_cps(b, &init_env, &var_types, &wrap, &wrap)
            })
        } else {
            None
        };

        *self.current_var_type_exprs.borrow_mut() = prev_vte;
        *self.current_const_env.borrow_mut() = prev_cenv;

        // C10: Never expose unbound const-generic parameters (e.g. `N` in `Ring[N]`) in
        // `VirFnSummary.ensures` or `pure_body`, where callers of distinct instantiations
        // (`Ring[4]` vs `Ring[8]`) would conflate `N == N` or suffer capture by a local `N`.
        let requires: Vec<VirExpr> = if const_generic_names.is_empty() {
            requires
        } else {
            let mut cg_subst = HashMap::new();
            for cg in &const_generic_names {
                cg_subst.insert(cg.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("cg_{cg}"))));
            }
            requires.into_iter().map(|r| r.substitute(&cg_subst)).collect()
        };
        if !const_generic_names.is_empty() {
            ensures.retain(|e| !vir_expr_mentions_any(e, &const_generic_names));
        }
        let pure_body = pure_body.filter(|pb| {
            const_generic_names.is_empty() || !vir_expr_mentions_any(pb, &const_generic_names)
        });

        let summary = VirFnSummary {
            name: entry.full_name.clone(),
            params,
            ret_binding,
            ret_ty,
            has_mut_params: !mut_params.is_empty(),
            param_refinements,
            requires,
            ensures,
            pure_body,
        };
        (summary, param_info, decreases)
    }

    pub(super) fn collect_fn_obligations(
        &self,
        entry: &FnEntry<'a>,
        out: &mut Vec<VirObligation>,
        spec_profiles: &mut Vec<VirFnSpecProfile>,
    ) -> Result<Vec<(String, Span)>, Vec<Diagnostic>> {
        let f = entry.decl;
        let fn_name = &entry.full_name;
        let mut params = Vec::new();
        let mut hyps = Vec::new();
        let mut mut_params = Vec::new();
        let mut init_env = HashMap::new();
        let mut var_types = HashMap::new();
        let mut fn_const_env = HashMap::new();
        let mut fn_var_type_exprs = HashMap::new();

        let mut mut_struct_params: Vec<(String, &TypeExpr)> = Vec::new();

        // Register const generic parameters (from `impl[const N: Size]` and function generics)
        for g in entry.impl_generics.iter().chain(f.generics.iter()) {
            if let GenericParam::Const { name, ty, .. } = g {
                if !init_env.contains_key(name) {
                    params.push((name.clone(), VirType::Int));
                    let var_expr = VirExpr::Var(name.clone());
                    init_env.insert(name.clone(), var_expr.clone());
                    fn_const_env.insert(name.clone(), var_expr.clone());
                    let g_ty = self.resolve_type_expr_to_ty(ty).unwrap_or(Ty::UInt64);
                    var_types.insert(name.clone(), g_ty);
                    hyps.extend(self.type_bounds_for(&var_expr, ty, &fn_const_env, &var_types));
                }
            }
        }

        if let Some(owner_ty) = entry.owner_ty {
            let vty = self.vir_type(owner_ty);
            params.push(("self".to_string(), vty));
            let self_mut = f.name.ends_with('!')
                || body_mutates_field_ref(f.body.as_ref())
                || self.mutating_self_fns.contains(&entry.full_name);
            if self_mut {
                mut_params.push("self".to_string());
                mut_struct_params.push(("self".to_string(), owner_ty));
            }
            let var_expr = VirExpr::Var("self".to_string());
            init_env.insert("self".to_string(), var_expr.clone());
            fn_var_type_exprs.insert("self".to_string(), owner_ty.clone());
            let st_ty = self
                .resolve_type_expr_to_ty(owner_ty)
                .unwrap_or(Ty::Unknown);
            var_types.insert("self".to_string(), st_ty);
            hyps.extend(self.type_bounds_for(&var_expr, owner_ty, &fn_const_env, &var_types));
        }

        for p in &f.params {
            if let Param::Regular { mode, name, ty, .. } = p {
                let vty = self.vir_type(ty);
                params.push((name.clone(), vty));
                if *mode == ParamMode::Mut {
                    mut_params.push(name.clone());
                    mut_struct_params.push((name.clone(), ty));
                }
                let var_expr = VirExpr::Var(name.clone());
                init_env.insert(name.clone(), var_expr.clone());
                fn_var_type_exprs.insert(name.clone(), ty.clone());
                let p_ty = self.resolve_type_expr_to_ty(ty).unwrap_or(Ty::Unknown);
                var_types.insert(name.clone(), p_ty);
                hyps.extend(self.type_bounds_for(&var_expr, ty, &fn_const_env, &var_types));
            }
        }

        if f.modifiers.is_gpu {
            let gpu_coords = [
                ("__gpu_id", true),
                ("__gpu_block_id_x", true),
                ("__gpu_thread_id_x", true),
                ("__gpu_block_dim_x", false),
                ("__gpu_grid_dim_x", false),
                ("__gpu_block_id_y", true),
                ("__gpu_thread_id_y", true),
                ("__gpu_block_dim_y", false),
                ("__gpu_grid_dim_y", false),
                ("__gpu_subgroup_size", false),
                ("__gpu_lane_id", true),
            ];
            for (cname, allow_zero) in gpu_coords {
                params.push((cname.to_string(), VirType::Int));
                let v = VirExpr::Var(cname.to_string());
                let lo = if allow_zero { 0 } else { 1 };
                hyps.push(VirExpr::ge(v.clone(), VirExpr::int(lo)));
                hyps.push(VirExpr::le(v, VirExpr::Int(i64_max())));
            }
            hyps.push(VirExpr::lt(
                VirExpr::Var("__gpu_thread_id_x".to_string()),
                VirExpr::Var("__gpu_block_dim_x".to_string()),
            ));
            hyps.push(VirExpr::lt(
                VirExpr::Var("__gpu_block_id_x".to_string()),
                VirExpr::Var("__gpu_grid_dim_x".to_string()),
            ));
            hyps.push(VirExpr::lt(
                VirExpr::Var("__gpu_lane_id".to_string()),
                VirExpr::Var("__gpu_subgroup_size".to_string()),
            ));
        }

        let prev_vte = std::mem::replace(
            &mut *self.current_var_type_exprs.borrow_mut(),
            fn_var_type_exprs,
        );
        let prev_cenv = std::mem::replace(
            &mut *self.current_const_env.borrow_mut(),
            fn_const_env.clone(),
        );

        // Collect `requires` clauses
        for c in &f.contracts {
            if matches!(c.kind, ContractKind::Requires) {
                hyps.push(self.lower_expr_internal(&c.expr, None, &init_env, &var_types));
            }
        }

        // Collect division safety, call-site requires, and exact cast checks inside body
        let mut collector = CheckCollector::default();
        if let Some(body) = &f.body {
            let mut check_env = init_env.clone();
            let mut check_types = var_types.clone();
            let mut guards = Vec::new();
            match body {
                FnBody::Expr(e) => {
                    self.collect_body_checks(
                        e,
                        &mut guards,
                        &mut check_env,
                        &mut check_types,
                        &mut collector,
                    );
                }
                FnBody::Block(stmts) => {
                    let _ = self.collect_body_checks_block(
                        stmts,
                        &mut guards,
                        &mut check_env,
                        &mut check_types,
                        &mut collector,
                    );
                }
            }
        }

        // 1. Division safety obligations: (rhs != 0) && !(lhs == MIN && rhs == -1)
        for (i, dc) in collector.divs.into_iter().enumerate() {
            let mut all_assumptions = hyps.clone();
            all_assumptions.extend(dc.guards);
            let goal = match dc.signed_min {
                Some(min_val) => VirExpr::and(
                    VirExpr::ne(dc.rhs.clone(), VirExpr::int(0)),
                    VirExpr::not(VirExpr::and(
                        VirExpr::eq(dc.lhs, VirExpr::Int(min_val)),
                        VirExpr::eq(dc.rhs, VirExpr::int(-1)),
                    )),
                ),
                None => VirExpr::ne(dc.rhs, VirExpr::int(0)),
            };
            out.push(VirObligation {
                name: format!("{fn_name}_div_safe_{i}"),
                fn_name: fn_name.clone(),
                kind: ObligationKind::DivSafe,
                span: dc.span,
                params: params.clone(),
                assumptions: all_assumptions,
                goal,
            });
        }

        // 2. Call-site requires (and recursive decreases) obligations
        let mut call_idx = 0usize;
        let mut dec_idx = 0usize;
        for cc in collector.calls {
            if let Some(summary) = self.fn_summaries.get(&cc.callee) {
                if summary.params.len() == cc.args.len() {
                    let mut subst = HashMap::new();
                    for ((pname, _), arg_expr) in summary.params.iter().zip(cc.args.iter()) {
                        subst.insert(pname.clone(), arg_expr.clone());
                    }
                    for req in summary
                        .param_refinements
                        .iter()
                        .chain(summary.requires.iter())
                    {
                        let mut all_assumptions = hyps.clone();
                        all_assumptions.extend(cc.guards.clone());
                        let goal = req.substitute(&subst);
                        out.push(VirObligation {
                            name: format!("{fn_name}_call_req_{}_{call_idx}", cc.callee),
                            fn_name: fn_name.clone(),
                            kind: ObligationKind::CallRequires {
                                callee: cc.callee.clone(),
                            },
                            span: cc.span,
                            params: params.clone(),
                            assumptions: all_assumptions,
                            goal,
                        });
                        call_idx += 1;
                    }
                    // If self-recursive with `decreases` measures, prove strict well-founded decrease
                    if cc.callee == *fn_name {
                        if let Some(measures) = self.fn_decreases.get(fn_name) {
                            for m in measures {
                                let m_call = m.substitute(&subst);
                                let mut all_assumptions = hyps.clone();
                                all_assumptions.extend(cc.guards.clone());
                                let goal = VirExpr::and(
                                    VirExpr::le(VirExpr::int(0), m_call.clone()),
                                    VirExpr::lt(m_call, m.clone()),
                                );
                                out.push(VirObligation {
                                    name: format!("{fn_name}_decreases_{dec_idx}"),
                                    fn_name: fn_name.clone(),
                                    kind: ObligationKind::Decreases {
                                        callee: cc.callee.clone(),
                                    },
                                    span: cc.span,
                                    params: params.clone(),
                                    assumptions: all_assumptions,
                                    goal,
                                });
                                dec_idx += 1;
                            }
                        }
                    }
                }
            }
        }

        // 2b. Exact cast bounds obligations (e.g. `.to_u64_exact`)
        for (i, cast) in collector.casts.into_iter().enumerate() {
            let mut all_assumptions = hyps.clone();
            all_assumptions.extend(cast.guards);
            let goal = VirExpr::and(
                VirExpr::le(VirExpr::Int(cast.min), cast.expr.clone()),
                VirExpr::le(cast.expr, VirExpr::Int(cast.max)),
            );
            out.push(VirObligation {
                name: format!("{fn_name}_exact_cast_{i}"),
                fn_name: fn_name.clone(),
                kind: ObligationKind::ExactCast,
                span: cast.span,
                params: params.clone(),
                assumptions: all_assumptions,
                goal,
            });
        }

        // 2c. Loop invariant, loop decreases, and proof lemma obligations
        for (i, ex) in collector.extra.into_iter().enumerate() {
            let mut all_assumptions = hyps.clone();
            all_assumptions.extend(ex.guards);
            let mut ob_params = params.clone();
            ob_params.extend(ex.extra_params);
            out.push(VirObligation {
                name: format!("{fn_name}_{}_{i}", ex.name_suffix),
                fn_name: fn_name.clone(),
                kind: ex.kind,
                span: ex.span,
                params: ob_params,
                assumptions: all_assumptions,
                goal: ex.goal,
            });
        }

        // 2d. GPU concurrency obligations (barrier convergence + symbolic data-race freedom)
        if f.modifiers.is_gpu {
            Self::emit_gpu_concurrency_obligations(
                fn_name,
                &params,
                &hyps,
                &collector.gpu_barriers,
                &collector.gpu_writes,
                out,
            );
        }

        // 3. Postcondition (`ensures`), struct invariant preservation, and refined return type obligations
        let ensures_clauses: Vec<&ContractClause> = f
            .contracts
            .iter()
            .filter(|c| matches!(c.kind, ContractKind::Ensures))
            .collect();

        let ret_binding = f
            .ret
            .as_ref()
            .and_then(|r| r.binding.clone())
            .unwrap_or_else(|| "result".to_string());
        let ret_is_optional = f
            .ret
            .as_ref()
            .map(|r| is_optional_type_expr(&r.ty))
            .unwrap_or(false);

        let mut ret_refinement_preds: Vec<VirExpr> = Vec::new();
        if let Some(ret_spec) = &f.ret {
            let raw_ret = self.resolve_type_name(&ret_spec.ty);
            if self.refinements.contains_key(&raw_ret) {
                self.collect_refinement_preds(
                    &raw_ret,
                    &VirExpr::Var(ret_binding.clone()),
                    &mut ret_refinement_preds,
                    &mut HashSet::new(),
                );
            }
        }

        // Collect direct AND nested struct invariants that must be preserved by mutating methods / functions
        let mut param_inv_targets: Vec<(String, StructInvTarget<'_>)> = Vec::new();
        for (pname, pty) in &mut_struct_params {
            let mut targets = Vec::new();
            self.collect_struct_inv_targets(
                pty,
                &fn_const_env,
                &var_types,
                &mut Vec::new(),
                &mut HashSet::new(),
                &mut targets,
            );
            for t in targets {
                param_inv_targets.push((pname.clone(), t));
            }
        }
        let mut ret_inv_targets: Vec<StructInvTarget<'_>> = Vec::new();
        if let Some(r) = f.ret.as_ref() {
            self.collect_struct_inv_targets(
                &r.ty,
                &fn_const_env,
                &var_types,
                &mut Vec::new(),
                &mut HashSet::new(),
                &mut ret_inv_targets,
            );
        }

        if !ensures_clauses.is_empty()
            || !ret_refinement_preds.is_empty()
            || !param_inv_targets.is_empty()
            || !ret_inv_targets.is_empty()
        {
            let body = f.body.as_ref().unwrap();
            let mut_set: HashSet<String> = mut_params.iter().cloned().collect();
            let prev_bool_cps = self.in_bool_obligation_cps.replace(true);

            for (ei, c) in ensures_clauses.iter().enumerate() {
                let eval_ensures = |ret_val: VirExpr,
                                    ast_opt: Option<&Expr>,
                                    post_env: &HashMap<String, VirExpr>,
                                    post_types: &HashMap<String, Ty>| {
                    let wrapped_ret = if ret_is_optional {
                        self.maybe_wrap_optional(ret_val, ast_opt, post_types)
                    } else {
                        ret_val
                    };
                    let mut ensures_env = init_env.clone();
                    for mp in &mut_set {
                        if let Some(v) = post_env.get(mp) {
                            ensures_env.insert(mp.clone(), v.clone());
                        }
                    }
                    ensures_env.insert(ret_binding.clone(), wrapped_ret);
                    self.lower_expr_internal(&c.expr, None, &ensures_env, &var_types)
                };
                let goal = self.lower_fn_body_cps(
                    body,
                    &init_env,
                    &var_types,
                    &eval_ensures,
                    &eval_ensures,
                );
                out.push(VirObligation {
                    name: format!("{fn_name}_ensures_{ei}"),
                    fn_name: fn_name.clone(),
                    kind: ObligationKind::Ensures,
                    span: c.span,
                    params: params.clone(),
                    assumptions: hyps.clone(),
                    goal,
                });
            }

            let ret_span = f.ret.as_ref().map(|r| r.ty.span).unwrap_or(f.span);
            for (ri, pred) in ret_refinement_preds.iter().enumerate() {
                let eval_ret_ref = |ret_val: VirExpr,
                                    ast_opt: Option<&Expr>,
                                    _post_env: &HashMap<String, VirExpr>,
                                    post_types: &HashMap<String, Ty>| {
                    let wrapped_ret = if ret_is_optional {
                        self.maybe_wrap_optional(ret_val, ast_opt, post_types)
                    } else {
                        ret_val
                    };
                    let mut subst = HashMap::new();
                    subst.insert(ret_binding.clone(), wrapped_ret);
                    pred.substitute(&subst)
                };
                let goal = self.lower_fn_body_cps(
                    body,
                    &init_env,
                    &var_types,
                    &eval_ret_ref,
                    &eval_ret_ref,
                );
                out.push(VirObligation {
                    name: format!("{fn_name}_ret_refinement_{ri}"),
                    fn_name: fn_name.clone(),
                    kind: ObligationKind::Ensures,
                    span: ret_span,
                    params: params.clone(),
                    assumptions: hyps.clone(),
                    goal,
                });
            }

            // Struct invariant preservation for mutated `self` and `mut` struct params (including nested structs!)
            let mut inv_idx = 0usize;
            for (pname, target) in &param_inv_targets {
                let eval_inv = |_ret_val: VirExpr,
                                _ast_opt: Option<&Expr>,
                                post_env: &HashMap<String, VirExpr>,
                                _post_types: &HashMap<String, Ty>| {
                    let mut cur_val = post_env
                        .get(pname)
                        .cloned()
                        .unwrap_or_else(|| VirExpr::Var(pname.clone()));
                    for fld in &target.field_path {
                        cur_val = VirExpr::Field {
                            base: Box::new(cur_val),
                            field: fld.clone(),
                        };
                    }
                    let mut inv_env = target.const_env.clone();
                    inv_env.insert("self".to_string(), cur_val.clone());
                    let mut inv_types = var_types.clone();
                    inv_types.extend(target.const_types.clone());
                    inv_types.insert(
                        "self".to_string(),
                        Ty::Struct {
                            name: target.struct_name.clone(),
                            is_view: target.is_view,
                        },
                    );
                    let saved_vte = self.current_var_type_exprs.borrow().clone();
                    let saved_cenv = self.current_const_env.borrow().clone();
                    self.current_var_type_exprs
                        .borrow_mut()
                        .insert("self".to_string(), target.struct_ty.clone());
                    *self.current_const_env.borrow_mut() = target.outer_const_env.clone();
                    let res = self.lower_expr_internal(
                        target.inv_expr,
                        Some(&cur_val),
                        &inv_env,
                        &inv_types,
                    );
                    *self.current_var_type_exprs.borrow_mut() = saved_vte;
                    *self.current_const_env.borrow_mut() = saved_cenv;
                    res
                };
                let goal = self.lower_fn_body_cps(
                    body,
                    &init_env,
                    &var_types,
                    &eval_inv,
                    &eval_inv,
                );
                out.push(VirObligation {
                    name: format!("{fn_name}_struct_inv_{inv_idx}"),
                    fn_name: fn_name.clone(),
                    kind: ObligationKind::StructInvariant {
                        struct_name: target.struct_name.clone(),
                    },
                    span: target.inv_expr.span,
                    params: params.clone(),
                    assumptions: hyps.clone(),
                    goal,
                });
                inv_idx += 1;
            }

            // Struct invariant check on returned struct value (including nested structs!)
            for target in &ret_inv_targets {
                let eval_ret_inv = |ret_val: VirExpr,
                                    _ast_opt: Option<&Expr>,
                                    _post_env: &HashMap<String, VirExpr>,
                                    _post_types: &HashMap<String, Ty>| {
                    let mut cur_val = ret_val;
                    for fld in &target.field_path {
                        cur_val = VirExpr::Field {
                            base: Box::new(cur_val),
                            field: fld.clone(),
                        };
                    }
                    let mut inv_env = target.const_env.clone();
                    inv_env.insert("self".to_string(), cur_val.clone());
                    let mut inv_types = var_types.clone();
                    inv_types.extend(target.const_types.clone());
                    inv_types.insert(
                        "self".to_string(),
                        Ty::Struct {
                            name: target.struct_name.clone(),
                            is_view: target.is_view,
                        },
                    );
                    let saved_vte = self.current_var_type_exprs.borrow().clone();
                    let saved_cenv = self.current_const_env.borrow().clone();
                    self.current_var_type_exprs
                        .borrow_mut()
                        .insert("self".to_string(), target.struct_ty.clone());
                    *self.current_const_env.borrow_mut() = target.outer_const_env.clone();
                    let res = self.lower_expr_internal(
                        target.inv_expr,
                        Some(&cur_val),
                        &inv_env,
                        &inv_types,
                    );
                    *self.current_var_type_exprs.borrow_mut() = saved_vte;
                    *self.current_const_env.borrow_mut() = saved_cenv;
                    res
                };
                let goal = self.lower_fn_body_cps(
                    body,
                    &init_env,
                    &var_types,
                    &eval_ret_inv,
                    &eval_ret_inv,
                );
                out.push(VirObligation {
                    name: format!("{fn_name}_ret_struct_inv_{inv_idx}"),
                    fn_name: fn_name.clone(),
                    kind: ObligationKind::StructInvariant {
                        struct_name: target.struct_name.clone(),
                    },
                    span: ret_span,
                    params: params.clone(),
                    assumptions: hyps.clone(),
                    goal,
                });
                inv_idx += 1;
            }
            self.in_bool_obligation_cps.set(prev_bool_cps);
        }

        // 4. Record contract profile for `--audit-specs` (vacuity, tautology & adversarial witnesses)
        if !f.modifiers.is_spec {
            let has_explicit_requires = f
                .contracts
                .iter()
                .any(|c| matches!(c.kind, ContractKind::Requires))
                || self.has_refined_params(f);
            if has_explicit_requires || !ensures_clauses.is_empty() {
                let ret_ty = f
                    .ret
                    .as_ref()
                    .map(|r| self.vir_type(&r.ty))
                    .unwrap_or(VirType::Unit);
                let mut post_params = Vec::new();
                let mut post_type_bounds = Vec::new();
                let mut spec_ensures_env = init_env.clone();

                if let Some(r) = &f.ret {
                    if !matches!(ret_ty, VirType::Unit) {
                        post_params.push((ret_binding.clone(), ret_ty.clone()));
                        let rv = VirExpr::Var(ret_binding.clone());
                        post_type_bounds.extend(self.type_bounds_for(
                            &rv,
                            &r.ty,
                            &fn_const_env,
                            &var_types,
                        ));
                        spec_ensures_env.insert(ret_binding.clone(), rv);
                    }
                }
                for (mp, mty) in &mut_struct_params {
                    let post_name = format!("{mp}_post");
                    let pv = VirExpr::Var(post_name.clone());
                    let mvty = self.vir_type(mty);
                    post_params.push((post_name, mvty));
                    post_type_bounds.extend(self.type_bounds_for(
                        &pv,
                        mty,
                        &fn_const_env,
                        &var_types,
                    ));
                    spec_ensures_env.insert(mp.clone(), pv);
                }

                let mut lowered_ensures = Vec::new();
                for c in &ensures_clauses {
                    let lowered =
                        self.lower_expr_internal(&c.expr, None, &spec_ensures_env, &var_types);
                    lowered_ensures.push((c.span, lowered));
                }

                spec_profiles.push(VirFnSpecProfile {
                    fn_name: fn_name.clone(),
                    span: f.span,
                    params: params.clone(),
                    pre_assumptions: hyps.clone(),
                    has_explicit_requires,
                    ret_binding: ret_binding.clone(),
                    ret_ty,
                    post_params,
                    post_type_bounds,
                    ensures_clauses: lowered_ensures,
                });
            }
        }

        *self.current_var_type_exprs.borrow_mut() = prev_vte;
        *self.current_const_env.borrow_mut() = prev_cenv;
        Ok(collector.callees_seen)
    }

    fn emit_gpu_concurrency_obligations(
        fn_name: &str,
        params: &[(String, VirType)],
        hyps: &[VirExpr],
        barriers: &[GpuBarrierCheck],
        writes: &[GpuWriteCheck],
        out: &mut Vec<VirObligation>,
    ) {
        const WG_VARYING: &[&str] = &[
            "__gpu_id",
            "__gpu_thread_id_x",
            "__gpu_thread_id_y",
            "__gpu_lane_id",
        ];
        const GLOBAL_VARYING: &[&str] = &[
            "__gpu_id",
            "__gpu_block_id_x",
            "__gpu_thread_id_x",
            "__gpu_block_id_y",
            "__gpu_thread_id_y",
            "__gpu_lane_id",
        ];

        fn collect_vars_in(e: &VirExpr, out: &mut HashSet<String>) {
            match e {
                VirExpr::Var(n) => {
                    out.insert(n.clone());
                }
                VirExpr::Neg(a)
                | VirExpr::Not(a)
                | VirExpr::Field { base: a, .. }
                | VirExpr::IsVariant { expr: a, .. }
                | VirExpr::CtorArg { expr: a, .. } => {
                    collect_vars_in(a, out);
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
                | VirExpr::Implies(a, b)
                | VirExpr::Select { array: a, index: b }
                | VirExpr::CountBool { array: a, len: b, .. }
                | VirExpr::SeqSum { array: a, len: b, .. } => {
                    collect_vars_in(a, out);
                    collect_vars_in(b, out);
                }
                VirExpr::Ite(cond, then_e, else_e) => {
                    collect_vars_in(cond, out);
                    collect_vars_in(then_e, out);
                    collect_vars_in(else_e, out);
                }
                VirExpr::Let { name, val, body } => {
                    collect_vars_in(val, out);
                    let mut inner = HashSet::new();
                    collect_vars_in(body, &mut inner);
                    inner.remove(name);
                    out.extend(inner);
                }
                VirExpr::StructUpdate { base, updates } => {
                    collect_vars_in(base, out);
                    for (_, v) in updates {
                        collect_vars_in(v, out);
                    }
                }
                VirExpr::Store { array, index, value } => {
                    collect_vars_in(array, out);
                    collect_vars_in(index, out);
                    collect_vars_in(value, out);
                }
                VirExpr::ForallRange { var, lo, hi, body } => {
                    collect_vars_in(lo, out);
                    collect_vars_in(hi, out);
                    let mut inner = HashSet::new();
                    collect_vars_in(body, &mut inner);
                    inner.remove(var);
                    out.extend(inner);
                }
                VirExpr::FnCall { args, .. } | VirExpr::Ctor { args, .. } => {
                    for a in args {
                        collect_vars_in(a, out);
                    }
                }
                VirExpr::StructLit { fields, .. } => {
                    for (_, v) in fields {
                        collect_vars_in(v, out);
                    }
                }
                VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Opaque(_) => {}
            }
        }

        fn conjoin(exprs: &[VirExpr]) -> VirExpr {
            exprs
                .iter()
                .cloned()
                .reduce(VirExpr::and)
                .unwrap_or(VirExpr::Bool(true))
        }

        let uniform_param_names: HashSet<&str> = params
            .iter()
            .map(|(n, _)| n.as_str())
            .filter(|n| !GLOBAL_VARYING.contains(n))
            .collect();

        // (a) Barrier convergence: if any active guard before `gpu.barrier!` depends on
        // workgroup-varying coordinates or thread-local loop state, prove that any two
        // distinct threads in the same workgroup agree on reaching the barrier (`g(t1) <=> g(t2)`).
        for (bi, bc) in barriers.iter().enumerate() {
            let mut guard_vars = HashSet::new();
            for g in &bc.guards {
                collect_vars_in(g, &mut guard_vars);
            }
            let varying_vars: Vec<String> = guard_vars
                .iter()
                .filter(|v| {
                    WG_VARYING.contains(&v.as_str())
                        || (!uniform_param_names.contains(v.as_str())
                            && !matches!(v.as_str(), "__gpu_block_id_x" | "__gpu_block_id_y"))
                })
                .cloned()
                .collect();
            if varying_vars.is_empty() {
                continue;
            }

            let mut rename_set: HashSet<String> =
                WG_VARYING.iter().map(|s| (*s).to_string()).collect();
            rename_set.extend(varying_vars);

            let mut s1 = HashMap::new();
            let mut s2 = HashMap::new();
            let mut ob_params: Vec<(String, VirType)> = params
                .iter()
                .filter(|(n, _)| !rename_set.contains(n))
                .cloned()
                .collect();
            let mut sorted_renames: Vec<String> = rename_set.into_iter().collect();
            sorted_renames.sort();
            for v in &sorted_renames {
                let v1 = format!("{v}_t1");
                let v2 = format!("{v}_t2");
                ob_params.push((v1.clone(), VirType::Int));
                ob_params.push((v2.clone(), VirType::Int));
                s1.insert(v.clone(), VirExpr::Var(v1));
                s2.insert(v.clone(), VirExpr::Var(v2));
            }

            let mut assumptions = Vec::new();
            for h in hyps {
                let h1 = h.substitute(&s1);
                let h2 = h.substitute(&s2);
                assumptions.push(h1.clone());
                if h2 != h1 {
                    assumptions.push(h2);
                }
            }
            // Two distinct threads in the same workgroup
            assumptions.push(VirExpr::ne(
                VirExpr::Var("__gpu_id_t1".to_string()),
                VirExpr::Var("__gpu_id_t2".to_string()),
            ));
            assumptions.push(VirExpr::or(
                VirExpr::ne(
                    VirExpr::Var("__gpu_thread_id_x_t1".to_string()),
                    VirExpr::Var("__gpu_thread_id_x_t2".to_string()),
                ),
                VirExpr::ne(
                    VirExpr::Var("__gpu_thread_id_y_t1".to_string()),
                    VirExpr::Var("__gpu_thread_id_y_t2".to_string()),
                ),
            ));

            let g1 = conjoin(&bc.guards.iter().map(|g| g.substitute(&s1)).collect::<Vec<_>>());
            let g2 = conjoin(&bc.guards.iter().map(|g| g.substitute(&s2)).collect::<Vec<_>>());
            let goal = VirExpr::and(
                VirExpr::implies(g1.clone(), g2.clone()),
                VirExpr::implies(g2, g1),
            );
            out.push(VirObligation {
                name: format!("{fn_name}_gpu_barrier_conv_{bi}"),
                fn_name: fn_name.to_string(),
                kind: ObligationKind::GpuBarrierConvergent,
                span: bc.span,
                params: ob_params,
                assumptions,
                goal,
            });
        }

        // (b) Inter-thread data-race freedom on `mut GpuSlice[T]` writes:
        // for every pair of writes `(wi, wj)` to the same slice (including `i == j`),
        // prove that two distinct global threads `(t1 != t2)` that both execute their writes
        // must write to distinct indices (`idx_i(t1) != idx_j(t2)`).
        let mut grouped: Vec<(String, Vec<&GpuWriteCheck>)> = Vec::new();
        for w in writes {
            if let Some((_, list)) = grouped.iter_mut().find(|(name, _)| name == &w.slice_name) {
                list.push(w);
            } else {
                grouped.push((w.slice_name.clone(), vec![w]));
            }
        }

        let mut race_idx = 0usize;
        for (slice_name, slice_writes) in grouped {
            for (i, wi) in slice_writes.iter().enumerate() {
                for wj in &slice_writes[i..] {
                    let mut all_vars = HashSet::new();
                    collect_vars_in(&wi.index, &mut all_vars);
                    collect_vars_in(&wj.index, &mut all_vars);
                    for g in wi.guards.iter().chain(wj.guards.iter()) {
                        collect_vars_in(g, &mut all_vars);
                    }
                    let mut rename_set: HashSet<String> =
                        GLOBAL_VARYING.iter().map(|s| (*s).to_string()).collect();
                    for v in all_vars {
                        if !uniform_param_names.contains(v.as_str()) {
                            rename_set.insert(v);
                        }
                    }

                    let mut s1 = HashMap::new();
                    let mut s2 = HashMap::new();
                    let mut ob_params: Vec<(String, VirType)> = params
                        .iter()
                        .filter(|(n, _)| !rename_set.contains(n))
                        .cloned()
                        .collect();
                    let mut sorted_renames: Vec<String> = rename_set.into_iter().collect();
                    sorted_renames.sort();
                    for v in &sorted_renames {
                        let v1 = format!("{v}_t1");
                        let v2 = format!("{v}_t2");
                        ob_params.push((v1.clone(), VirType::Int));
                        ob_params.push((v2.clone(), VirType::Int));
                        s1.insert(v.clone(), VirExpr::Var(v1));
                        s2.insert(v.clone(), VirExpr::Var(v2));
                    }

                    let mut assumptions = Vec::new();
                    for h in hyps {
                        let h1 = h.substitute(&s1);
                        let h2 = h.substitute(&s2);
                        assumptions.push(h1.clone());
                        if h2 != h1 {
                            assumptions.push(h2);
                        }
                    }
                    // Two distinct global threads
                    assumptions.push(VirExpr::ne(
                        VirExpr::Var("__gpu_id_t1".to_string()),
                        VirExpr::Var("__gpu_id_t2".to_string()),
                    ));
                    assumptions.push(VirExpr::or(
                        VirExpr::or(
                            VirExpr::ne(
                                VirExpr::Var("__gpu_block_id_x_t1".to_string()),
                                VirExpr::Var("__gpu_block_id_x_t2".to_string()),
                            ),
                            VirExpr::ne(
                                VirExpr::Var("__gpu_thread_id_x_t1".to_string()),
                                VirExpr::Var("__gpu_thread_id_x_t2".to_string()),
                            ),
                        ),
                        VirExpr::or(
                            VirExpr::ne(
                                VirExpr::Var("__gpu_block_id_y_t1".to_string()),
                                VirExpr::Var("__gpu_block_id_y_t2".to_string()),
                            ),
                            VirExpr::ne(
                                VirExpr::Var("__gpu_thread_id_y_t1".to_string()),
                                VirExpr::Var("__gpu_thread_id_y_t2".to_string()),
                            ),
                        ),
                    ));
                    for g in &wi.guards {
                        assumptions.push(g.substitute(&s1));
                    }
                    for g in &wj.guards {
                        assumptions.push(g.substitute(&s2));
                    }

                    let idx1 = wi.index.substitute(&s1);
                    let idx2 = wj.index.substitute(&s2);
                    out.push(VirObligation {
                        name: format!("{fn_name}_gpu_race_{slice_name}_{race_idx}"),
                        fn_name: fn_name.to_string(),
                        kind: ObligationKind::GpuDataRaceFree {
                            slice_name: slice_name.clone(),
                        },
                        span: wj.span,
                        params: ob_params,
                        assumptions,
                        goal: VirExpr::ne(idx1, idx2),
                    });
                    race_idx += 1;
                }
            }
        }
    }

}
