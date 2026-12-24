use super::*;

impl<'a> VirLowerer<'a> {
    /// Soundly havoc mutable call targets while preserving modular struct invariants for
    /// verified mutating method calls on `@field` of `self` (and blocks whose ONLY mutation
    /// to `self` is verified, precondition-free method calls on `@field`).
    /// Returns `(next_env, pre_invs_to_prove, post_invs_to_assume)`.
    pub(super) fn havoc_mut_calls_with_invs(
        &self,
        expr: &Expr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> (HashMap<String, VirExpr>, Vec<VirExpr>, Vec<VirExpr>) {
        if self.in_bool_obligation_cps.get() {
            if let ExprKind::Call {
                callee,
                args,
                block,
                ..
            } = &expr.kind
            {
                // Case 1: Direct verified mutating method call `@field.m!(args)` (no block)
                if block.is_none() {
                    if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                        if field.ends_with('!') {
                            if let ExprKind::FieldRef(fname) = &base.kind {
                                let args_touch_self = args.iter().any(|a| {
                                    let mut m = HashSet::new();
                                    collect_modified_vars_in_expr_with_muts(
                                        &a.value,
                                        Some(&self.mutating_self_fns),
                                        &mut m,
                                    );
                                    m.contains("self")
                                        || matches!(
                                            &a.value.kind,
                                            ExprKind::Unary {
                                                op: UnaryOp::Mut,
                                                expr: inner
                                            } if extract_root_ident(inner).as_deref() == Some("self")
                                        )
                                });
                                if !args_touch_self {
                                    if let Some((callee_full, _)) =
                                        self.resolve_verified_callee(callee, None, env, var_types)
                                    {
                                        if self.verified_fns.contains(&callee_full) {
                                            if let Some((field_ty, field_cenv)) =
                                                self.resolve_expr_type_and_const_env(base, var_types)
                                            {
                                                if self.type_has_any_struct_invariants(
                                                    &field_ty,
                                                    &mut HashSet::new(),
                                                ) {
                                                    let mut next_env = env.clone();
                                                    for a in args {
                                                        self.havoc_mut_calls_in_expr(
                                                            &a.value,
                                                            &mut next_env,
                                                        );
                                                    }
                                                    let cur_self = next_env
                                                        .get("self")
                                                        .cloned()
                                                        .unwrap_or_else(|| {
                                                            VirExpr::Var("self".to_string())
                                                        });
                                                    let cur_f = VirExpr::Field {
                                                        base: Box::new(cur_self.clone()),
                                                        field: fname.clone(),
                                                    };
                                                    let new_f = VirExpr::Var(
                                                        self.fresh_tmp(&format!("vmut_{fname}")),
                                                    );
                                                    let mut pre = Vec::new();
                                                    self.collect_all_struct_invariants_for(
                                                        &cur_f,
                                                        &field_ty,
                                                        &field_cenv,
                                                        var_types,
                                                        &mut pre,
                                                        &mut HashSet::new(),
                                                    );
                                                    let mut post = Vec::new();
                                                    self.collect_all_struct_invariants_for(
                                                        &new_f,
                                                        &field_ty,
                                                        &field_cenv,
                                                        var_types,
                                                        &mut post,
                                                        &mut HashSet::new(),
                                                    );
                                                    next_env.insert(
                                                        "self".to_string(),
                                                        VirExpr::StructUpdate {
                                                            base: Box::new(cur_self),
                                                            updates: vec![(fname.clone(), new_f)],
                                                        },
                                                    );
                                                    return (
                                                        next_env,
                                                        pre.into_iter().map(|(_, _, v)| v).collect(),
                                                        post.into_iter().map(|(_, _, v)| v).collect(),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                // Case 2: Combinator call with `block` (e.g. `32.times do ... @rx_buf.push!(b) end`)
                // whose ONLY mutations to `self` are verified, precondition-free method calls on `@field`.
                if let Some(b) = block {
                    let mut outer_mod = HashSet::new();
                    collect_modified_vars_in_expr_with_muts(
                        callee,
                        Some(&self.mutating_self_fns),
                        &mut outer_mod,
                    );
                    for a in args {
                        collect_modified_vars_in_expr_with_muts(
                            &a.value,
                            Some(&self.mutating_self_fns),
                            &mut outer_mod,
                        );
                    }
                    let callee_touches_self = outer_mod.contains("self")
                        || matches!(
                            &callee.kind,
                            ExprKind::FieldAccess { base, field, .. }
                                if field.ends_with('!')
                                    && extract_root_ident(base).as_deref() == Some("self")
                        );
                    if !callee_touches_self {
                        if let Some(mutated_fields) =
                            self.collect_block_verified_self_field_calls(&b.body, env, var_types)
                        {
                            if !mutated_fields.is_empty() {
                                let mut next_env = env.clone();
                                self.havoc_mut_calls_in_expr(callee, &mut next_env);
                                for a in args {
                                    self.havoc_mut_calls_in_expr(&a.value, &mut next_env);
                                }
                                let mut all_blk_mod = HashSet::new();
                                collect_modified_vars_in_stmts_with_muts(
                                    &b.body,
                                    Some(&self.mutating_self_fns),
                                    &mut all_blk_mod,
                                );
                                for v in all_blk_mod {
                                    if v != "self" {
                                        next_env.insert(
                                            v.clone(),
                                            VirExpr::Opaque(self.fresh_tmp(&format!("blk_{v}"))),
                                        );
                                    }
                                }
                                let mut cur_self = next_env
                                    .get("self")
                                    .cloned()
                                    .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                                let mut pre_invs = Vec::new();
                                let mut post_invs = Vec::new();
                                let mut sorted_fields: Vec<String> =
                                    mutated_fields.into_iter().collect();
                                sorted_fields.sort();
                                let mut all_resolved = true;
                                for fname in &sorted_fields {
                                    let fref = Expr {
                                        kind: ExprKind::FieldRef(fname.clone()),
                                        span: expr.span,
                                    };
                                    if let Some((field_ty, field_cenv)) =
                                        self.resolve_expr_type_and_const_env(&fref, var_types)
                                    {
                                        let cur_f = VirExpr::Field {
                                            base: Box::new(cur_self.clone()),
                                            field: fname.clone(),
                                        };
                                        let new_f = VirExpr::Var(
                                            self.fresh_tmp(&format!("vblk_{fname}")),
                                        );
                                        let mut pre = Vec::new();
                                        self.collect_all_struct_invariants_for(
                                            &cur_f,
                                            &field_ty,
                                            &field_cenv,
                                            var_types,
                                            &mut pre,
                                            &mut HashSet::new(),
                                        );
                                        let mut post = Vec::new();
                                        self.collect_all_struct_invariants_for(
                                            &new_f,
                                            &field_ty,
                                            &field_cenv,
                                            var_types,
                                            &mut post,
                                            &mut HashSet::new(),
                                        );
                                        pre_invs.extend(pre.into_iter().map(|(_, _, v)| v));
                                        post_invs.extend(post.into_iter().map(|(_, _, v)| v));
                                        cur_self = VirExpr::StructUpdate {
                                            base: Box::new(cur_self),
                                            updates: vec![(fname.clone(), new_f)],
                                        };
                                    } else {
                                        all_resolved = false;
                                        break;
                                    }
                                }
                                if all_resolved {
                                    next_env.insert("self".to_string(), cur_self);
                                    return (next_env, pre_invs, post_invs);
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut next_env = env.clone();
        self.havoc_mut_calls_in_expr(expr, &mut next_env);
        (next_env, Vec::new(), Vec::new())
    }

    /// Inspect a block body to check whether EVERY mutation of `self` inside the block is
    /// strictly a call `@field.m!(...)` where `m!` is a verified method with NO `requires`
    /// and NO `param_refinements`. Returns `Some(set_of_mutated_fields)` if sound, else `None`.
    pub(super) fn collect_block_verified_self_field_calls(
        &self,
        stmts: &[Stmt],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> Option<HashSet<String>> {
        let mut fields = HashSet::new();
        for stmt in stmts {
            if !self.check_stmt_verified_self_calls(stmt, env, var_types, &mut fields) {
                return None;
            }
        }
        Some(fields)
    }

    pub(super) fn check_stmt_verified_self_calls(
        &self,
        stmt: &Stmt,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        fields: &mut HashSet<String>,
    ) -> bool {
        match &stmt.kind {
            StmtKind::TypedLet { value, .. } => {
                self.check_expr_verified_self_calls(value, env, var_types, fields)
            }
            StmtKind::Assign { target, value, .. } => {
                let target_touches_self = match target {
                    AssignTarget::Expr(e) => extract_root_ident(e).as_deref() == Some("self"),
                    AssignTarget::Multi(ts) => ts
                        .iter()
                        .any(|t| extract_root_ident(t).as_deref() == Some("self")),
                    _ => false,
                };
                if target_touches_self {
                    return false;
                }
                self.check_expr_verified_self_calls(value, env, var_types, fields)
            }
            StmtKind::Expr(e) => self.check_expr_verified_self_calls(e, env, var_types, fields),
            StmtKind::Break { guard } | StmtKind::Next { guard } => match guard {
                None => true,
                Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => {
                    self.check_expr_verified_self_calls(c, env, var_types, fields)
                }
            },
            StmtKind::Return { value, guard } => {
                let g_ok = match guard {
                    None => true,
                    Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) => {
                        self.check_expr_verified_self_calls(c, env, var_types, fields)
                    }
                };
                let v_ok = value
                    .as_ref()
                    .map(|v| self.check_expr_verified_self_calls(v, env, var_types, fields))
                    .unwrap_or(true);
                g_ok && v_ok
            }
            StmtKind::Proof(_) => true,
            _ => {
                let mut m = HashSet::new();
                collect_modified_vars_in_stmts_with_muts(
                    std::slice::from_ref(stmt),
                    Some(&self.mutating_self_fns),
                    &mut m,
                );
                !m.contains("self")
            }
        }
    }

    pub(super) fn check_expr_verified_self_calls(
        &self,
        expr: &Expr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        fields: &mut HashSet<String>,
    ) -> bool {
        match &expr.kind {
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                if block.is_some() {
                    return false;
                }
                // Check args first: no `mut self` or `mut @field`, and recursively check arg exprs
                for a in args {
                    if let ExprKind::Unary {
                        op: UnaryOp::Mut,
                        expr: inner,
                    } = &a.value.kind
                    {
                        if extract_root_ident(inner).as_deref() == Some("self") {
                            return false;
                        }
                    }
                    if !self.check_expr_verified_self_calls(&a.value, env, var_types, fields) {
                        return false;
                    }
                }
                match &callee.kind {
                    ExprKind::FieldAccess { base, field, .. } => {
                        if field.ends_with('!') {
                            if let ExprKind::FieldRef(fname) = &base.kind {
                                let Some((callee_full, _)) =
                                    self.resolve_verified_callee(callee, None, env, var_types)
                                else {
                                    return false;
                                };
                                if !self.verified_fns.contains(&callee_full) {
                                    return false;
                                }
                                let Some(summary) = self.fn_summaries.get(&callee_full) else {
                                    return false;
                                };
                                if !summary.requires.is_empty()
                                    || !summary.param_refinements.is_empty()
                                {
                                    return false;
                                }
                                fields.insert(fname.clone());
                                true
                            } else {
                                extract_root_ident(base).as_deref() != Some("self")
                                    && self.check_expr_verified_self_calls(
                                        base, env, var_types, fields,
                                    )
                            }
                        } else {
                            // Non-`!` method call on self or @field: ensure it doesn't mutate self
                            if extract_root_ident(base).as_deref() == Some("self")
                                && self.mutating_self_fns.contains(field)
                            {
                                return false;
                            }
                            self.check_expr_verified_self_calls(base, env, var_types, fields)
                        }
                    }
                    ExprKind::Ident(name) => {
                        // Bare helper call (e.g. `regs_read_fr`): reject if it mutates self
                        !name.ends_with('!') && !self.mutating_self_fns.contains(name)
                    }
                    _ => self.check_expr_verified_self_calls(callee, env, var_types, fields),
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.check_expr_verified_self_calls(left, env, var_types, fields)
                    && self.check_expr_verified_self_calls(right, env, var_types, fields)
            }
            ExprKind::Unary {
                op: UnaryOp::Mut,
                expr: inner,
            } => extract_root_ident(inner).as_deref() != Some("self"),
            ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
                self.check_expr_verified_self_calls(inner, env, var_types, fields)
            }
            ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                self.check_expr_verified_self_calls(base, env, var_types, fields)
            }
            ExprKind::Index { base, index } => {
                self.check_expr_verified_self_calls(base, env, var_types, fields)
                    && self.check_expr_verified_self_calls(index, env, var_types, fields)
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let c_ok = match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        self.check_expr_verified_self_calls(e, env, var_types, fields)
                    }
                };
                c_ok && then_branch
                    .iter()
                    .all(|s| self.check_stmt_verified_self_calls(s, env, var_types, fields))
                    && elsifs.iter().all(|(ec, eb)| {
                        let ec_ok = match ec {
                            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                                self.check_expr_verified_self_calls(e, env, var_types, fields)
                            }
                        };
                        ec_ok
                            && eb.iter().all(|s| {
                                self.check_stmt_verified_self_calls(s, env, var_types, fields)
                            })
                    })
                    && else_branch.as_deref().is_none_or(|eb| {
                        eb.iter()
                            .all(|s| self.check_stmt_verified_self_calls(s, env, var_types, fields))
                    })
            }
            ExprKind::Ident(name) => {
                // Zero-arg bare method call syntax (e.g. `regs_read_dr`): reject if mutating
                !self.mutating_self_fns.contains(name)
            }
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::StringLit(_)
            | ExprKind::Symbol(_)
            | ExprKind::Nil
            | ExprKind::FieldRef(_) => true,
            _ => {
                let mut m = HashSet::new();
                collect_modified_vars_in_expr_with_muts(
                    expr,
                    Some(&self.mutating_self_fns),
                    &mut m,
                );
                !m.contains("self")
            }
        }
    }

    pub(super) fn havoc_mut_calls_in_expr(&self, expr: &Expr, env: &mut HashMap<String, VirExpr>) {
        match &expr.kind {
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                self.havoc_mut_calls_in_expr(callee, env);
                let callee_name = self.resolve_verified_callee_name_only(callee);
                let param_info = callee_name
                    .as_deref()
                    .and_then(|n| self.fn_param_info.get(n));
                let checked_fn_sig = match &callee.kind {
                    ExprKind::Ident(n) => self.checked.functions.get(n),
                    ExprKind::FieldAccess { base, field, .. } => {
                        if let Some(dotted) = Self::extract_dotted_mod_path(base) {
                            let target_mod = self
                                .checked
                                .import_aliases
                                .get(&dotted)
                                .cloned()
                                .unwrap_or(dotted);
                            if self.known_modules.contains(&target_mod) {
                                self.checked.functions.get(field)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    }
                    ExprKind::Path { base, member } => {
                        if let Some(dotted) = Self::extract_dotted_mod_path(base) {
                            let target_mod = self
                                .checked
                                .import_aliases
                                .get(&dotted)
                                .cloned()
                                .unwrap_or(dotted);
                            if self.known_modules.contains(&target_mod) {
                                self.checked.functions.get(member)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                let method_field_name = match &callee.kind {
                    ExprKind::FieldAccess { field, .. } => Some(field.as_str()),
                    _ => None,
                };
                for (i, a) in args.iter().enumerate() {
                    self.havoc_mut_calls_in_expr(&a.value, env);
                    let is_explicit_mut = matches!(
                        a.value.kind,
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            ..
                        }
                    );
                    let is_param_mut = param_info
                        .and_then(|pi| {
                            if let Some(aname) = &a.name {
                                pi.iter().find(|(pn, _, _)| pn == aname)
                            } else {
                                let offset =
                                    usize::from(pi.first().is_some_and(|(pn, _, _)| pn == "self"));
                                pi.get(i + offset)
                            }
                        })
                        .map(|(_, mode, _)| *mode == ParamMode::Mut)
                        .unwrap_or(false)
                        || checked_fn_sig
                            .and_then(|sig| sig.params.get(i))
                            .map(|(mode, _, _)| *mode == ParamMode::Mut)
                            .unwrap_or(false)
                        || method_field_name.is_some_and(|mf| {
                            self.checked.methods.iter().any(|((_, m), sig)| {
                                m == mf
                                    && sig
                                        .params
                                        .get(i)
                                        .is_some_and(|(mode, _, _)| *mode == ParamMode::Mut)
                            })
                        });
                    if is_explicit_mut || is_param_mut {
                        let inner = match &a.value.kind {
                            ExprKind::Unary {
                                op: UnaryOp::Mut,
                                expr: e,
                            } => e.as_ref(),
                            _ => &a.value,
                        };
                        if let Some(root) = extract_root_ident(inner) {
                            env.insert(
                                root.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("mutcall_{root}"))),
                            );
                        }
                    }
                }
                // Mutating method call (`obj.foo!(...)` or transitively self-mutating method) may mutate `obj`
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field.ends_with('!') || self.is_mutating_method_name(field) {
                        if let Some(root) = extract_root_ident(base) {
                            env.insert(
                                root.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("mutmethod_{root}"))),
                            );
                        }
                    }
                } else if let ExprKind::Ident(name) = &callee.kind {
                    if (name.ends_with('!') || self.is_mutating_method_name(name))
                        && (self.current_var_type_exprs.borrow().contains_key("self")
                            || env.contains_key("self"))
                    {
                        env.insert(
                            "self".to_string(),
                            VirExpr::Opaque(self.fresh_tmp("mutself_self")),
                        );
                    }
                }
                if let Some(b) = block {
                    let mut modified = HashSet::new();
                    collect_modified_vars_in_stmts_with_muts(
                        &b.body,
                        Some(&self.mutating_self_fns),
                        &mut modified,
                    );
                    for v in modified {
                        env.insert(
                            v.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("blk_{v}"))),
                        );
                    }
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.havoc_mut_calls_in_expr(left, env);
                self.havoc_mut_calls_in_expr(right, env);
            }
            ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
                self.havoc_mut_calls_in_expr(inner, env);
            }
            ExprKind::FieldAccess { base, field, .. } => {
                self.havoc_mut_calls_in_expr(base, env);
                // Zero-arg mutating method call syntax (`obj.foo!` or `self.corrupt_leaf`)
                if field.ends_with('!') || self.is_mutating_method_on_expr(base, field) {
                    if let Some(root) = extract_root_ident(base) {
                        env.insert(
                            root.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("mutmethod_{root}"))),
                        );
                    }
                }
            }
            ExprKind::Path { base, .. } => {
                self.havoc_mut_calls_in_expr(base, env);
            }
            ExprKind::Ident(name) => {
                // Zero-arg bare method call syntax on `self` (e.g. `corrupt_leaf`)
                if (name.ends_with('!') || self.is_mutating_method_name(name))
                    && !env.contains_key(name)
                    && (self.current_var_type_exprs.borrow().contains_key("self")
                        || env.contains_key("self"))
                {
                    env.insert(
                        "self".to_string(),
                        VirExpr::Opaque(self.fresh_tmp("mutself_self")),
                    );
                }
            }
            ExprKind::Index { base, index } => {
                self.havoc_mut_calls_in_expr(base, env);
                self.havoc_mut_calls_in_expr(index, env);
            }
            ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) | ExprKind::Yield(elems) => {
                for e in elems {
                    self.havoc_mut_calls_in_expr(e, env);
                }
            }
            ExprKind::StructUpdate { base, updates } => {
                self.havoc_mut_calls_in_expr(base, env);
                for (_, v) in updates {
                    self.havoc_mut_calls_in_expr(v, env);
                }
            }
            ExprKind::MapLit(entries) => {
                for (k, v) in entries {
                    self.havoc_mut_calls_in_expr(k, env);
                    self.havoc_mut_calls_in_expr(v, env);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.havoc_mut_calls_in_expr(e, env);
                    }
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.havoc_mut_calls_in_expr(s, env);
                }
                if let Some(e) = end {
                    self.havoc_mut_calls_in_expr(e, env);
                }
            }
            ExprKind::OrControl { expr, fallback } => {
                self.havoc_mut_calls_in_expr(expr, env);
                match fallback {
                    OrFallback::Expr(e) | OrFallback::Return(Some(e)) => {
                        self.havoc_mut_calls_in_expr(e, env);
                    }
                    OrFallback::Block(stmts) => {
                        let mut modified = HashSet::new();
                        collect_modified_vars_in_stmts_with_muts(
                            stmts,
                            Some(&self.mutating_self_fns),
                            &mut modified,
                        );
                        for v in modified {
                            env.insert(
                                v.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("or_{v}"))),
                            );
                        }
                    }
                    _ => {}
                }
            }
            ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
                let mut modified = HashSet::new();
                collect_modified_vars_in_stmts_with_muts(
                    body,
                    Some(&self.mutating_self_fns),
                    &mut modified,
                );
                for v in modified {
                    env.insert(
                        v.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("blk_{v}"))),
                    );
                }
            }
            ExprKind::DispatchCpu { arms, fallback } => {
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

    pub(super) fn is_mutating_method_name(&self, name: &str) -> bool {
        self.mutating_self_fns.contains(name)
    }

    pub(super) fn is_mutating_method_on_expr(&self, base: &Expr, field: &str) -> bool {
        if !self.mutating_self_fns.contains(field) {
            return false;
        }
        // Avoid confusing a struct field access with an unrelated struct's mutating method name.
        if let Some((bty, _)) = self.resolve_expr_type_and_const_env(base, &HashMap::new()) {
            let sname = self.resolve_type_name(&bty);
            if let Some(st) = self.structs.get(&sname) {
                if st.fields.iter().any(|f| f.name == field) {
                    return false;
                }
                return self
                    .mutating_self_fns
                    .contains(&format!("{sname}.{field}"));
            }
        }
        true
    }

    pub(super) fn resolve_call_args(
        &self,
        callee_name: &str,
        receiver: Option<VirExpr>,
        args: &[Arg],
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> Option<Vec<VirExpr>> {
        let param_info = self.fn_param_info.get(callee_name)?;
        let mut slots: Vec<Option<VirExpr>> = vec![None; param_info.len()];
        let mut pos = 0usize;
        if let Some(recv) = receiver {
            if slots.is_empty() {
                return None;
            }
            slots[0] = Some(recv);
            pos = 1;
        }
        for arg in args {
            let lowered = self.lower_expr_internal(&arg.value, self_replacement, env, var_types);
            if let Some(aname) = &arg.name {
                let idx = param_info.iter().position(|(pn, _, _)| pn == aname)?;
                if slots[idx].is_some() {
                    return None;
                }
                slots[idx] = Some(lowered);
            } else {
                while pos < slots.len() && slots[pos].is_some() {
                    pos += 1;
                }
                if pos >= slots.len() {
                    return None;
                }
                slots[pos] = Some(lowered);
                pos += 1;
            }
        }
        let mut out = Vec::with_capacity(param_info.len());
        for (i, slot) in slots.into_iter().enumerate() {
            if let Some(v) = slot {
                out.push(v);
            } else if let Some(def_expr) = &param_info[i].2 {
                out.push(self.lower_expr_internal(def_expr, None, &HashMap::new(), &HashMap::new()));
            } else {
                return None;
            }
        }
        Some(out)
    }

}
