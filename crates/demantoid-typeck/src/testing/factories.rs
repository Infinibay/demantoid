use std::collections::{HashMap, HashSet};

use demantoid_ast::*;

use crate::{Checker, FnCtx, FnSig, Origin, StructInfo, Ty, VarInfo};

impl Checker {
    pub(crate) fn push_testing_error(&mut self, msg: impl Into<String>, span: Span) {
        let message = msg.into();
        let (code, label, help) = if (message.contains("expects `") && message.contains(", got `"))
            || (message.contains("requires ") && message.contains(", got `"))
            || (message.contains("must be ") && message.contains(", got `"))
            || (message.contains("must return ") && message.contains(", got `"))
        {
            (
                "T0001",
                "type mismatch in test/factory/mock expression",
                Some("ensure the value matches the expected type of the factory field, mock target, or expectation matcher"),
            )
        } else if message.contains("unknown expectation matcher")
            || message.contains("unknown method")
            || message.contains("no method")
            || message.contains("unknown trait")
            || message.contains("unknown factory")
            || message.contains("unknown field")
        {
            (
                "T0004",
                "unknown symbol in test/factory/mock DSL",
                Some("check the spelling of the factory, field, trait, method, or expectation matcher"),
            )
        } else if message.contains("expects 0")
            || message.contains("expects 1")
            || message.contains("expects 2")
            || message.contains("expects at least")
            || message.contains("wrong number of arguments")
            || message.contains("too many arguments")
        {
            (
                "T0005",
                "invalid argument count in test/factory/mock call",
                Some("check the required arguments for this testing DSL call"),
            )
        } else if message.contains("#[cfg(test)]") || message.contains("only allowed inside") {
            (
                "T0014",
                "test-only DSL construct used outside test context",
                Some("guard test helpers with `#[cfg(test)]` or run inside a `*_test.dm` / `*_spec.dm` file"),
            )
        } else {
            (
                "T0014",
                "invalid factory/mock/spec DSL usage",
                None,
            )
        };
        let mut diag = Diagnostic::new(message, span)
            .with_code(code)
            .with_label(label);
        if let Some(h) = help {
            diag = diag.with_help(h);
        }
        self.errors.push(diag);
    }

    // ========================================================================
    // 1. Factory Collection & Validation
    // ========================================================================

