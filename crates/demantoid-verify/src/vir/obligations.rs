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

        *self.current_var_type_exprs.borrow_mut() = prev_vte;
        *self.current_const_env.borrow_mut() = prev_cenv;
        Ok(collector.callees_seen)
    }

}
