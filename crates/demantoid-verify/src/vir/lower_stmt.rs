use super::*;

impl<'a> VirLowerer<'a> {
    pub(super) fn lower_fn_body_cps(
        &self,
        body: &FnBody,
        init_env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        on_return: &CpsCont<'_>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        match body {
            FnBody::Expr(e) => {
                let single = [Stmt {
                    attrs: Vec::new(),
                    kind: StmtKind::Expr(e.clone()),
                    span: e.span,
                }];
                self.lower_stmts_cps(
                    &single,
                    init_env,
                    var_types,
                    &VirExpr::Unit,
                    on_return,
                    on_fallthrough,
                    None,
                )
            }
            FnBody::Block(stmts) => self.lower_stmts_cps(
                stmts,
                init_env,
                var_types,
                &VirExpr::Unit,
                on_return,
                on_fallthrough,
                None,
            ),
        }
    }

    pub(super) fn wrap_inv_guards(pre_invs: Vec<VirExpr>, post_invs: Vec<VirExpr>, cont: VirExpr) -> VirExpr {
        let cont = match post_invs.into_iter().reduce(VirExpr::and) {
            Some(post) => VirExpr::implies(post, cont),
            None => cont,
        };
        match pre_invs.into_iter().reduce(VirExpr::and) {
            Some(pre) => VirExpr::and(pre, cont),
            None => cont,
        }
    }

    pub(super) fn bind_ssa<F>(
        &self,
        name: &str,
        val: VirExpr,
        env: &HashMap<String, VirExpr>,
        cont: F,
    ) -> VirExpr
    where
        F: FnOnce(&HashMap<String, VirExpr>) -> VirExpr,
    {
        let mut next_env = env.clone();
        if is_cheap_vir(&val) || is_struct_vir(&val) {
            next_env.insert(name.to_string(), val);
            cont(&next_env)
        } else {
            let ssa = self.fresh_tmp("let");
            next_env.insert(name.to_string(), VirExpr::Var(ssa.clone()));
            let body = cont(&next_env);
            VirExpr::Let {
                name: ssa,
                val: Box::new(val),
                body: Box::new(body),
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn lower_stmts_cps(
        &self,
        stmts: &[Stmt],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        on_fallthrough: &CpsCont<'_>,
        loop_kont: Option<&LoopKont<'_>>,
    ) -> VirExpr {
        let Some((first, rest)) = stmts.split_first() else {
            return on_fallthrough(default_val.clone(), None, env, var_types);
        };
        let is_last = rest.is_empty();
        match &first.kind {
            StmtKind::TypedLet { name, ty, value } => {
                let mut next_types = var_types.clone();
                if let Some(t) = self
                    .resolve_type_expr_to_ty(ty)
                    .or_else(|| self.infer_expr_ty(value, var_types))
                {
                    next_types.insert(name.clone(), t);
                }
                self.lower_value_then(
                    value,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    &|val, _, after_env, _| {
                        self.bind_ssa(name, val, after_env, |bound_env| {
                            self.lower_stmts_cps(
                                rest,
                                bound_env,
                                &next_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            )
                        })
                    },
                )
            }
            StmtKind::Assign { target, op, value } => {
                let mut next_types = var_types.clone();
                if let AssignTarget::Expr(Expr {
                    kind: ExprKind::Ident(name),
                    ..
                }) = target
                {
                    if !next_types.contains_key(name) {
                        if let Some(t) = self.infer_expr_ty(value, var_types) {
                            next_types.insert(name.clone(), t);
                        }
                    }
                }
                self.lower_value_then(
                    value,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    &|rhs, _, after_env, _| {
                        self.apply_assign_cps(
                            target,
                            *op,
                            value,
                            rhs,
                            after_env,
                            &next_types,
                            rest,
                            default_val,
                            on_return,
                            on_fallthrough,
                            loop_kont,
                        )
                    },
                )
            }
            StmtKind::Return { value, guard } => {
                let emit_ret = |ret_env: &HashMap<String, VirExpr>| match value {
                    Some(e) => self.lower_value_then(
                        e,
                        ret_env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|v, ast_opt, e2, t2| on_return(v, ast_opt, e2, t2),
                    ),
                    None => on_return(default_val.clone(), None, ret_env, var_types),
                };
                match guard {
                    None => emit_ret(env),
                    Some(PostfixGuard::If(cond)) => self.lower_value_then(
                        cond,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|c, _, post_cond_env, _| {
                            let then_v = emit_ret(post_cond_env);
                            let else_v = self.lower_stmts_cps(
                                rest,
                                post_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            );
                            VirExpr::ite(c, then_v, else_v)
                        },
                    ),
                    Some(PostfixGuard::Unless(cond)) => self.lower_value_then(
                        cond,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|c, _, post_cond_env, _| {
                            let then_v = emit_ret(post_cond_env);
                            let else_v = self.lower_stmts_cps(
                                rest,
                                post_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            );
                            VirExpr::ite(VirExpr::not(c), then_v, else_v)
                        },
                    ),
                }
            }
            StmtKind::Expr(e) => {
                if is_last {
                    self.lower_value_then(
                        e,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        on_fallthrough,
                    )
                } else {
                    self.lower_stmt_expr_nonlast(
                        e,
                        rest,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    )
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
                let (cond_has_break, _) = expr_scan_loop_ctrl(cond);
                let has_break = body_has_break || cond_has_break;

                let inferred = loop_infer::infer_while_contracts(
                    cond,
                    contracts,
                    body,
                    env,
                    var_types,
                    &iter_mod,
                    has_break,
                );
                let mut invariants: Vec<&Expr> = contracts
                    .iter()
                    .filter(|c| matches!(c.kind, ContractKind::Invariant))
                    .map(|c| &c.expr)
                    .collect();
                invariants.extend(inferred.invariants.iter().map(|c| &c.expr));

                if !invariants.is_empty() {

                    // Build normal-exit environment and post-loop assumptions
                    let (exit_env, exit_hyps) = if !has_break {
                        let mut e_env = env.clone();
                        let mut hyps = Vec::new();
                        let mut sorted_mod: Vec<String> = iter_mod.iter().cloned().collect();
                        sorted_mod.sort();
                        for v in &sorted_mod {
                            let fresh = VirExpr::Var(self.fresh_tmp(&format!("exit_{v}")));
                            if let Some(ty) = var_types.get(v) {
                                if let Some(b) = Self::int_bounds_for_ty(ty.base_ty(), &fresh) {
                                    hyps.push(b);
                                }
                            }
                            e_env.insert(v.clone(), fresh);
                        }
                        for inv in &invariants {
                            hyps.push(self.lower_expr_internal(inv, None, &e_env, var_types));
                        }
                        let cond_exit = self.lower_expr_internal(cond, None, &e_env, var_types);
                        hyps.push(VirExpr::not(cond_exit));
                        self.havoc_mut_calls_in_expr(cond, &mut e_env);
                        (e_env, hyps)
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
                        let mut e_env = env.clone();
                        for v in &all_mod {
                            e_env.insert(
                                v.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))),
                            );
                        }
                        (e_env, Vec::new())
                    };

                    let cont = self.lower_stmts_cps(
                        rest,
                        &exit_env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    );
                    let normal_exit = match exit_hyps.into_iter().reduce(VirExpr::and) {
                        Some(h) => VirExpr::implies(h, cont),
                        None => cont,
                    };

                    if stmts_can_return(body) || expr_can_return(cond) {
                        let mut head_env = env.clone();
                        let mut head_hyps = Vec::new();
                        let mut sorted_mod: Vec<String> = iter_mod.iter().cloned().collect();
                        sorted_mod.sort();
                        for v in &sorted_mod {
                            let fresh = VirExpr::Var(self.fresh_tmp(&format!("iter_{v}")));
                            if let Some(ty) = var_types.get(v) {
                                if let Some(b) = Self::int_bounds_for_ty(ty.base_ty(), &fresh) {
                                    head_hyps.push(b);
                                }
                            }
                            head_env.insert(v.clone(), fresh);
                        }
                        for inv in &invariants {
                            head_hyps.push(self.lower_expr_internal(inv, None, &head_env, var_types));
                        }
                        let noop_cont = |_: VirExpr,
                                         _: Option<&Expr>,
                                         _: &HashMap<String, VirExpr>,
                                         _: &HashMap<String, Ty>| {
                            VirExpr::Bool(true)
                        };
                        let inner_lk = LoopKont {
                            on_break: &noop_cont,
                            on_next: &noop_cont,
                        };
                        let cond_and_body = if expr_can_return(cond) {
                            self.lower_value_then(
                                cond,
                                &head_env,
                                var_types,
                                default_val,
                                on_return,
                                Some(&inner_lk),
                                &|c_val, _, after_cond_env, after_cond_types| {
                                    let body_ret_goal = self.lower_stmts_cps(
                                        body,
                                        after_cond_env,
                                        after_cond_types,
                                        default_val,
                                        on_return,
                                        &noop_cont,
                                        Some(&inner_lk),
                                    );
                                    VirExpr::implies(c_val, body_ret_goal)
                                },
                            )
                        } else {
                            let cond_head =
                                self.lower_expr_internal(cond, None, &head_env, var_types);
                            let mut after_cond_env = head_env.clone();
                            self.havoc_mut_calls_in_expr(cond, &mut after_cond_env);
                            let body_ret_goal = self.lower_stmts_cps(
                                body,
                                &after_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                &noop_cont,
                                Some(&inner_lk),
                            );
                            VirExpr::implies(cond_head, body_ret_goal)
                        };
                        let early_ret = match head_hyps.into_iter().reduce(VirExpr::and) {
                            Some(h) => VirExpr::implies(h, cond_and_body),
                            None => cond_and_body,
                        };
                        VirExpr::and(early_ret, normal_exit)
                    } else {
                        normal_exit
                    }
                } else {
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
                    let mut next_env = env.clone();
                    for v in &modified {
                        next_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))),
                        );
                    }
                    let cont = self.lower_stmts_cps(
                        rest,
                        &next_env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    );
                    if stmts_can_return(body) || expr_can_return(cond) {
                        let ret_val = VirExpr::Opaque(self.fresh_tmp("loop_ret"));
                        VirExpr::ite(
                            self.opaque_bool("while_ret"),
                            on_return(ret_val, None, &next_env, var_types),
                            cont,
                        )
                    } else {
                        cont
                    }
                }
            }
            StmtKind::For { iter, body, .. } => {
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
                let mut next_env = env.clone();
                for v in &modified {
                    next_env.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))));
                }
                let cont = self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                    loop_kont,
                );
                if stmts_can_return(body) || expr_can_return(iter) {
                    let ret_val = VirExpr::Opaque(self.fresh_tmp("for_ret"));
                    VirExpr::ite(
                        self.opaque_bool("for_ret"),
                        on_return(ret_val, None, &next_env, var_types),
                        cont,
                    )
                } else {
                    cont
                }
            }
            StmtKind::Defer(body) => {
                let mut modified = HashSet::new();
                collect_modified_vars_in_stmts_with_muts(
                    body,
                    Some(&self.mutating_self_fns),
                    &mut modified,
                );
                if modified.is_empty() {
                    self.lower_stmts_cps(
                        rest,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    )
                } else {
                    let wrapped_ret = |val: VirExpr,
                                       ast_opt: Option<&Expr>,
                                       post_env: &HashMap<String, VirExpr>,
                                       post_types: &HashMap<String, Ty>| {
                        let mut e2 = post_env.clone();
                        for v in &modified {
                            e2.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("defer_{v}"))));
                        }
                        on_return(val, ast_opt, &e2, post_types)
                    };
                    let wrapped_fall = |val: VirExpr,
                                        ast_opt: Option<&Expr>,
                                        post_env: &HashMap<String, VirExpr>,
                                        post_types: &HashMap<String, Ty>| {
                        let mut e2 = post_env.clone();
                        for v in &modified {
                            e2.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("defer_{v}"))));
                        }
                        on_fallthrough(val, ast_opt, &e2, post_types)
                    };
                    if let Some(lk) = loop_kont {
                        let wrapped_brk = |val: VirExpr,
                                           ast_opt: Option<&Expr>,
                                           post_env: &HashMap<String, VirExpr>,
                                           post_types: &HashMap<String, Ty>| {
                            let mut e2 = post_env.clone();
                            for v in &modified {
                                e2.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("defer_{v}"))));
                            }
                            (lk.on_break)(val, ast_opt, &e2, post_types)
                        };
                        let wrapped_nxt = |val: VirExpr,
                                           ast_opt: Option<&Expr>,
                                           post_env: &HashMap<String, VirExpr>,
                                           post_types: &HashMap<String, Ty>| {
                            let mut e2 = post_env.clone();
                            for v in &modified {
                                e2.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("defer_{v}"))));
                            }
                            (lk.on_next)(val, ast_opt, &e2, post_types)
                        };
                        let wrapped_lk = LoopKont {
                            on_break: &wrapped_brk,
                            on_next: &wrapped_nxt,
                        };
                        self.lower_stmts_cps(
                            rest,
                            env,
                            var_types,
                            default_val,
                            &wrapped_ret,
                            &wrapped_fall,
                            Some(&wrapped_lk),
                        )
                    } else {
                        self.lower_stmts_cps(
                            rest,
                            env,
                            var_types,
                            default_val,
                            &wrapped_ret,
                            &wrapped_fall,
                            None,
                        )
                    }
                }
            }
            StmtKind::Break { guard } => {
                let brk_cont = loop_kont.map(|lk| lk.on_break).unwrap_or(on_fallthrough);
                match guard {
                    None => brk_cont(default_val.clone(), None, env, var_types),
                    Some(PostfixGuard::If(cond)) => self.lower_value_then(
                        cond,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|c, _, post_cond_env, _| {
                            let brk = brk_cont(default_val.clone(), None, post_cond_env, var_types);
                            let cont = self.lower_stmts_cps(
                                rest,
                                post_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            );
                            VirExpr::ite(c, brk, cont)
                        },
                    ),
                    Some(PostfixGuard::Unless(cond)) => self.lower_value_then(
                        cond,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|c, _, post_cond_env, _| {
                            let brk = brk_cont(default_val.clone(), None, post_cond_env, var_types);
                            let cont = self.lower_stmts_cps(
                                rest,
                                post_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            );
                            VirExpr::ite(VirExpr::not(c), brk, cont)
                        },
                    ),
                }
            }
            StmtKind::Next { guard } => {
                let nxt_cont = loop_kont.map(|lk| lk.on_next).unwrap_or(on_fallthrough);
                match guard {
                    None => nxt_cont(default_val.clone(), None, env, var_types),
                    Some(PostfixGuard::If(cond)) => self.lower_value_then(
                        cond,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|c, _, post_cond_env, _| {
                            let nxt = nxt_cont(default_val.clone(), None, post_cond_env, var_types);
                            let cont = self.lower_stmts_cps(
                                rest,
                                post_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            );
                            VirExpr::ite(c, nxt, cont)
                        },
                    ),
                    Some(PostfixGuard::Unless(cond)) => self.lower_value_then(
                        cond,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|c, _, post_cond_env, _| {
                            let nxt = nxt_cont(default_val.clone(), None, post_cond_env, var_types);
                            let cont = self.lower_stmts_cps(
                                rest,
                                post_cond_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            );
                            VirExpr::ite(VirExpr::not(c), nxt, cont)
                        },
                    ),
                }
            }
            StmtKind::Proof(_) => self.lower_stmts_cps(
                rest,
                env,
                var_types,
                default_val,
                on_return,
                on_fallthrough,
                loop_kont,
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn lower_stmt_expr_nonlast(
        &self,
        e: &Expr,
        rest: &[Stmt],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        on_fallthrough: &CpsCont<'_>,
        loop_kont: Option<&LoopKont<'_>>,
    ) -> VirExpr {
        match &e.kind {
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let any_ret = if_cond_can_return(cond)
                    || stmts_can_return(then_branch)
                    || elsifs
                        .iter()
                        .any(|(c, b)| if_cond_can_return(c) || stmts_can_return(b))
                    || else_branch
                        .as_deref()
                        .map(stmts_can_return)
                        .unwrap_or(false);
                let any_loop_ctrl = loop_kont.is_some()
                    && (if_cond_can_loop_ctrl(cond)
                        || stmts_can_loop_ctrl(then_branch)
                        || elsifs
                            .iter()
                            .any(|(c, b)| if_cond_can_loop_ctrl(c) || stmts_can_loop_ctrl(b))
                        || else_branch
                            .as_deref()
                            .map(stmts_can_loop_ctrl)
                            .unwrap_or(false));

                if !any_ret && !any_loop_ctrl {
                    // Merge modified variables across branches with Ite so `rest` is lowered ONCE!
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_if_with_muts(
                        cond,
                        then_branch,
                        elsifs,
                        else_branch.as_deref(),
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    if modified.is_empty() {
                        return self.lower_stmts_cps(
                            rest,
                            env,
                            var_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                            loop_kont,
                        );
                    }
                    let merged = self.merge_if_envs(
                        cond,
                        then_branch,
                        elsifs,
                        else_branch.as_deref(),
                        env,
                        var_types,
                        &modified,
                    );
                    return self.bind_merged_vars(
                        &modified,
                        &merged,
                        env,
                        &|next_env| {
                            self.lower_stmts_cps(
                                rest,
                                next_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            )
                        },
                    );
                }

                // Some branch may return, break, or next: use CPS so control-flow exits jump directly
                // while falling-through branches proceed to `rest`.
                self.lower_if_cps(
                    cond,
                    then_branch,
                    elsifs,
                    else_branch.as_deref(),
                    env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    &|_, _, after_env, after_types| {
                        self.lower_stmts_cps(
                            rest,
                            after_env,
                            after_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                            loop_kont,
                        )
                    },
                )
            }
            ExprKind::Match { scrutinee, arms } => {
                let any_ret = expr_can_return(scrutinee)
                    || arms.iter().any(|arm| stmts_can_return(&arm.body));
                let any_loop_ctrl = loop_kont.is_some()
                    && (expr_can_loop_ctrl(scrutinee)
                        || arms.iter().any(|arm| stmts_can_loop_ctrl(&arm.body)));
                if !any_ret && !any_loop_ctrl {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr_with_muts(
                        scrutinee,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    for arm in arms {
                        collect_modified_vars_in_stmts_with_muts(
                            &arm.body,
                            Some(&self.mutating_self_fns),
                            &mut modified,
                        );
                    }
                    if modified.is_empty() {
                        return self.lower_stmts_cps(
                            rest,
                            env,
                            var_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                            loop_kont,
                        );
                    }
                }
                self.lower_match_cps(
                    scrutinee,
                    arms,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    &|_, _, after_env, after_types| {
                        self.lower_stmts_cps(
                            rest,
                            after_env,
                            after_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                            loop_kont,
                        )
                    },
                )
            }
            ExprKind::OrControl { .. } => self.lower_value_then(
                e,
                env,
                var_types,
                default_val,
                on_return,
                loop_kont,
                &|_, _, after_env, after_types| {
                    self.lower_stmts_cps(
                        rest,
                        after_env,
                        after_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    )
                },
            ),
            _ => {
                let (next_env, pre_invs, post_invs) =
                    self.havoc_mut_calls_with_invs(e, env, var_types);
                let mut cont = self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                    loop_kont,
                );
                if expr_can_return(e) {
                    cont = VirExpr::ite(
                        self.opaque_bool("expr_ret"),
                        on_return(
                            VirExpr::Opaque(self.fresh_tmp("expr_ret_val")),
                            None,
                            &next_env,
                            var_types,
                        ),
                        cont,
                    );
                }
                if let Some(lk) = loop_kont {
                    let (e_brk, e_nxt) = expr_scan_loop_ctrl(e);
                    if e_brk {
                        cont = VirExpr::ite(
                            self.opaque_bool("expr_brk"),
                            (lk.on_break)(default_val.clone(), None, &next_env, var_types),
                            cont,
                        );
                    }
                    if e_nxt {
                        cont = VirExpr::ite(
                            self.opaque_bool("expr_nxt"),
                            (lk.on_next)(default_val.clone(), None, &next_env, var_types),
                            cont,
                        );
                    }
                }
                Self::wrap_inv_guards(pre_invs, post_invs, cont)
            }
        }
    }

    pub(super) fn bind_merged_vars(
        &self,
        vars: &HashSet<String>,
        merged: &HashMap<String, VirExpr>,
        base_env: &HashMap<String, VirExpr>,
        cont: &EnvCont<'_>,
    ) -> VirExpr {
        let mut names: Vec<String> = vars.iter().cloned().collect();
        names.sort();
        self.bind_merged_vars_rec(&names, merged, base_env, cont)
    }

    pub(super) fn bind_merged_vars_rec(
        &self,
        names: &[String],
        merged: &HashMap<String, VirExpr>,
        env: &HashMap<String, VirExpr>,
        cont: &EnvCont<'_>,
    ) -> VirExpr {
        let Some((first, rest)) = names.split_first() else {
            return cont(env);
        };
        if let Some(val) = merged.get(first) {
            self.bind_ssa(first, val.clone(), env, |next_env| {
                self.bind_merged_vars_rec(rest, merged, next_env, cont)
            })
        } else {
            self.bind_merged_vars_rec(rest, merged, env, cont)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn merge_if_envs(
        &self,
        cond: &IfCond,
        then_branch: &[Stmt],
        elsifs: &[(IfCond, Vec<Stmt>)],
        else_branch: Option<&[Stmt]>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        modified: &HashSet<String>,
    ) -> HashMap<String, VirExpr> {
        let (c_v, then_init_env) = self.lower_if_cond_env(cond, env, var_types);
        let mut else_init_env = env.clone();
        match cond {
            IfCond::Expr(e) => self.havoc_mut_calls_in_expr(e, &mut else_init_env),
            IfCond::Binding { value, .. } => {
                self.havoc_mut_calls_in_expr(value, &mut else_init_env);
            }
        }
        let then_env = self.eval_nonreturning_block_env(then_branch, &then_init_env, var_types);
        let else_env = if let Some(((next_cond, next_then), rest)) = elsifs.split_first() {
            self.merge_if_envs(
                next_cond,
                next_then,
                rest,
                else_branch,
                &else_init_env,
                var_types,
                modified,
            )
        } else if let Some(eb) = else_branch {
            self.eval_nonreturning_block_env(eb, &else_init_env, var_types)
        } else {
            else_init_env
        };

        let mut out = env.clone();
        for name in modified {
            if !env.contains_key(name)
                && !(then_env.contains_key(name) && else_env.contains_key(name))
            {
                continue;
            }
            let tv = then_env
                .get(name)
                .cloned()
                .unwrap_or_else(|| VirExpr::Var(name.clone()));
            let ev = else_env
                .get(name)
                .cloned()
                .unwrap_or_else(|| VirExpr::Var(name.clone()));
            if tv == ev {
                out.insert(name.clone(), tv);
            } else {
                out.insert(name.clone(), VirExpr::ite(c_v.clone(), tv, ev));
            }
        }
        out
    }

    pub(super) fn eval_nonreturning_block_env(
        &self,
        stmts: &[Stmt],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> HashMap<String, VirExpr> {
        let mut cur_env = env.clone();
        let mut cur_types = var_types.clone();
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::TypedLet { name, ty, value } => {
                    let v = self.lower_expr_internal(value, None, &cur_env, &cur_types);
                    self.havoc_mut_calls_in_expr(value, &mut cur_env);
                    if let Some(t) = self
                        .resolve_type_expr_to_ty(ty)
                        .or_else(|| self.infer_expr_ty(value, &cur_types))
                    {
                        cur_types.insert(name.clone(), t);
                    }
                    cur_env.insert(name.clone(), v);
                }
                StmtKind::Assign { target, op, value } => {
                    let rhs = self.lower_expr_internal(value, None, &cur_env, &cur_types);
                    self.havoc_mut_calls_in_expr(value, &mut cur_env);
                    self.apply_assign_to_env(target, *op, value, rhs, &mut cur_env, &mut cur_types);
                }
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
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_if_with_muts(
                        cond,
                        then_branch,
                        elsifs,
                        else_branch.as_deref(),
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    if !modified.is_empty() {
                        cur_env = self.merge_if_envs(
                            cond,
                            then_branch,
                            elsifs,
                            else_branch.as_deref(),
                            &cur_env,
                            &cur_types,
                            &modified,
                        );
                    }
                }
                StmtKind::While { cond, body, .. } => {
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
                    for v in modified {
                        cur_env.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))));
                    }
                }
                StmtKind::For { iter, body, .. } => {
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
                    for v in modified {
                        cur_env.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("loop_{v}"))));
                    }
                }
                StmtKind::Expr(e) => {
                    self.havoc_mut_calls_in_expr(e, &mut cur_env);
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_expr_with_muts(
                        e,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    for v in modified {
                        cur_env.insert(v.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("mut_{v}"))));
                    }
                }
                StmtKind::Defer(body) => {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_stmts_with_muts(
                        body,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    for v in modified {
                        cur_env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("defer_{v}"))),
                        );
                    }
                }
                _ => {}
            }
        }
        cur_env
    }

    pub(super) fn lower_if_cond_env(
        &self,
        cond: &IfCond,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> (VirExpr, HashMap<String, VirExpr>) {
        match cond {
            IfCond::Expr(e) => {
                let c_v = self.lower_expr_internal(e, None, env, var_types);
                let mut then_env = env.clone();
                self.havoc_mut_calls_in_expr(e, &mut then_env);
                (c_v, then_env)
            }
            IfCond::Binding { pattern, value } => {
                let mut then_env = env.clone();
                self.havoc_mut_calls_in_expr(value, &mut then_env);
                let mut bound = Vec::new();
                collect_pattern_idents(pattern, &mut bound);
                for name in bound {
                    then_env.insert(name.clone(), VirExpr::Opaque(self.fresh_tmp(&format!("bind_{name}"))));
                }
                (self.opaque_bool("if_bind"), then_env)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn lower_value_then(
        &self,
        expr: &Expr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        loop_kont: Option<&LoopKont<'_>>,
        on_val: &CpsCont<'_>,
    ) -> VirExpr {
        match &expr.kind {
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => self.lower_if_cps(
                cond,
                then_branch,
                elsifs,
                else_branch.as_deref(),
                env,
                var_types,
                default_val,
                on_return,
                loop_kont,
                on_val,
            ),
            ExprKind::Match { scrutinee, arms } => self.lower_match_cps(
                scrutinee,
                arms,
                env,
                var_types,
                default_val,
                on_return,
                loop_kont,
                on_val,
            ),
            ExprKind::OrControl {
                expr: inner,
                fallback,
            } => {
                let (ok_cond, ok_val) = self.lower_or_control_probe(inner, env, var_types);
                let mut after_env = env.clone();
                self.havoc_mut_calls_in_expr(inner, &mut after_env);
                let then_v = on_val(ok_val, None, &after_env, var_types);
                let else_v = match fallback {
                    OrFallback::Return(opt_e) => match opt_e {
                        Some(re) => self.lower_value_then(
                            re,
                            &after_env,
                            var_types,
                            default_val,
                            on_return,
                            loop_kont,
                            &|v, ast_opt, e2, t2| on_return(v, ast_opt, e2, t2),
                        ),
                        None => on_return(default_val.clone(), None, &after_env, var_types),
                    },
                    OrFallback::Expr(fe) => self.lower_value_then(
                        fe,
                        &after_env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        on_val,
                    ),
                    OrFallback::Block(stmts) => self.lower_stmts_cps(
                        stmts,
                        &after_env,
                        var_types,
                        default_val,
                        on_return,
                        on_val,
                        loop_kont,
                    ),
                    OrFallback::Break => {
                        if let Some(lk) = loop_kont {
                            (lk.on_break)(default_val.clone(), None, &after_env, var_types)
                        } else {
                            on_val(
                                VirExpr::Opaque(self.fresh_tmp("or_brk")),
                                None,
                                &after_env,
                                var_types,
                            )
                        }
                    }
                    OrFallback::Next => {
                        if let Some(lk) = loop_kont {
                            (lk.on_next)(default_val.clone(), None, &after_env, var_types)
                        } else {
                            on_val(
                                VirExpr::Opaque(self.fresh_tmp("or_nxt")),
                                None,
                                &after_env,
                                var_types,
                            )
                        }
                    }
                };
                VirExpr::ite(ok_cond, then_v, else_v)
            }
            _ => {
                let v = self.lower_expr_internal(expr, None, env, var_types);
                let (next_env, pre_invs, post_invs) =
                    self.havoc_mut_calls_with_invs(expr, env, var_types);
                let mut res = on_val(v, Some(expr), &next_env, var_types);
                if expr_can_return(expr) {
                    res = VirExpr::ite(
                        self.opaque_bool("sub_ret"),
                        on_return(
                            VirExpr::Opaque(self.fresh_tmp("sub_ret_val")),
                            None,
                            &next_env,
                            var_types,
                        ),
                        res,
                    );
                }
                if let Some(lk) = loop_kont {
                    let (e_brk, e_nxt) = expr_scan_loop_ctrl(expr);
                    if e_brk {
                        res = VirExpr::ite(
                            self.opaque_bool("sub_brk"),
                            (lk.on_break)(default_val.clone(), None, &next_env, var_types),
                            res,
                        );
                    }
                    if e_nxt {
                        res = VirExpr::ite(
                            self.opaque_bool("sub_nxt"),
                            (lk.on_next)(default_val.clone(), None, &next_env, var_types),
                            res,
                        );
                    }
                }
                Self::wrap_inv_guards(pre_invs, post_invs, res)
            }
        }
    }

    pub(super) fn lower_or_control_probe(
        &self,
        inner: &Expr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> (VirExpr, VirExpr) {
        // Model `a.checked_add(b)` / `a.checked_sub(b)` on unsigned integers accurately!
        if let ExprKind::Call { callee, args, .. } = &inner.kind {
            if args.len() == 1 {
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if let Some(bty) = self.infer_expr_ty(base, var_types) {
                        let a = self.lower_expr_internal(base, None, env, var_types);
                        let b = self.lower_expr_internal(&args[0].value, None, env, var_types);
                        if field == "checked_add" {
                            if let Some((lo, hi)) = int_min_max_for_ty(bty.base_ty()) {
                                let sum = VirExpr::add(a, b);
                                let ok = VirExpr::and(
                                    VirExpr::le(VirExpr::Int(lo), sum.clone()),
                                    VirExpr::le(sum.clone(), VirExpr::Int(hi)),
                                );
                                return (ok, sum);
                            }
                        } else if field == "checked_sub" {
                            if let Some((lo, hi)) = int_min_max_for_ty(bty.base_ty()) {
                                let diff = VirExpr::sub(a, b);
                                let ok = VirExpr::and(
                                    VirExpr::le(VirExpr::Int(lo), diff.clone()),
                                    VirExpr::le(diff.clone(), VirExpr::Int(hi)),
                                );
                                return (ok, diff);
                            }
                        }
                    }
                }
            }
        }
        (
            self.opaque_bool("or_ok"),
            VirExpr::Opaque(self.fresh_tmp("or_val")),
        )
    }
}
