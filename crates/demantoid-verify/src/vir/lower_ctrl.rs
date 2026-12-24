use super::*;

impl<'a> VirLowerer<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_assign_cps(
        &self,
        target: &AssignTarget,
        op: AssignOp,
        value_ast: &Expr,
        rhs: VirExpr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        rest: &[Stmt],
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        on_fallthrough: &CpsCont<'_>,
        loop_kont: Option<&LoopKont<'_>>,
    ) -> VirExpr {
        match target {
            AssignTarget::Expr(Expr {
                kind: ExprKind::Ident(name),
                ..
            }) => {
                let cur = env
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| VirExpr::Var(name.clone()));
                let new_val = self.apply_assign_op(op, cur, rhs);
                self.bind_ssa(name, new_val, env, |next_env| {
                    self.lower_stmts_cps(
                        rest,
                        next_env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    )
                })
            }
            AssignTarget::Expr(Expr {
                kind: ExprKind::FieldRef(field),
                ..
            }) => {
                let cur = env
                    .get("self")
                    .cloned()
                    .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                let cur_field = VirExpr::Field {
                    base: Box::new(cur.clone()),
                    field: field.clone(),
                };
                let new_field = self.apply_assign_op(op, cur_field, rhs);
                let updated = VirExpr::StructUpdate {
                    base: Box::new(cur),
                    updates: vec![(field.clone(), new_field)],
                };
                let mut next_env = env.clone();
                next_env.insert("self".to_string(), updated);
                self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                    loop_kont,
                )
            }
            AssignTarget::Expr(lhs @ Expr {
                kind: ExprKind::FieldAccess { .. } | ExprKind::Index { .. },
                ..
            }) => {
                if let Some((root_name, steps)) = extract_lvalue_path(lhs) {
                    return self.lower_lvalue_indices_then(
                        &steps,
                        Vec::new(),
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|resolved_steps, after_env| {
                            let mut next_env = after_env.clone();
                            let cur_root = next_env
                                .get(&root_name)
                                .cloned()
                                .unwrap_or_else(|| VirExpr::Var(root_name.clone()));
                            let updated = self.update_nested_lvalue_resolved(
                                &cur_root,
                                resolved_steps,
                                op,
                                rhs.clone(),
                            );
                            next_env.insert(root_name.clone(), updated);
                            self.lower_stmts_cps(
                                rest,
                                &next_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            )
                        },
                    );
                }
                let mut next_env = env.clone();
                if let Some(root_name) = extract_root_ident(lhs) {
                    next_env.insert(
                        root_name.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("lval_mut_{root_name}"))),
                    );
                }
                self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                    loop_kont,
                )
            }
            AssignTarget::StructFields(fields) => {
                if is_cheap_vir(&rhs) || fields.len() <= 1 {
                    let mut next_env = env.clone();
                    for (field_name, local_name) in fields {
                        next_env.insert(
                            local_name.clone(),
                            VirExpr::Field {
                                base: Box::new(rhs.clone()),
                                field: field_name.clone(),
                            },
                        );
                    }
                    self.lower_stmts_cps(
                        rest,
                        &next_env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    )
                } else {
                    let tmp = self.fresh_tmp("scrut");
                    let mut next_env = env.clone();
                    for (field_name, local_name) in fields {
                        next_env.insert(
                            local_name.clone(),
                            VirExpr::Field {
                                base: Box::new(VirExpr::Var(tmp.clone())),
                                field: field_name.clone(),
                            },
                        );
                    }
                    let body = self.lower_stmts_cps(
                        rest,
                        &next_env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    );
                    VirExpr::Let {
                        name: tmp,
                        val: Box::new(rhs),
                        body: Box::new(body),
                    }
                }
            }
            AssignTarget::Tuple(names) => {
                let mut next_env = env.clone();
                if let ExprKind::Tuple(elems) = &value_ast.kind {
                    if elems.len() == names.len() && op == AssignOp::Assign {
                        let vals: Vec<VirExpr> = elems
                            .iter()
                            .map(|el| self.lower_expr_internal(el, None, env, var_types))
                            .collect();
                        return self.bind_many_ssa(names, &vals, env, &|bound_env| {
                            self.lower_stmts_cps(
                                rest,
                                bound_env,
                                var_types,
                                default_val,
                                on_return,
                                on_fallthrough,
                                loop_kont,
                            )
                        });
                    }
                }
                for name in names {
                    next_env.insert(
                        name.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("tup_{name}"))),
                    );
                }
                self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                    loop_kont,
                )
            }
            AssignTarget::Multi(targets) => {
                let mut next_env = env.clone();
                if let ExprKind::Tuple(elems) = &value_ast.kind {
                    if elems.len() == targets.len() && op == AssignOp::Assign {
                        let vals: Vec<VirExpr> = elems
                            .iter()
                            .map(|el| self.lower_expr_internal(el, None, env, var_types))
                            .collect();
                        let mut dummy_types = var_types.clone();
                        for (t, v) in targets.iter().zip(vals) {
                            self.apply_assign_to_env(
                                &AssignTarget::Expr(t.clone()),
                                AssignOp::Assign,
                                value_ast,
                                v,
                                &mut next_env,
                                &mut dummy_types,
                            );
                        }
                        return self.lower_stmts_cps(
                            rest,
                            &next_env,
                            var_types,
                            default_val,
                            on_return,
                            on_fallthrough,
                            loop_kont,
                        );
                    }
                }
                for t in targets {
                    if let Some(root) = extract_root_ident(t) {
                        next_env.insert(
                            root.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("multi_{root}"))),
                        );
                    }
                }
                self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                    loop_kont,
                )
            }
            AssignTarget::Expr(other) => {
                let mut next_env = env.clone();
                if let Some(root) = extract_root_ident(other) {
                    next_env.insert(
                        root.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("assign_{root}"))),
                    );
                }
                self.lower_stmts_cps(
                    rest,
                    &next_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                    loop_kont,
                )
            }
        }
    }

    pub(super) fn bind_many_ssa(
        &self,
        names: &[String],
        vals: &[VirExpr],
        env: &HashMap<String, VirExpr>,
        cont: &EnvCont<'_>,
    ) -> VirExpr {
        if names.is_empty() {
            return cont(env);
        }
        self.bind_ssa(&names[0], vals[0].clone(), env, |next_env| {
            self.bind_many_ssa(&names[1..], &vals[1..], next_env, cont)
        })
    }

    pub(super) fn apply_assign_to_env(
        &self,
        target: &AssignTarget,
        op: AssignOp,
        value_ast: &Expr,
        rhs: VirExpr,
        env: &mut HashMap<String, VirExpr>,
        var_types: &mut HashMap<String, Ty>,
    ) {
        match target {
            AssignTarget::Expr(Expr {
                kind: ExprKind::Ident(name),
                ..
            }) => {
                if !var_types.contains_key(name) {
                    if let Some(t) = self.infer_expr_ty(value_ast, var_types) {
                        var_types.insert(name.clone(), t);
                    }
                }
                let cur = env
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| VirExpr::Var(name.clone()));
                let new_val = self.apply_assign_op(op, cur, rhs);
                env.insert(name.clone(), new_val);
            }
            AssignTarget::Expr(Expr {
                kind: ExprKind::FieldRef(field),
                ..
            }) => {
                let cur = env
                    .get("self")
                    .cloned()
                    .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                let cur_field = VirExpr::Field {
                    base: Box::new(cur.clone()),
                    field: field.clone(),
                };
                let new_field = self.apply_assign_op(op, cur_field, rhs);
                env.insert(
                    "self".to_string(),
                    VirExpr::StructUpdate {
                        base: Box::new(cur),
                        updates: vec![(field.clone(), new_field)],
                    },
                );
            }
            AssignTarget::Expr(lhs @ Expr {
                kind: ExprKind::FieldAccess { .. } | ExprKind::Index { .. },
                ..
            }) => {
                if let Some((root_name, steps)) = extract_lvalue_path(lhs) {
                    let cur_root = env
                        .get(&root_name)
                        .cloned()
                        .unwrap_or_else(|| VirExpr::Var(root_name.clone()));
                    let updated =
                        self.update_nested_lvalue(&cur_root, &steps, op, rhs, env, var_types);
                    env.insert(root_name, updated);
                } else if let Some(root_name) = extract_root_ident(lhs) {
                    env.insert(
                        root_name.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("lval_mut_{root_name}"))),
                    );
                }
            }
            AssignTarget::StructFields(fields) => {
                for (field_name, local_name) in fields {
                    env.insert(
                        local_name.clone(),
                        VirExpr::Field {
                            base: Box::new(rhs.clone()),
                            field: field_name.clone(),
                        },
                    );
                }
            }
            AssignTarget::Tuple(names) => {
                if let ExprKind::Tuple(elems) = &value_ast.kind {
                    if elems.len() == names.len() && op == AssignOp::Assign {
                        let vals: Vec<VirExpr> = elems
                            .iter()
                            .map(|el| self.lower_expr_internal(el, None, env, var_types))
                            .collect();
                        for (n, v) in names.iter().zip(vals) {
                            env.insert(n.clone(), v);
                        }
                        return;
                    }
                }
                for name in names {
                    env.insert(
                        name.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("tup_{name}"))),
                    );
                }
            }
            AssignTarget::Multi(targets) => {
                if let ExprKind::Tuple(elems) = &value_ast.kind {
                    if elems.len() == targets.len() && op == AssignOp::Assign {
                        let vals: Vec<VirExpr> = elems
                            .iter()
                            .map(|el| self.lower_expr_internal(el, None, env, var_types))
                            .collect();
                        for (t, v) in targets.iter().zip(vals) {
                            self.apply_assign_to_env(
                                &AssignTarget::Expr(t.clone()),
                                AssignOp::Assign,
                                value_ast,
                                v,
                                env,
                                var_types,
                            );
                        }
                        return;
                    }
                }
                for t in targets {
                    if let Some(root) = extract_root_ident(t) {
                        env.insert(
                            root.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("multi_{root}"))),
                        );
                    }
                }
            }
            AssignTarget::Expr(other) => {
                if let Some(root) = extract_root_ident(other) {
                    env.insert(
                        root.clone(),
                        VirExpr::Opaque(self.fresh_tmp(&format!("assign_{root}"))),
                    );
                }
            }
        }
    }

    pub(super) fn update_nested_lvalue(
        &self,
        cur: &VirExpr,
        steps: &[LValueStep<'_>],
        op: AssignOp,
        rhs: VirExpr,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> VirExpr {
        debug_assert!(!steps.is_empty());
        match &steps[0] {
            LValueStep::Field(field) => {
                let cur_field = VirExpr::Field {
                    base: Box::new(cur.clone()),
                    field: field.clone(),
                };
                let new_field = if steps.len() == 1 {
                    self.apply_assign_op(op, cur_field, rhs)
                } else {
                    self.update_nested_lvalue(&cur_field, &steps[1..], op, rhs, env, var_types)
                };
                VirExpr::StructUpdate {
                    base: Box::new(cur.clone()),
                    updates: vec![(field.clone(), new_field)],
                }
            }
            LValueStep::Index(idx_ast) => {
                let idx_vir = self.lower_expr_internal(idx_ast, None, env, var_types);
                let cur_elem = VirExpr::select(cur.clone(), idx_vir.clone());
                let new_elem = if steps.len() == 1 {
                    self.apply_assign_op(op, cur_elem, rhs)
                } else {
                    self.update_nested_lvalue(&cur_elem, &steps[1..], op, rhs, env, var_types)
                };
                VirExpr::store(cur.clone(), idx_vir, new_elem)
            }
        }
    }

    pub(super) fn apply_assign_op(&self, op: AssignOp, cur: VirExpr, rhs: VirExpr) -> VirExpr {
        match op {
            AssignOp::Assign => rhs,
            AssignOp::CoalesceAssign => VirExpr::ite(self.opaque_bool("coalesce"), rhs, cur),
            AssignOp::AddAssign => VirExpr::add(cur, rhs),
            AssignOp::SubAssign => VirExpr::sub(cur, rhs),
            AssignOp::MulAssign => VirExpr::mul(cur, rhs),
            AssignOp::DivAssign => VirExpr::tdiv(cur, rhs),
        }
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub(super) fn lower_lvalue_indices_then(
        &self,
        steps: &[LValueStep<'_>],
        mut acc: Vec<ResolvedLValueStep>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        loop_kont: Option<&LoopKont<'_>>,
        cont: &dyn Fn(&[ResolvedLValueStep], &HashMap<String, VirExpr>) -> VirExpr,
    ) -> VirExpr {
        let Some((first, rest)) = steps.split_first() else {
            return cont(&acc, env);
        };
        match first {
            LValueStep::Field(f) => {
                acc.push(ResolvedLValueStep::Field(f.clone()));
                self.lower_lvalue_indices_then(
                    rest,
                    acc,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    cont,
                )
            }
            LValueStep::Index(idx_ast) => {
                if expr_can_return(idx_ast)
                    || (loop_kont.is_some() && expr_can_loop_ctrl(idx_ast))
                {
                    self.lower_value_then(
                        idx_ast,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        &|idx_v, _, after_env, _| {
                            let mut next_acc = acc.clone();
                            next_acc.push(ResolvedLValueStep::Index(idx_v));
                            self.lower_lvalue_indices_then(
                                rest,
                                next_acc,
                                after_env,
                                var_types,
                                default_val,
                                on_return,
                                loop_kont,
                                cont,
                            )
                        },
                    )
                } else {
                    let idx_v = self.lower_expr_internal(idx_ast, None, env, var_types);
                    let mut after_env = env.clone();
                    self.havoc_mut_calls_in_expr(idx_ast, &mut after_env);
                    acc.push(ResolvedLValueStep::Index(idx_v));
                    self.lower_lvalue_indices_then(
                        rest,
                        acc,
                        &after_env,
                        var_types,
                        default_val,
                        on_return,
                        loop_kont,
                        cont,
                    )
                }
            }
        }
    }

    pub(super) fn update_nested_lvalue_resolved(
        &self,
        cur: &VirExpr,
        steps: &[ResolvedLValueStep],
        op: AssignOp,
        rhs: VirExpr,
    ) -> VirExpr {
        debug_assert!(!steps.is_empty());
        match &steps[0] {
            ResolvedLValueStep::Field(field) => {
                let cur_field = VirExpr::Field {
                    base: Box::new(cur.clone()),
                    field: field.clone(),
                };
                let new_field = if steps.len() == 1 {
                    self.apply_assign_op(op, cur_field, rhs)
                } else {
                    self.update_nested_lvalue_resolved(&cur_field, &steps[1..], op, rhs)
                };
                VirExpr::StructUpdate {
                    base: Box::new(cur.clone()),
                    updates: vec![(field.clone(), new_field)],
                }
            }
            ResolvedLValueStep::Index(idx_vir) => {
                let cur_elem = VirExpr::select(cur.clone(), idx_vir.clone());
                let new_elem = if steps.len() == 1 {
                    self.apply_assign_op(op, cur_elem, rhs)
                } else {
                    self.update_nested_lvalue_resolved(&cur_elem, &steps[1..], op, rhs)
                };
                VirExpr::store(cur.clone(), idx_vir.clone(), new_elem)
            }
        }
    }

    pub(super) fn collect_all_callees_in_body(
        &self,
        body: &FnBody,
        owner_ty: Option<&TypeExpr>,
        out: &mut Vec<(String, Span)>,
    ) {
        let mut var_types = HashMap::new();
        if let Some(ot) = owner_ty {
            if let Some(ty) = self.resolve_type_expr_to_ty(ot) {
                var_types.insert("self".to_string(), ty);
            }
        }
        match body {
            FnBody::Expr(e) => self.collect_all_callees_in_expr(e, &var_types, out),
            FnBody::Block(stmts) => self.collect_all_callees_in_stmts(stmts, &var_types, out),
        }
    }

    pub(super) fn collect_all_callees_in_stmts(
        &self,
        stmts: &[Stmt],
        var_types: &HashMap<String, Ty>,
        out: &mut Vec<(String, Span)>,
    ) {
        for s in stmts {
            match &s.kind {
                StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
                    self.collect_all_callees_in_expr(e, var_types, out);
                }
                StmtKind::Assign { target, value, .. } => {
                    if let AssignTarget::Expr(lhs) = target {
                        self.collect_all_callees_in_expr(lhs, var_types, out);
                    } else if let AssignTarget::Multi(targets) = target {
                        for t in targets {
                            self.collect_all_callees_in_expr(t, var_types, out);
                        }
                    }
                    self.collect_all_callees_in_expr(value, var_types, out);
                }
                StmtKind::Return { value, guard } => {
                    if let Some(e) = value {
                        self.collect_all_callees_in_expr(e, var_types, out);
                    }
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        self.collect_all_callees_in_expr(c, var_types, out);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        self.collect_all_callees_in_expr(c, var_types, out);
                    }
                }
                StmtKind::While { cond, body, .. } => {
                    self.collect_all_callees_in_expr(cond, var_types, out);
                    self.collect_all_callees_in_stmts(body, var_types, out);
                }
                StmtKind::For { iter, body, .. } => {
                    self.collect_all_callees_in_expr(iter, var_types, out);
                    self.collect_all_callees_in_stmts(body, var_types, out);
                }
                StmtKind::Defer(body) | StmtKind::Proof(body) => {
                    self.collect_all_callees_in_stmts(body, var_types, out);
                }
            }
        }
    }

    pub(super) fn collect_all_callees_in_expr(
        &self,
        expr: &Expr,
        var_types: &HashMap<String, Ty>,
        out: &mut Vec<(String, Span)>,
    ) {
        match &expr.kind {
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                if let Some((cname, _)) =
                    self.resolve_verified_callee(callee, None, &HashMap::new(), var_types)
                {
                    out.push((cname, expr.span));
                } else if let ExprKind::Ident(n) = &callee.kind {
                    out.push((n.clone(), expr.span));
                } else if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if let Some(dotted) = Self::extract_dotted_mod_path(base) {
                        let target_mod = self
                            .checked
                            .import_aliases
                            .get(&dotted)
                            .cloned()
                            .unwrap_or(dotted);
                        out.push((format!("{target_mod}::{field}"), expr.span));
                    }
                    self.collect_all_callees_in_expr(base, var_types, out);
                } else if let ExprKind::Path { base, member } = &callee.kind {
                    if let Some(dotted) = Self::extract_dotted_mod_path(base) {
                        let target_mod = self
                            .checked
                            .import_aliases
                            .get(&dotted)
                            .cloned()
                            .unwrap_or(dotted);
                        out.push((format!("{target_mod}::{member}"), expr.span));
                    }
                }
                for a in args {
                    self.collect_all_callees_in_expr(&a.value, var_types, out);
                }
                if let Some(b) = block {
                    self.collect_all_callees_in_stmts(&b.body, var_types, out);
                }
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if let Some((cname, _)) =
                    self.resolve_verified_callee(expr, None, &HashMap::new(), var_types)
                {
                    out.push((cname, expr.span));
                } else if let Some(dotted) = Self::extract_dotted_mod_path(base) {
                    if self.known_modules.contains(&dotted) {
                        out.push((format!("{dotted}::{field}"), expr.span));
                    }
                }
                self.collect_all_callees_in_expr(base, var_types, out);
            }
            ExprKind::Binary { left, right, .. } => {
                self.collect_all_callees_in_expr(left, var_types, out);
                self.collect_all_callees_in_expr(right, var_types, out);
            }
            ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
                self.collect_all_callees_in_expr(inner, var_types, out);
            }
            ExprKind::Index { base, index } => {
                self.collect_all_callees_in_expr(base, var_types, out);
                self.collect_all_callees_in_expr(index, var_types, out);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                match &**cond {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        self.collect_all_callees_in_expr(e, var_types, out);
                    }
                }
                self.collect_all_callees_in_stmts(then_branch, var_types, out);
                for (ec, eb) in elsifs {
                    match ec {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            self.collect_all_callees_in_expr(e, var_types, out);
                        }
                    }
                    self.collect_all_callees_in_stmts(eb, var_types, out);
                }
                if let Some(eb) = else_branch {
                    self.collect_all_callees_in_stmts(eb, var_types, out);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.collect_all_callees_in_expr(scrutinee, var_types, out);
                for arm in arms {
                    self.collect_all_callees_in_stmts(&arm.body, var_types, out);
                }
            }
            ExprKind::OrControl { expr: inner, fallback } => {
                self.collect_all_callees_in_expr(inner, var_types, out);
                match fallback {
                    OrFallback::Expr(e) | OrFallback::Return(Some(e)) => {
                        self.collect_all_callees_in_expr(e, var_types, out);
                    }
                    OrFallback::Block(stmts) => {
                        self.collect_all_callees_in_stmts(stmts, var_types, out);
                    }
                    _ => {}
                }
            }
            ExprKind::Tuple(es) | ExprKind::ArrayLit(es) | ExprKind::Yield(es) => {
                for e in es {
                    self.collect_all_callees_in_expr(e, var_types, out);
                }
            }
            ExprKind::StructUpdate { base, updates } => {
                self.collect_all_callees_in_expr(base, var_types, out);
                for (_, v) in updates {
                    self.collect_all_callees_in_expr(v, var_types, out);
                }
            }
            ExprKind::Lambda { body, block_body, .. } => {
                self.collect_all_callees_in_expr(body, var_types, out);
                if let Some(stmts) = block_body {
                    self.collect_all_callees_in_stmts(stmts, var_types, out);
                }
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                self.collect_all_callees_in_stmts(body, var_types, out);
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    self.collect_all_callees_in_stmts(&arm.body, var_types, out);
                }
                self.collect_all_callees_in_stmts(fallback, var_types, out);
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                for arm in arms {
                    self.collect_all_callees_in_stmts(&arm.body, var_types, out);
                }
                self.collect_all_callees_in_stmts(fallback, var_types, out);
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn lower_if_cps(
        &self,
        cond: &IfCond,
        then_branch: &[Stmt],
        elsifs: &[(IfCond, Vec<Stmt>)],
        else_branch: Option<&[Stmt]>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        loop_kont: Option<&LoopKont<'_>>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        let lower_branches = |c_v: VirExpr,
                              then_env: &HashMap<String, VirExpr>,
                              else_init_env: &HashMap<String, VirExpr>,
                              shadowed: &[(String, Option<VirExpr>)]| {
            let restore_env = |e: &HashMap<String, VirExpr>| -> HashMap<String, VirExpr> {
                if shadowed.is_empty() {
                    return e.clone();
                }
                let mut r = e.clone();
                for (name, prev) in shadowed {
                    if let Some(p) = prev {
                        r.insert(name.clone(), p.clone());
                    } else {
                        r.remove(name);
                    }
                }
                r
            };
            let on_then_ret = |v: VirExpr,
                               ast: Option<&Expr>,
                               e: &HashMap<String, VirExpr>,
                               t: &HashMap<String, Ty>| {
                let restored = restore_env(e);
                on_return(v, ast, &restored, t)
            };
            let on_then_fall = |v: VirExpr,
                                ast: Option<&Expr>,
                                e: &HashMap<String, VirExpr>,
                                t: &HashMap<String, Ty>| {
                let restored = restore_env(e);
                on_fallthrough(v, ast, &restored, t)
            };
            let on_then_break = |v: VirExpr,
                                 ast: Option<&Expr>,
                                 e: &HashMap<String, VirExpr>,
                                 t: &HashMap<String, Ty>| {
                let restored = restore_env(e);
                (loop_kont.unwrap().on_break)(v, ast, &restored, t)
            };
            let on_then_next = |v: VirExpr,
                                ast: Option<&Expr>,
                                e: &HashMap<String, VirExpr>,
                                t: &HashMap<String, Ty>| {
                let restored = restore_env(e);
                (loop_kont.unwrap().on_next)(v, ast, &restored, t)
            };
            let then_lk = loop_kont.map(|_| LoopKont {
                on_break: &on_then_break,
                on_next: &on_then_next,
            });
            let t_v = self.lower_stmts_cps(
                then_branch,
                then_env,
                var_types,
                default_val,
                &on_then_ret,
                &on_then_fall,
                then_lk.as_ref(),
            );
            let e_v = if let Some(((next_cond, next_then), rest)) = elsifs.split_first() {
                self.lower_if_cps(
                    next_cond,
                    next_then,
                    rest,
                    else_branch,
                    else_init_env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    on_fallthrough,
                )
            } else if let Some(eb) = else_branch {
                self.lower_stmts_cps(
                    eb,
                    else_init_env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                    loop_kont,
                )
            } else {
                on_fallthrough(VirExpr::Unit, None, else_init_env, var_types)
            };
            VirExpr::ite(c_v, t_v, e_v)
        };
        match cond {
            IfCond::Expr(e)
                if expr_can_return(e) || (loop_kont.is_some() && expr_can_loop_ctrl(e)) =>
            {
                return self.lower_value_then(
                    e,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    &|c_v, _, after_env, _| lower_branches(c_v, after_env, after_env, &[]),
                );
            }
            IfCond::Binding { pattern, value }
                if expr_can_return(value) || (loop_kont.is_some() && expr_can_loop_ctrl(value)) =>
            {
                return self.lower_value_then(
                    value,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    loop_kont,
                    &|_val, _, after_env, _| {
                        let mut then_env = after_env.clone();
                        let mut bound = Vec::new();
                        collect_pattern_idents(pattern, &mut bound);
                        let shadowed: Vec<(String, Option<VirExpr>)> = bound
                            .iter()
                            .map(|name| (name.clone(), after_env.get(name).cloned()))
                            .collect();
                        for name in bound {
                            then_env.insert(
                                name.clone(),
                                VirExpr::Opaque(self.fresh_tmp(&format!("bind_{name}"))),
                            );
                        }
                        lower_branches(self.opaque_bool("if_bind"), &then_env, after_env, &shadowed)
                    },
                );
            }
            _ => {}
        }
        let (c_v, then_env) = self.lower_if_cond_env(cond, env, var_types);
        let mut else_init_env = env.clone();
        let mut shadowed = Vec::new();
        match cond {
            IfCond::Expr(e) => self.havoc_mut_calls_in_expr(e, &mut else_init_env),
            IfCond::Binding { pattern, value } => {
                self.havoc_mut_calls_in_expr(value, &mut else_init_env);
                let mut bound = Vec::new();
                collect_pattern_idents(pattern, &mut bound);
                for name in bound {
                    shadowed.push((name.clone(), else_init_env.get(&name).cloned()));
                }
            }
        }
        lower_branches(c_v, &then_env, &else_init_env, &shadowed)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn lower_match_cps(
        &self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        on_return: &CpsCont<'_>,
        loop_kont: Option<&LoopKont<'_>>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        if arms.is_empty() {
            return on_fallthrough(VirExpr::Unit, None, env, var_types);
        }
        let scrut_ty = self.infer_expr_ty(scrutinee, var_types);
        let lower_with_scrut = |scrut_v: VirExpr, after_env: &HashMap<String, VirExpr>| {
            if matches!(scrut_v, VirExpr::Var(_) | VirExpr::Ctor { .. }) {
                self.lower_match_arms_cps(
                    &scrut_v,
                    scrut_ty.as_ref(),
                    arms,
                    after_env,
                    var_types,
                    default_val,
                    false,
                    false,
                    on_return,
                    loop_kont,
                    on_fallthrough,
                )
            } else {
                let tmp = self.fresh_tmp("scrut");
                let body = self.lower_match_arms_cps(
                    &VirExpr::Var(tmp.clone()),
                    scrut_ty.as_ref(),
                    arms,
                    after_env,
                    var_types,
                    default_val,
                    false,
                    false,
                    on_return,
                    loop_kont,
                    on_fallthrough,
                );
                VirExpr::Let {
                    name: tmp,
                    val: Box::new(scrut_v),
                    body: Box::new(body),
                }
            }
        };
        if expr_can_return(scrutinee) || (loop_kont.is_some() && expr_can_loop_ctrl(scrutinee)) {
            return self.lower_value_then(
                scrutinee,
                env,
                var_types,
                default_val,
                on_return,
                loop_kont,
                &|scrut_v, _, after_env, _| lower_with_scrut(scrut_v, after_env),
            );
        }
        let scrut_v = self.lower_expr_internal(scrutinee, None, env, var_types);
        let mut after_env = env.clone();
        self.havoc_mut_calls_in_expr(scrutinee, &mut after_env);
        lower_with_scrut(scrut_v, &after_env)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn lower_match_arms_cps(
        &self,
        scrut: &VirExpr,
        scrut_ty: Option<&Ty>,
        arms: &[MatchArm],
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        default_val: &VirExpr,
        seen_bool_true: bool,
        seen_bool_false: bool,
        on_return: &CpsCont<'_>,
        loop_kont: Option<&LoopKont<'_>>,
        on_fallthrough: &CpsCont<'_>,
    ) -> VirExpr {
        let Some((first, rest)) = arms.split_first() else {
            return on_fallthrough(
                VirExpr::Opaque(self.fresh_tmp("unmatched")),
                None,
                env,
                var_types,
            );
        };
        match &first.pattern {
            Pattern::Wildcard => self.lower_stmts_cps(
                &first.body,
                env,
                var_types,
                default_val,
                on_return,
                on_fallthrough,
                loop_kont,
            ),
            Pattern::Ident(name) if !self.consts.contains_key(name) => {
                let shadowed = vec![(name.clone(), env.get(name).cloned())];
                let restore = |e: &HashMap<String, VirExpr>| {
                    let mut r = e.clone();
                    for (k, prev) in &shadowed {
                        if let Some(p) = prev {
                            r.insert(k.clone(), p.clone());
                        } else {
                            r.remove(k);
                        }
                    }
                    r
                };
                let on_arm_ret = |v: VirExpr,
                                  ast: Option<&Expr>,
                                  e: &HashMap<String, VirExpr>,
                                  t: &HashMap<String, Ty>| {
                    on_return(v, ast, &restore(e), t)
                };
                let on_arm_fall = |v: VirExpr,
                                   ast: Option<&Expr>,
                                   e: &HashMap<String, VirExpr>,
                                   t: &HashMap<String, Ty>| {
                    on_fallthrough(v, ast, &restore(e), t)
                };
                let on_arm_break = |v: VirExpr,
                                    ast: Option<&Expr>,
                                    e: &HashMap<String, VirExpr>,
                                    t: &HashMap<String, Ty>| {
                    (loop_kont.unwrap().on_break)(v, ast, &restore(e), t)
                };
                let on_arm_next = |v: VirExpr,
                                   ast: Option<&Expr>,
                                   e: &HashMap<String, VirExpr>,
                                   t: &HashMap<String, Ty>| {
                    (loop_kont.unwrap().on_next)(v, ast, &restore(e), t)
                };
                let arm_lk = loop_kont.map(|_| LoopKont {
                    on_break: &on_arm_break,
                    on_next: &on_arm_next,
                });
                self.bind_ssa(name, scrut.clone(), env, |arm_env| {
                    self.lower_stmts_cps(
                        &first.body,
                        arm_env,
                        var_types,
                        default_val,
                        &on_arm_ret,
                        &on_arm_fall,
                        arm_lk.as_ref(),
                    )
                })
            }
            Pattern::Literal(lit_expr) => {
                let is_true = matches!(lit_expr.kind, ExprKind::BoolLit(true));
                let is_false = matches!(lit_expr.kind, ExprKind::BoolLit(false));
                if (is_true && seen_bool_false) || (is_false && seen_bool_true) {
                    return self.lower_stmts_cps(
                        &first.body,
                        env,
                        var_types,
                        default_val,
                        on_return,
                        on_fallthrough,
                        loop_kont,
                    );
                }
                let lit_v = self.lower_expr_internal(lit_expr, None, env, var_types);
                let cond = VirExpr::eq(scrut.clone(), lit_v);
                let then_v = self.lower_stmts_cps(
                    &first.body,
                    env,
                    var_types,
                    default_val,
                    on_return,
                    on_fallthrough,
                    loop_kont,
                );
                let else_v = self.lower_match_arms_cps(
                    scrut,
                    scrut_ty,
                    rest,
                    env,
                    var_types,
                    default_val,
                    seen_bool_true || is_true,
                    seen_bool_false || is_false,
                    on_return,
                    loop_kont,
                    on_fallthrough,
                );
                VirExpr::ite(cond, then_v, else_v)
            }
            pat => {
                let mut bound_names = Vec::new();
                collect_pattern_bound_idents(pat, &self.consts, &mut bound_names);
                let shadowed: Vec<(String, Option<VirExpr>)> = bound_names
                    .iter()
                    .map(|b| (b.clone(), env.get(b).cloned()))
                    .collect();
                let restore = |e: &HashMap<String, VirExpr>| {
                    if shadowed.is_empty() {
                        return e.clone();
                    }
                    let mut r = e.clone();
                    for (k, prev) in &shadowed {
                        if let Some(p) = prev {
                            r.insert(k.clone(), p.clone());
                        } else {
                            r.remove(k);
                        }
                    }
                    r
                };
                let on_arm_ret = |v: VirExpr,
                                  ast: Option<&Expr>,
                                  e: &HashMap<String, VirExpr>,
                                  t: &HashMap<String, Ty>| {
                    on_return(v, ast, &restore(e), t)
                };
                let on_arm_fall = |v: VirExpr,
                                   ast: Option<&Expr>,
                                   e: &HashMap<String, VirExpr>,
                                   t: &HashMap<String, Ty>| {
                    on_fallthrough(v, ast, &restore(e), t)
                };
                let on_arm_break = |v: VirExpr,
                                    ast: Option<&Expr>,
                                    e: &HashMap<String, VirExpr>,
                                    t: &HashMap<String, Ty>| {
                    (loop_kont.unwrap().on_break)(v, ast, &restore(e), t)
                };
                let on_arm_next = |v: VirExpr,
                                   ast: Option<&Expr>,
                                   e: &HashMap<String, VirExpr>,
                                   t: &HashMap<String, Ty>| {
                    (loop_kont.unwrap().on_next)(v, ast, &restore(e), t)
                };
                let arm_lk = loop_kont.map(|_| LoopKont {
                    on_break: &on_arm_break,
                    on_next: &on_arm_next,
                });
                if let Some((cond, bindings)) =
                    self.lower_pattern_match(scrut, scrut_ty, pat, None, env, var_types)
                {
                    let mut arm_env = env.clone();
                    for (bname, bval) in bindings {
                        arm_env.insert(bname, bval);
                    }
                    let then_v = self.lower_stmts_cps(
                        &first.body,
                        &arm_env,
                        var_types,
                        default_val,
                        &on_arm_ret,
                        &on_arm_fall,
                        arm_lk.as_ref(),
                    );
                    let else_v = self.lower_match_arms_cps(
                        scrut,
                        scrut_ty,
                        rest,
                        env,
                        var_types,
                        default_val,
                        seen_bool_true,
                        seen_bool_false,
                        on_return,
                        loop_kont,
                        on_fallthrough,
                    );
                    VirExpr::ite(cond, then_v, else_v)
                } else {
                    let mut arm_env = env.clone();
                    for b in &bound_names {
                        arm_env.insert(
                            b.clone(),
                            VirExpr::Opaque(self.fresh_tmp(&format!("pat_{b}"))),
                        );
                    }
                    let then_v = self.lower_stmts_cps(
                        &first.body,
                        &arm_env,
                        var_types,
                        default_val,
                        &on_arm_ret,
                        &on_arm_fall,
                        arm_lk.as_ref(),
                    );
                    if pattern_is_irrefutable(pat, &self.consts) {
                        then_v
                    } else {
                        // Refutable but unsupported pattern: soundly model as opaque branch!
                        let else_v = self.lower_match_arms_cps(
                            scrut,
                            scrut_ty,
                            rest,
                            env,
                            var_types,
                            default_val,
                            seen_bool_true,
                            seen_bool_false,
                            on_return,
                            loop_kont,
                            on_fallthrough,
                        );
                        VirExpr::ite(self.opaque_bool("pat_match"), then_v, else_v)
                    }
                }
            }
        }
    }
}
