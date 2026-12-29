use super::*;

impl<'a> VirLowerer<'a> {
    /// Returns `true` if this block unconditionally returns (control never falls through).
    pub(super) fn collect_body_checks_block(
        &self,
        stmts: &[Stmt],
        guards: &mut Vec<VirExpr>,
        local_env: &mut HashMap<String, VirExpr>,
        local_types: &mut HashMap<String, Ty>,
        out: &mut CheckCollector,
    ) -> bool {
        let saved_len = guards.len();
        let mut always_returns = false;
        for (idx, stmt) in stmts.iter().enumerate() {
            match &stmt.kind {
                StmtKind::Expr(Expr {
                    kind:
                        ExprKind::If {
                            cond,
                            then_branch,
                            elsifs,
                            else_branch,
                        },
                    ..
                }) => {
                    if self.collect_if_checks(
                        cond,
                        then_branch,
                        elsifs,
                        else_branch.as_deref(),
                        guards,
                        local_env,
                        local_types,
                        out,
                    ) {
                        always_returns = true;
                        break;
                    }
                }
                StmtKind::Expr(Expr {
                    kind: ExprKind::Match { scrutinee, arms },
                    ..
                }) => {
                    if self.collect_match_checks(
                        scrutinee,
                        arms,
                        guards,
                        local_env,
                        local_types,
                        out,
                    ) {
                        always_returns = true;
                        break;
                    }
                }
                StmtKind::Expr(e) => {
                    self.collect_body_checks(e, guards, local_env, local_types, out);
                }
                StmtKind::TypedLet { name, ty, value } => {
                    let pre_env = local_env.clone();
                    let pre_types = local_types.clone();
                    self.collect_body_checks(value, guards, local_env, local_types, out);
                    let v = match &value.kind {
                        ExprKind::OrControl {
                            expr: inner,
                            fallback: OrFallback::Return(_),
                        } => self.lower_or_control_probe(inner, &pre_env, &pre_types).1,
                        _ => self.lower_expr_internal(value, None, &pre_env, &pre_types),
                    };
                    if let Some(t) = self
                        .resolve_type_expr_to_ty(ty)
                        .or_else(|| self.infer_expr_ty(value, &pre_types))
                    {
                        local_types.insert(name.clone(), t);
                    }
                    local_env.insert(name.clone(), v);
                }
                StmtKind::Assign { target, op, value } => {
                    // Check target subexpressions (e.g. index or base in `arr[a/b] = v`)
                    // and record writes to `GpuSlice` buffers for inter-thread race verification.
                    let record_gpu_write = |lhs: &Expr,
                                            guards: &[VirExpr],
                                            env: &HashMap<String, VirExpr>,
                                            types: &HashMap<String, Ty>,
                                            out: &mut CheckCollector| {
                        if let ExprKind::Index { base, index } = &lhs.kind {
                            if matches!(
                                self.infer_expr_ty(base, types)
                                    .as_ref()
                                    .map(|t| t.base_ty()),
                                Some(Ty::GpuSlice(_))
                            ) {
                                let slice_name = match &base.kind {
                                    ExprKind::Ident(n) => n.clone(),
                                    ExprKind::FieldRef(f) => format!("@{f}"),
                                    _ => "<gpu_slice>".to_string(),
                                };
                                let idx_vir =
                                    self.lower_expr_internal(index, None, env, types);
                                out.gpu_writes.push(GpuWriteCheck {
                                    slice_name,
                                    index: idx_vir,
                                    guards: guards.to_vec(),
                                    span: lhs.span,
                                });
                            }
                        }
                    };
                    match target {
                        AssignTarget::Expr(lhs) => {
                            if !matches!(lhs.kind, ExprKind::Ident(_) | ExprKind::FieldRef(_)) {
                                self.collect_body_checks(lhs, guards, local_env, local_types, out);
                                record_gpu_write(lhs, guards, local_env, local_types, out);
                            }
                        }
                        AssignTarget::Multi(targets) => {
                            for lhs in targets {
                                if !matches!(lhs.kind, ExprKind::Ident(_) | ExprKind::FieldRef(_)) {
                                    self.collect_body_checks(
                                        lhs,
                                        guards,
                                        local_env,
                                        local_types,
                                        out,
                                    );
                                    record_gpu_write(lhs, guards, local_env, local_types, out);
                                }
                            }
                        }
                        AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                    }
                    let pre_env = local_env.clone();
                    let pre_types = local_types.clone();
                    self.collect_body_checks(value, guards, local_env, local_types, out);
                    let rhs = match &value.kind {
                        ExprKind::OrControl {
                            expr: inner,
                            fallback: OrFallback::Return(_),
                        } => self.lower_or_control_probe(inner, &pre_env, &pre_types).1,
                        _ => self.lower_expr_internal(value, None, &pre_env, &pre_types),
                    };
                    if matches!(op, AssignOp::DivAssign) {
                        if let AssignTarget::Expr(lhs) = target {
                            let cur = self.lower_expr_internal(lhs, None, local_env, local_types);
                            let lhs_ty = self.infer_expr_ty(lhs, local_types);
                            let signed_min = match lhs_ty {
                                Some(t) => Self::signed_min_for_ty(&t),
                                None => Some(i64_min()),
                            };
                            out.divs.push(DivCheck {
                                lhs: cur,
                                rhs: rhs.clone(),
                                signed_min,
                                guards: guards.clone(),
                                span: stmt.span,
                            });
                        }
                    }
                    self.apply_assign_to_env(target, *op, value, rhs, local_env, local_types);
                }
                StmtKind::Return { value, guard } => match guard {
                    None => {
                        if let Some(e) = value {
                            self.collect_body_checks(e, guards, local_env, local_types, out);
                        }
                        always_returns = true;
                        break;
                    }
                    Some(PostfixGuard::If(cond)) => {
                        let pre_env = local_env.clone();
                        let pre_types = local_types.clone();
                        self.collect_body_checks(cond, guards, local_env, local_types, out);
                        let g = self.lower_expr_internal(cond, None, &pre_env, &pre_types);
                        if let Some(e) = value {
                            let mut ret_env = local_env.clone();
                            let mut ret_types = local_types.clone();
                            let ret_saved = guards.len();
                            guards.push(g.clone());
                            self.collect_body_checks(e, guards, &mut ret_env, &mut ret_types, out);
                            guards.truncate(ret_saved);
                        }
                        guards.push(VirExpr::not(g));
                    }
                    Some(PostfixGuard::Unless(cond)) => {
                        let pre_env = local_env.clone();
                        let pre_types = local_types.clone();
                        self.collect_body_checks(cond, guards, local_env, local_types, out);
                        let g = self.lower_expr_internal(cond, None, &pre_env, &pre_types);
                        if let Some(e) = value {
                            let mut ret_env = local_env.clone();
                            let mut ret_types = local_types.clone();
                            let ret_saved = guards.len();
                            guards.push(VirExpr::not(g.clone()));
                            self.collect_body_checks(e, guards, &mut ret_env, &mut ret_types, out);
                            guards.truncate(ret_saved);
                        }
                        guards.push(g);
                    }
                },
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        self.collect_body_checks(c, guards, local_env, local_types, out);
                    }
                }
                StmtKind::While {
                    cond,
                    contracts,
                    body,
                } => {
                    let mut iter_mod = HashSet::new();
                    let mut break_mod = HashSet::new();
                    collect_modified_vars_in_expr_with_muts(
                        cond,
                        Some(&self.mutating_self_fns),
                        &mut iter_mod,
                    );
                    let (_, body_has_break) = collect_backedge_modified_vars_with_muts(
                        body,
                        Some(&self.mutating_self_fns),
                        &self.consts,
                        &mut iter_mod,
                        &mut break_mod,
                    );
                    let (cond_has_break, cond_has_next) = expr_scan_loop_ctrl(cond);
                    let has_break = body_has_break || cond_has_break;

                    let inferred = loop_infer::infer_while_contracts(
                        cond,
                        contracts,
                        body,
                        local_env,
                        local_types,
                        &iter_mod,
                        has_break,
                    );
                    let mut invariants: Vec<&ContractClause> = contracts
                        .iter()
                        .filter(|c| matches!(c.kind, ContractKind::Invariant))
                        .collect();
                    invariants.extend(inferred.invariants.iter());
                    let mut decreases_clauses: Vec<&ContractClause> = contracts
                        .iter()
                        .filter(|c| matches!(c.kind, ContractKind::Decreases))
                        .collect();
                    decreases_clauses.extend(inferred.decreases.iter());

                    if !invariants.is_empty() || !decreases_clauses.is_empty() {

                        // 1. Loop invariant initiation: each invariant must hold on entry
                        for inv in &invariants {
                            let init_goal =
                                self.lower_expr_internal(&inv.expr, None, local_env, local_types);
                            out.extra.push(ExtraCheck {
                                name_suffix: "loop_inv_init".to_string(),
                                kind: ObligationKind::LoopInvariantInit,
                                extra_params: Vec::new(),
                                guards: guards.clone(),
                                goal: init_goal,
                                span: inv.span,
                            });
                        }

                        // 2. Build symbolic loop-head state for inductive step
                        let mut head_env = local_env.clone();
                        let mut head_guards = guards.clone();
                        let mut head_extra_params = Vec::new();
                        let mut sorted_mod: Vec<String> = iter_mod.iter().cloned().collect();
                        sorted_mod.sort();
                        for v in &sorted_mod {
                            let fname = self.fresh_tmp(&format!("while_{v}"));
                            let fresh = VirExpr::Var(fname.clone());
                            if let Some(ty) = local_types.get(v) {
                                let vty = match ty.base_ty() {
                                    Ty::Bool => VirType::Bool,
                                    Ty::Unit => VirType::Unit,
                                    Ty::Struct { name, .. } => VirType::Struct(name.clone()),
                                    _ => VirType::Int,
                                };
                                head_extra_params.push((fname, vty));
                                if let Some(b) = Self::int_bounds_for_ty(ty.base_ty(), &fresh) {
                                    head_guards.push(b);
                                }
                            } else {
                                head_extra_params.push((fname, VirType::Int));
                            }
                            head_env.insert(v.clone(), fresh);
                        }
                        for inv in &invariants {
                            head_guards.push(self.lower_expr_internal(
                                &inv.expr,
                                None,
                                &head_env,
                                local_types,
                            ));
                        }

                        // Check cond under loop invariants (without `cond` itself)
                        let while_saved = guards.len();
                        guards.clear();
                        guards.extend(head_guards.iter().cloned());
                        let mut loop_env = head_env.clone();
                        let mut loop_types = local_types.clone();
                        self.collect_body_checks(cond, guards, &mut loop_env, &mut loop_types, out);
                        let cond_vir = self.lower_expr_internal(cond, None, &head_env, local_types);
                        head_guards.push(cond_vir.clone());
                        guards.push(cond_vir);
                        let _ = self.collect_body_checks_block(
                            body,
                            guards,
                            &mut loop_env,
                            &mut loop_types,
                            out,
                        );
                        guards.truncate(while_saved);

                        // 3. Loop invariant preservation on every non-returning, non-breaking path
                        // (both normal fallthrough AND `next` / `or next` back-edges!)
                        // Apply any mutations occurring in `cond` before entering `body`!
                        let mut after_cond_env = head_env.clone();
                        self.havoc_mut_calls_in_expr(cond, &mut after_cond_env);
                        let mut cond_mod = HashSet::new();
                        collect_modified_vars_in_expr_with_muts(
                            cond,
                            Some(&self.mutating_self_fns),
                            &mut cond_mod,
                        );
                        for v in &cond_mod {
                            after_cond_env.insert(
                                v.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("cond_mut_{v}"))),
                            );
                        }
                        let prev_bool_cps = self.in_bool_obligation_cps.replace(true);
                        let noop_cont = |_: VirExpr,
                                         _: Option<&Expr>,
                                         _: &HashMap<String, VirExpr>,
                                         _: &HashMap<String, Ty>| {
                            VirExpr::Bool(true)
                        };
                        for inv in &invariants {
                            let eval_preserve = |_: VirExpr,
                                                 _: Option<&Expr>,
                                                 back_env: &HashMap<String, VirExpr>,
                                                 back_types: &HashMap<String, Ty>| {
                                self.lower_expr_internal(&inv.expr, None, back_env, back_types)
                            };
                            let lk = LoopKont {
                                on_break: &noop_cont,
                                on_next: &eval_preserve,
                            };
                            let mut goal = self.lower_stmts_cps(
                                body,
                                &after_cond_env,
                                local_types,
                                &VirExpr::Unit,
                                &noop_cont,
                                &eval_preserve,
                                Some(&lk),
                            );
                            if cond_has_next {
                                goal = VirExpr::and(
                                    eval_preserve(
                                        VirExpr::Unit,
                                        None,
                                        &after_cond_env,
                                        local_types,
                                    ),
                                    goal,
                                );
                            }
                            out.extra.push(ExtraCheck {
                                name_suffix: "loop_inv_preserve".to_string(),
                                kind: ObligationKind::LoopInvariantPreserve,
                                extra_params: head_extra_params.clone(),
                                guards: head_guards.clone(),
                                goal,
                                span: inv.span,
                            });
                        }

                        // 4. Loop decreases (termination): 0 <= m_after < m_before on EVERY back-edge
                        // (including `next` / `or next` inside body or cond!)
                        for dec in &decreases_clauses {
                            let m_before =
                                self.lower_expr_internal(&dec.expr, None, &head_env, local_types);
                            let eval_dec = |_: VirExpr,
                                            _: Option<&Expr>,
                                            back_env: &HashMap<String, VirExpr>,
                                            back_types: &HashMap<String, Ty>| {
                                let m_after =
                                    self.lower_expr_internal(&dec.expr, None, back_env, back_types);
                                VirExpr::and(
                                    VirExpr::le(VirExpr::int(0), m_after.clone()),
                                    VirExpr::lt(m_after, m_before.clone()),
                                )
                            };
                            let lk = LoopKont {
                                on_break: &noop_cont,
                                on_next: &eval_dec,
                            };
                            let mut goal = self.lower_stmts_cps(
                                body,
                                &after_cond_env,
                                local_types,
                                &VirExpr::Unit,
                                &noop_cont,
                                &eval_dec,
                                Some(&lk),
                            );
                            if cond_has_next {
                                goal = VirExpr::and(
                                    eval_dec(VirExpr::Unit, None, &after_cond_env, local_types),
                                    goal,
                                );
                            }
                            out.extra.push(ExtraCheck {
                                name_suffix: "loop_decreases".to_string(),
                                kind: ObligationKind::LoopDecreases,
                                extra_params: head_extra_params.clone(),
                                guards: head_guards.clone(),
                                goal,
                                span: dec.span,
                            });
                        }
                        self.in_bool_obligation_cps.set(prev_bool_cps);

                        // 5. Post-loop environment & guards
                        if !has_break {
                            for v in &sorted_mod {
                                let fresh = VirExpr::Var(self.fresh_tmp(&format!("post_while_{v}")));
                                if let Some(ty) = local_types.get(v) {
                                    if let Some(b) = Self::int_bounds_for_ty(ty.base_ty(), &fresh) {
                                        guards.push(b);
                                    }
                                }
                                local_env.insert(v.clone(), fresh);
                            }
                            for inv in &invariants {
                                guards.push(self.lower_expr_internal(
                                    &inv.expr,
                                    None,
                                    local_env,
                                    local_types,
                                ));
                            }
                            let exit_cond =
                                self.lower_expr_internal(cond, None, local_env, local_types);
                            guards.push(VirExpr::not(exit_cond));
                            self.havoc_mut_calls_in_expr(cond, local_env);
                            for v in &cond_mod {
                                local_env.insert(
                                    v.clone(),
                                    VirExpr::Opaque(self.fresh_tmp(&format!("post_cond_{v}"))),
                                );
                            }
                        } else {
                            let mut all_mod = HashSet::new();
                            collect_modified_vars_in_expr_with_muts(
                                cond,
                                Some(&self.mutating_self_fns),
                                &mut all_mod,
                            );
                            collect_modified_vars_in_stmts_with_muts(
                                body,
                                Some(&self.mutating_self_fns),
                                &mut all_mod,
                            );
                            for v in &all_mod {
                                local_env.insert(
                                    v.clone(),
                                    VirExpr::Opaque(self.fresh_tmp(&format!("post_while_{v}"))),
                                );
                            }
                        }
                    } else {
                        // Loop without invariants: soundly havoc all modified variables
                        let mut modified = HashSet::new();
                        collect_modified_vars_in_expr_with_muts(
                            cond,
                            Some(&self.mutating_self_fns),
                            &mut modified,
                        );
                        collect_modified_vars_in_stmts_with_muts(
                            body,
                            Some(&self.mutating_self_fns),
                            &mut modified,
                        );

                        let mut loop_env = local_env.clone();
                        for v in &modified {
                            loop_env.insert(
                                v.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("while_{v}"))),
                            );
                        }
                        let mut loop_types = local_types.clone();
                        let while_saved = guards.len();
                        let pre_cond_env = loop_env.clone();
                        let pre_cond_types = loop_types.clone();
                        self.collect_body_checks(cond, guards, &mut loop_env, &mut loop_types, out);
                        let cond_vir =
                            self.lower_expr_internal(cond, None, &pre_cond_env, &pre_cond_types);
                        guards.push(cond_vir);
                        let _ = self.collect_body_checks_block(
                            body,
                            guards,
                            &mut loop_env,
                            &mut loop_types,
                            out,
                        );
                        guards.truncate(while_saved);

                        for v in &modified {
                            local_env.insert(
                                v.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("post_while_{v}"))),
                            );
                        }
                    }
                }
                StmtKind::For {
                    pattern,
                    iter,
                    body,
                } => {
                    let pre_iter_env = local_env.clone();
                    let pre_iter_types = local_types.clone();
                    self.collect_body_checks(iter, guards, local_env, local_types, out);

                    // Lower range bounds from pre-iter state BEFORE havocing loop variables
                    let range_bounds = match (&pattern, &iter.kind) {
                        (
                            Pattern::Ident(var_name),
                            ExprKind::Range {
                                start,
                                end,
                                inclusive,
                            },
                        ) => {
                            let s = start.as_deref().map(|e| {
                                self.lower_expr_internal(e, None, &pre_iter_env, &pre_iter_types)
                            });
                            let e = end.as_deref().map(|e| {
                                self.lower_expr_internal(e, None, &pre_iter_env, &pre_iter_types)
                            });
                            Some((var_name.clone(), s, e, *inclusive))
                        }
                        _ => None,
                    };

                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr_with_muts(
                        iter,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    collect_modified_vars_in_stmts_with_muts(
                        body,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    let mut pat_vars = Vec::new();
                    collect_pattern_idents(pattern, &mut pat_vars);

                    let mut loop_env = local_env.clone();
                    for v in &modified {
                        loop_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("for_{v}"))),
                        );
                    }
                    for pv in &pat_vars {
                        loop_env.insert(
                            pv.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("forvar_{pv}"))),
                        );
                    }

                    let for_saved = guards.len();
                    if let Some((vname, s, e, inclusive)) = range_bounds {
                        if let Some(vexpr) = loop_env.get(&vname).cloned() {
                            if let Some(sv) = s {
                                guards.push(VirExpr::le(sv, vexpr.clone()));
                            }
                            if let Some(ev) = e {
                                let hi = if inclusive {
                                    VirExpr::le(vexpr, ev)
                                } else {
                                    VirExpr::lt(vexpr, ev)
                                };
                                guards.push(hi);
                            }
                        }
                    }

                    let mut loop_types = local_types.clone();
                    let _ = self.collect_body_checks_block(
                        body,
                        guards,
                        &mut loop_env,
                        &mut loop_types,
                        out,
                    );
                    guards.truncate(for_saved);

                    // Havoc all variables modified inside the loop body for subsequent statements
                    for v in &modified {
                        local_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("post_for_{v}"))),
                        );
                    }
                }
                StmtKind::Defer(body) => {
                    // Defer executes at scope exit, after subsequent statements may have modified vars
                    let mut later_modified = HashSet::new();
                    collect_modified_vars_in_stmts_with_muts(
                        &stmts[idx + 1..],
                        Some(&self.mutating_self_fns),
                        &mut later_modified,
                    );
                    let mut defer_env = local_env.clone();
                    for v in &later_modified {
                        defer_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("defer_in_{v}"))),
                        );
                    }
                    let mut defer_types = local_types.clone();
                    let _ = self.collect_body_checks_block(
                        body,
                        guards,
                        &mut defer_env,
                        &mut defer_types,
                        out,
                    );
                }
                StmtKind::Proof(body) => {
                    let prev_spec = self.in_spec_fn.replace(true);
                    let mut p_env = local_env.clone();
                    let mut p_types = local_types.clone();
                    for p_stmt in body {
                        self.check_proof_lemma_stmt(p_stmt, guards, &p_env, &p_types, out);
                    }
                    let _ = self.collect_body_checks_block(
                        body,
                        guards,
                        &mut p_env,
                        &mut p_types,
                        out,
                    );
                    self.in_spec_fn.set(prev_spec);
                }
            }
        }
        guards.truncate(saved_len);
        always_returns
    }

    pub(super) fn check_proof_lemma_stmt(
        &self,
        stmt: &Stmt,
        guards: &[VirExpr],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        out: &mut CheckCollector,
    ) {
        let StmtKind::Expr(expr) = &stmt.kind else {
            return;
        };
        let ExprKind::Call { callee, args, .. } = &expr.kind else {
            return;
        };
        let is_sum_two_updates = match &callee.kind {
            ExprKind::FieldAccess { base, field, .. } => {
                field == "lemma_sum_two_updates"
                    && matches!(&base.kind, ExprKind::Ident(s) if s == "Seq")
            }
            ExprKind::Path { base, member } => {
                member == "lemma_sum_two_updates"
                    && matches!(&base.kind, ExprKind::Ident(s) if s == "Seq")
            }
            _ => false,
        };
        if !is_sum_two_updates || args.len() != 5 {
            return;
        }

        // Unwrap `.view` on the sequence argument
        let seq_ast = match &args[0].value.kind {
            ExprKind::FieldAccess { base, field, .. } if field == "view" => base.as_ref(),
            _ => &args[0].value,
        };
        let raw_arr = self.lower_expr_internal(seq_ast, None, env, var_types);
        let arr_vir = simplify_field_projections(&raw_arr);
        let len_vir = simplify_field_projections(&self.array_len_expr(
            seq_ast,
            &arr_vir,
            env,
            var_types,
        ));
        let i_v = self.lower_expr_internal(&args[1].value, None, env, var_types);
        let di_v = self.lower_expr_internal(&args[2].value, None, env, var_types);
        let j_v = self.lower_expr_internal(&args[3].value, None, env, var_types);
        let dj_v = self.lower_expr_internal(&args[4].value, None, env, var_types);

        // Preconditions: 0 <= i < len && 0 <= j < len && i != j
        let mut goal = VirExpr::and(
            VirExpr::and(
                VirExpr::le(VirExpr::int(0), i_v.clone()),
                VirExpr::lt(i_v.clone(), len_vir.clone()),
            ),
            VirExpr::and(
                VirExpr::and(
                    VirExpr::le(VirExpr::int(0), j_v.clone()),
                    VirExpr::lt(j_v.clone(), len_vir),
                ),
                VirExpr::ne(i_v.clone(), j_v.clone()),
            ),
        );

        // Relate two explicit stores s' = store(store(s0, idx1, e1), idx2, e2) to (i, di) and (j, dj)
        if let VirExpr::Store {
            array: inner1,
            index: idx2,
            value: e2,
        } = &arr_vir
        {
            if let VirExpr::Store {
                array: s0,
                index: idx1,
                value: e1,
            } = inner1.as_ref()
            {
                let field_opt = match (e1.as_ref(), e2.as_ref()) {
                    (
                        VirExpr::StructUpdate { updates: u1, .. },
                        VirExpr::StructUpdate { updates: u2, .. },
                    ) if u1.len() == 1 && u2.len() == 1 && u1[0].0 == u2[0].0 => {
                        Some(u1[0].0.clone())
                    }
                    _ => None,
                };
                let proj = |e: &VirExpr| -> VirExpr {
                    match &field_opt {
                        Some(f) => VirExpr::Field {
                            base: Box::new(e.clone()),
                            field: f.clone(),
                        },
                        None => e.clone(),
                    }
                };
                let d1 = VirExpr::sub(
                    proj(e1),
                    proj(&VirExpr::select((**s0).clone(), (**idx1).clone())),
                );
                let d2 = VirExpr::sub(
                    proj(e2),
                    proj(&VirExpr::select((**s0).clone(), (**idx2).clone())),
                );
                let order_ij = VirExpr::and(
                    VirExpr::and(
                        VirExpr::eq((**idx1).clone(), i_v.clone()),
                        VirExpr::eq((**idx2).clone(), j_v.clone()),
                    ),
                    VirExpr::and(
                        VirExpr::eq(d1.clone(), di_v.clone()),
                        VirExpr::eq(d2.clone(), dj_v.clone()),
                    ),
                );
                let order_ji = VirExpr::and(
                    VirExpr::and(
                        VirExpr::eq((**idx1).clone(), j_v),
                        VirExpr::eq((**idx2).clone(), i_v),
                    ),
                    VirExpr::and(VirExpr::eq(d1, dj_v), VirExpr::eq(d2, di_v)),
                );
                goal = VirExpr::and(goal, VirExpr::or(order_ij, order_ji));
            } else {
                // Only one store present; the unmatched index must have zero delta
                let field_opt = match e2.as_ref() {
                    VirExpr::StructUpdate { updates: u, .. } if u.len() == 1 => {
                        Some(u[0].0.clone())
                    }
                    _ => None,
                };
                let proj = |e: &VirExpr| -> VirExpr {
                    match &field_opt {
                        Some(f) => VirExpr::Field {
                            base: Box::new(e.clone()),
                            field: f.clone(),
                        },
                        None => e.clone(),
                    }
                };
                let d_actual = VirExpr::sub(
                    proj(e2),
                    proj(&VirExpr::select((**inner1).clone(), (**idx2).clone())),
                );
                let match_i = VirExpr::and(
                    VirExpr::eq((**idx2).clone(), i_v),
                    VirExpr::and(
                        VirExpr::eq(d_actual.clone(), di_v.clone()),
                        VirExpr::eq(dj_v.clone(), VirExpr::int(0)),
                    ),
                );
                let match_j = VirExpr::and(
                    VirExpr::eq((**idx2).clone(), j_v),
                    VirExpr::and(
                        VirExpr::eq(d_actual, dj_v),
                        VirExpr::eq(di_v, VirExpr::int(0)),
                    ),
                );
                goal = VirExpr::and(goal, VirExpr::or(match_i, match_j));
            }
        } else {
            // No stores applied to the sequence: both deltas must be 0
            goal = VirExpr::and(
                goal,
                VirExpr::and(
                    VirExpr::eq(di_v, VirExpr::int(0)),
                    VirExpr::eq(dj_v, VirExpr::int(0)),
                ),
            );
        }

        out.extra.push(ExtraCheck {
            name_suffix: "proof_lemma".to_string(),
            kind: ObligationKind::ProofLemma {
                lemma: "Seq.lemma_sum_two_updates".to_string(),
            },
            extra_params: Vec::new(),
            guards: guards.to_vec(),
            goal,
            span: stmt.span,
        });
    }

}