    pub(crate) fn collect_factories_in(&mut self, items: &[Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => self.collect_factories_in(&m.items),
                ItemKind::Factory(fac) => {
                    self.factories.insert(fac.name.clone(), fac.clone());
                }
                _ => {}
            }
        }
    }

    /// Resolves the inheritance chain of a factory `[root_parent, ..., child]`, checking for cycles.
    pub(crate) fn factory_chain(&mut self, name: &str, span: Span) -> Vec<FactoryDecl> {
        let mut chain = Vec::new();
        let mut seen = HashSet::new();
        let mut cur = Some(name.to_string());
        while let Some(n) = cur {
            if !seen.insert(n.clone()) {
                self.push_testing_error(
                    format!("cyclic `parent:` inheritance in factory `{name}`"),
                    span,
                );
                break;
            }
            if let Some(fac) = self.factories.get(&n).cloned() {
                cur = fac.parent.clone();
                chain.push(fac);
            } else {
                if !chain.is_empty() {
                    self.push_testing_error(
                        format!("unknown parent factory `{n}` referenced by factory `{name}`"),
                        span,
                    );
                }
                break;
            }
        }
        chain.reverse();
        chain
    }

    pub(crate) fn check_all_factories(&mut self) {
        let factory_names: Vec<String> = self.factories.keys().cloned().collect();
        for fname in factory_names {
            let Some(fac) = self.factories.get(&fname).cloned() else {
                continue;
            };
            let Some(st_info) = self.structs.get(&fac.target_struct).cloned() else {
                self.push_testing_error(
                    format!(
                        "factory `{}` targets unknown struct `{}`",
                        fac.name, fac.target_struct
                    ),
                    fac.span,
                );
                continue;
            };

            let chain = self.factory_chain(&fname, fac.span);
            for anc in &chain {
                if anc.target_struct != fac.target_struct {
                    self.push_testing_error(
                        format!(
                            "factory `{}` targets struct `{}`, incompatible with parent factory `{}` targeting `{}`",
                            fac.name, fac.target_struct, anc.name, anc.target_struct
                        ),
                        fac.span,
                    );
                }
            }

            // Collect transient parameter types across inheritance chain + traits of this factory
            let mut transient_tys: HashMap<String, Ty> = HashMap::new();
            let base_ctx = FnCtx {
                self_struct: None,
                ret_ty: Ty::Unit,
                uses_clause: None,
                in_loop: false,
                in_trusted: false,
                in_locked_block: None,
            };
            for anc in &chain {
                for tr_decl in &anc.transients {
                    let mut env = HashMap::new();
                    let (tty, _) = self.check_expr(&tr_decl.default, &mut env, &base_ctx);
                    transient_tys.insert(tr_decl.name.clone(), tty);
                }
                for ftrait in &anc.traits {
                    for tr_decl in &ftrait.transients {
                        let mut env = HashMap::new();
                        let (tty, _) = self.check_expr(&tr_decl.default, &mut env, &base_ctx);
                        transient_tys.entry(tr_decl.name.clone()).or_insert(tty);
                    }
                }
            }

            // Register a synthetic transient context struct type for typechecking `ctx.<field>`
            let ctx_struct_name = format!("__FactoryCtx_{}", fac.name);
            let ctx_fields: Vec<(String, Ty, Span)> = transient_tys
                .iter()
                .map(|(k, v)| (k.clone(), v.clone(), fac.span))
                .collect();
            self.structs.insert(
                ctx_struct_name.clone(),
                StructInfo {
                    name: ctx_struct_name.clone(),
                    is_view: false,
                    is_linear: false,
                    is_packed: false,
                    fields: ctx_fields,
                    field_map: transient_tys.clone(),
                },
            );
            let ctx_ty = Ty::Struct {
                name: ctx_struct_name,
                is_view: false,
            };

            // Validate own fields, traits, and after_build hooks
            self.check_factory_fields(&fac.name, &st_info, &fac.fields, &ctx_ty);
            self.check_factory_after_build(&st_info, &fac.after_build, &ctx_ty);
            for ftrait in &fac.traits {
                self.check_factory_fields(&fac.name, &st_info, &ftrait.fields, &ctx_ty);
                self.check_factory_after_build(&st_info, &ftrait.after_build, &ctx_ty);
            }
        }
    }

    pub(crate) fn check_factory_fields(
        &mut self,
        factory_name: &str,
        st_info: &StructInfo,
        fields: &[FactoryFieldDecl],
        ctx_ty: &Ty,
    ) {
        let base_ctx = FnCtx {
            self_struct: None,
            ret_ty: Ty::Unit,
            uses_clause: None,
            in_loop: false,
            in_trusted: false,
            in_locked_block: None,
        };
        for f in fields {
            let Some(expected_ty) = st_info.field_map.get(&f.name).cloned() else {
                self.push_testing_error(
                    format!(
                        "factory `{factory_name}` defines unknown field `{}` (not present on struct `{}`)",
                        f.name, st_info.name
                    ),
                    f.span,
                );
                continue;
            };
            match &f.kind {
                FactoryFieldKind::Expr(e) => {
                    let mut env = HashMap::new();
                    let (vty, _) =
                        self.check_expr_with_expected(e, Some(&expected_ty), &mut env, &base_ctx);
                    if !vty.can_coerce_to(&expected_ty) {
                        self.push_testing_error(
                            format!("factory `{factory_name}` field `{}` expects `{}`, got `{}`",
                                f.name, expected_ty.display_name(), vty.display_name()),
                            e.span,
                        );
                    }
                }
                FactoryFieldKind::LazyBlock(blk) => {
                    let mut env = HashMap::new();
                    if let Some(p0) = blk.params.first() {
                        env.insert(p0.clone(), VarInfo::new(ctx_ty.clone(), Origin::Param));
                    }
                    let blk_ctx = FnCtx {
                        self_struct: None,
                        ret_ty: expected_ty.clone(),
                        uses_clause: None,
                        in_loop: false,
                        in_trusted: false,
                        in_locked_block: None,
                    };
                    let vty = self.check_block_value(&blk.body, Some(&expected_ty), &mut env, &blk_ctx);
                    if !vty.can_coerce_to(&expected_ty) {
                        self.push_testing_error(
                            format!("factory `{factory_name}` lazy field `{}` expects `{}`, got `{}`",
                                f.name, expected_ty.display_name(), vty.display_name()),
                            blk.span,
                        );
                    }
                }
                FactoryFieldKind::Sequence(blk) => {
                    let mut env = HashMap::new();
                    if let Some(p0) = blk.params.first() {
                        env.insert(p0.clone(), VarInfo::new(Ty::Int64, Origin::Param));
                    }
                    if let Some(p1) = blk.params.get(1) {
                        env.insert(p1.clone(), VarInfo::new(ctx_ty.clone(), Origin::Param));
                    }
                    let blk_ctx = FnCtx {
                        self_struct: None,
                        ret_ty: expected_ty.clone(),
                        uses_clause: None,
                        in_loop: false,
                        in_trusted: false,
                        in_locked_block: None,
                    };
                    let vty = self.check_block_value(&blk.body, Some(&expected_ty), &mut env, &blk_ctx);
                    if !vty.can_coerce_to(&expected_ty) {
                        self.push_testing_error(
                            format!("factory `{factory_name}` sequence `{}` expects `{}`, got `{}`",
                                f.name, expected_ty.display_name(), vty.display_name()),
                            blk.span,
                        );
                    }
                }
            }
        }
    }

    pub(crate) fn check_factory_after_build(&mut self, st_info: &StructInfo, hooks: &[Block], ctx_ty: &Ty) {
        let target_ty = Ty::Struct {
            name: st_info.name.clone(),
            is_view: st_info.is_view,
        };
        let blk_ctx = FnCtx {
            self_struct: None,
            ret_ty: Ty::Unit,
            uses_clause: None,
            in_loop: false,
            in_trusted: false,
            in_locked_block: None,
        };
        for blk in hooks {
            let mut env = HashMap::new();
            if let Some(p0) = blk.params.first() {
                env.insert(p0.clone(), VarInfo::new(target_ty.clone(), Origin::LocalOwned));
            }
            if let Some(p1) = blk.params.get(1) {
                env.insert(p1.clone(), VarInfo::new(ctx_ty.clone(), Origin::Param));
            }
            for s in &blk.body {
                self.check_stmt(s, &mut env, &blk_ctx, false);
            }
        }
    }

    pub(crate) fn check_block_value(
        &mut self,
        stmts: &[Stmt],
        expected: Option<&Ty>,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> Ty {
        if stmts.is_empty() {
            return Ty::Unit;
        }
        let last_idx = stmts.len() - 1;
        for (i, s) in stmts.iter().enumerate() {
            if i == last_idx {
                if let StmtKind::Expr(e) = &s.kind {
                    let (t, _) = self.check_expr_with_expected(e, expected, env, ctx);
                    return t;
                }
            }
            self.check_stmt(s, env, ctx, false);
        }
        Ty::Unit
    }

    /// Checks `Factory.reset_sequences!` (parenless) and similar static accesses.
    pub(crate) fn try_check_factory_field_access(
        &mut self,
        base: &Expr,
        field: &str,
        span: Span,
    ) -> Option<(Ty, Origin, Option<FnSig>)> {
        if let ExprKind::Ident(bname) = &base.kind {
            if bname == "Factory" {
                match field {
                    "reset_sequences!" => return Some((Ty::Unit, Origin::StaticLit, None)),
                    "build" | "build_list" | "build_pair" => {
                        return Some((Ty::Unknown, Origin::StaticLit, None));
                    }
                    _ => {
                        self.push_testing_error(
                            format!("unknown method `Factory.{field}`"),
                            span,
                        );
                        return Some((Ty::Unknown, Origin::StaticLit, None));
                    }
                }
            }
        }
        None
    }

    /// Checks `Factory.build(...)`, `Factory.build_list(...)`, `Factory.build_pair(...)`,
    /// `Factory.reset_sequences!()`, and `User.factory(...)`.
    pub(crate) fn try_check_factory_call(
        &mut self,
        callee: &Expr,
        args: &[Arg],
        span: Span,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> Option<(Ty, Origin)> {
        let ExprKind::FieldAccess { base, field, .. } = &callee.kind else {
            return None;
        };
        let ExprKind::Ident(bname) = &base.kind else {
            return None;
        };

        // Case 1: `Factory.reset_sequences!()`
        if bname == "Factory" && field == "reset_sequences!" {
            if !args.is_empty() {
                self.push_testing_error(
                    "`Factory.reset_sequences!` takes 0 arguments",
                    span,
                );
            }
            return Some((Ty::Unit, Origin::StaticLit));
        }

        // Case 2: `Factory.build(Target, ...)` / `Factory.build_list(Target, count, ...)` / `Factory.build_pair(Target, ...)`
        if bname == "Factory" && matches!(field.as_str(), "build" | "build_list" | "build_pair") {
            let Some(first) = args.first() else {
                self.push_testing_error(
                    format!("`Factory.{field}` requires a factory target (struct or `:alias`)"),
                    span,
                );
                return Some((Ty::Unknown, Origin::LocalOwned));
            };
            let Some(factory_name) = Self::extract_factory_target_name(&first.value) else {
                self.push_testing_error(
                    format!(
                        "`Factory.{field}` first argument must be a struct name or `:factory_alias`"
                    ),
                    first.span,
                );
                return Some((Ty::Unknown, Origin::LocalOwned));
            };
            let rest_start = if field == "build_list" {
                let Some(cnt_arg) = args.get(1) else {
                    self.push_testing_error(
                        "`Factory.build_list` requires a count as its second argument",
                        span,
                    );
                    return Some((Ty::Unknown, Origin::LocalOwned));
                };
                let (cty, _) = self.check_expr(&cnt_arg.value, env, ctx);
                if !cty.is_numeric() && !matches!(cty, Ty::Unknown) {
                    self.push_testing_error(
                        format!("`Factory.build_list` count must be an integer, got `{}`", cty.display_name()),
                        cnt_arg.span,
                    );
                }
                2
            } else {
                1
            };
            let target_ty =
                self.check_factory_invocation(&factory_name, &args[rest_start..], span, env, ctx);
            let out_ty = match field.as_str() {
                "build" => target_ty,
                "build_list" => Ty::Array(Box::new(target_ty)),
                "build_pair" => Ty::Tuple(vec![target_ty.clone(), target_ty]),
                _ => target_ty,
            };
            return Some((out_ty, Origin::LocalOwned));
        }

        // Case 3: `User.factory(:admin, name: "Andres")` shorthand
        if field == "factory" && !env.contains_key(bname) && self.structs.contains_key(bname) {
            let target_ty = self.check_factory_invocation(bname, args, span, env, ctx);
            return Some((target_ty, Origin::LocalOwned));
        }

        None
    }

    pub(crate) fn extract_factory_target_name(expr: &Expr) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(s) | ExprKind::Symbol(s) => Some(s.clone()),
            _ => None,
        }
    }

    pub(crate) fn check_factory_invocation(
        &mut self,
        factory_name: &str,
        args: &[Arg],
        span: Span,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> Ty {
        let Some(fac) = self.factories.get(factory_name).cloned() else {
            self.push_testing_error(
                format!("unknown factory `{factory_name}` (declare with `factory {factory_name} do ... end`)"),
                span,
            );
            return Ty::Unknown;
        };
        let Some(st_info) = self.structs.get(&fac.target_struct).cloned() else {
            return Ty::Unknown;
        };

        let chain = self.factory_chain(factory_name, span);
        let mut available_traits: HashMap<String, FactoryTraitDecl> = HashMap::new();
        let mut provided_fields: HashSet<String> = HashSet::new();
        let mut transient_tys: HashMap<String, Ty> = HashMap::new();

        if let Some(ctx_st) = self.structs.get(&format!("__FactoryCtx_{}", fac.name)) {
            transient_tys = ctx_st.field_map.clone();
        }
        for anc in &chain {
            for f in &anc.fields {
                provided_fields.insert(f.name.clone());
            }
            for tr in &anc.traits {
                available_traits.insert(tr.name.clone(), tr.clone());
            }
        }

        let mut caller_overrides: HashSet<String> = HashSet::new();
        for arg in args {
            if let Some(ref aname) = arg.name {
                caller_overrides.insert(aname.clone());
                if let Some(expected_ty) = st_info.field_map.get(aname).cloned() {
                    let (vty, _) = self.check_expr_with_expected(
                        &arg.value,
                        Some(&expected_ty),
                        env,
                        ctx,
                    );
                    if !vty.can_coerce_to(&expected_ty) {
                        self.push_testing_error(
                            format!("factory `{factory_name}` override `{aname}` expects `{}`, got `{}`", expected_ty.display_name(), vty.display_name()),
                            arg.span,
                        );
                    }
                } else if let Some(expected_ty) = transient_tys.get(aname).cloned() {
                    let (vty, _) = self.check_expr_with_expected(
                        &arg.value,
                        Some(&expected_ty),
                        env,
                        ctx,
                    );
                    if !vty.can_coerce_to(&expected_ty) {
                        self.push_testing_error(
                            format!("factory `{factory_name}` transient `{aname}` expects `{}`, got `{}`", expected_ty.display_name(), vty.display_name()),
                            arg.span,
                        );
                    }
                } else {
                    self.push_testing_error(
                        format!(
                            "factory `{factory_name}` has no field or transient parameter `{aname}` on struct `{}`",
                            st_info.name
                        ),
                        arg.span,
                    );
                }
            } else if let ExprKind::Symbol(tname) = &arg.value.kind {
                if let Some(tr) = available_traits.get(tname) {
                    for f in &tr.fields {
                        provided_fields.insert(f.name.clone());
                    }
                } else {
                    self.push_testing_error(
                        format!("factory `{factory_name}` has no trait `:{tname}`"),
                        arg.span,
                    );
                }
            } else {
                self.push_testing_error(
                    format!(
                        "factory `{factory_name}` arguments must be trait symbols (`:trait`) or named overrides (`field: value`)"
                    ),
                    arg.span,
                );
            }
        }

        // Verify all struct fields are covered
        for (fname, _, _) in &st_info.fields {
            if !provided_fields.contains(fname) && !caller_overrides.contains(fname) {
                self.push_testing_error(
                    format!(
                        "factory `{factory_name}` is missing required field `{fname}` of struct `{}`",
                        st_info.name
                    ),
                    span,
                );
            }
        }

        Ty::Struct {
            name: st_info.name,
            is_view: st_info.is_view,
        }
    }
}
