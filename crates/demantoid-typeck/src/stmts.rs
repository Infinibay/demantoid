use std::collections::{HashMap, HashSet};

use demantoid_ast::*;

use crate::{Checker, FnCtx, Origin, Ty, VarInfo, MAX_TYPECK_DEPTH};

impl Checker {
    // ==================== Function Bodies & MVS / Ownership / View Escape / no_alloc ====================

    pub(crate) fn check_items_bodies(&mut self, items: &[Item], self_struct: Option<&str>) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => {
                    let prev_no_alloc = self.no_alloc;
                    if m.directives.iter().any(|d| {
                        matches!(d, Directive::NoAlloc { .. } | Directive::Freestanding { .. })
                    }) {
                        self.no_alloc = true;
                    }
                    self.check_items_bodies(&m.items, None);
                    self.no_alloc = prev_no_alloc;
                }
                ItemKind::Const(c) => {
                    let declared = self.resolve_type(&c.ty);
                    let mut env = HashMap::new();
                    let ctx = FnCtx {
                        self_struct: None,
                        ret_ty: declared.clone(),
                        uses_clause: None,
                        in_loop: false,
                        in_trusted: false,
                        in_locked_block: None,
                    };
                    let (vty, _) = self.check_expr(&c.value, &mut env, &ctx);
                    if !vty.can_coerce_to(&declared) {
                        self.errors.push(Self::type_mismatch_diag(
                            format!(
                                "type mismatch in const `{}`: expected `{declared:?}`, found `{vty:?}`",
                                c.name
                            ),
                            &declared,
                            &vty,
                            c.value.span,
                        ));
                    }
                }
                ItemKind::Static(s) => {
                    let declared = self.resolve_type(&s.ty);
                    if let Some(ref val) = s.value {
                        let mut env = HashMap::new();
                        let ctx = FnCtx {
                            self_struct: None,
                            ret_ty: declared.clone(),
                            uses_clause: None,
                            in_loop: false,
                            in_trusted: false,
                            in_locked_block: None,
                        };
                        let (vty, _) = self.check_expr(val, &mut env, &ctx);
                        if !vty.can_coerce_to(&declared) {
                            self.errors.push(Self::type_mismatch_diag(
                                format!(
                                    "type mismatch in static `{}`: expected `{declared:?}`, found `{vty:?}`",
                                    s.name
                                ),
                                &declared,
                                &vty,
                                val.span,
                            ));
                        }
                    }
                }
                ItemKind::Fn(f) => {
                    let prev_no_alloc = self.no_alloc;
                    let is_no_alloc_hook = item.attrs.iter().chain(f.attrs.iter()).any(|a| {
                        matches!(
                            a.name.as_str(),
                            "alloc" | "free" | "realloc" | "oom_handler" | "panic_handler"
                        )
                    });
                    if is_no_alloc_hook {
                        self.no_alloc = true;
                    }
                    self.check_fn_body(f, self_struct);
                    self.no_alloc = prev_no_alloc;
                }
                ItemKind::Trait(tr) => {
                    let prev_tp = self.push_generic_params(&tr.generics);
                    self.active_type_params.insert("Self".to_string());
                    for m in &tr.methods {
                        if m.body.is_some() {
                            self.check_fn_body(m, Some(&tr.name));
                        }
                    }
                    self.restore_generic_params(prev_tp);
                }
                ItemKind::Impl(im) => {
                    let prev_tp = self.push_generic_params(&im.generics);
                    self.active_type_params.insert("Self".to_string());
                    let target = Self::canonical_builtin_type_name(&self.type_name(&im.target_ty));
                    for m in &im.methods {
                        self.check_fn_body(m, Some(&target));
                    }
                    self.restore_generic_params(prev_tp);
                }
                ItemKind::Extend(ex) => {
                    let target = Self::canonical_builtin_type_name(&self.type_name(&ex.target_ty));
                    for m in &ex.methods {
                        self.check_fn_body(m, Some(&target));
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) fn check_fn_body(&mut self, f: &FnDecl, self_struct: Option<&str>) {
        let prev_tp = self.push_generic_params(&f.generics);
        let prev_no_alloc = self.no_alloc;
        if f.modifiers.is_gpu {
            self.no_alloc = true;
        }

        let mut env: HashMap<String, VarInfo> = HashMap::new();
        let mut uses_clause: Option<HashMap<String, bool>> = None; // field -> is_mut

        for p in &f.params {
            if let Param::Uses { items, .. } = p {
                let mut map = HashMap::new();
                for u in items {
                    if let Some(sname) = self_struct {
                        if let Some(st) = self.structs.get(sname) {
                            if !st.field_map.contains_key(&u.field) {
                                let mut diag = Diagnostic::new(
                                    format!(
                                        "unknown field `@{}` in `uses(...)` clause on struct `{sname}`",
                                        u.field
                                    ),
                                    u.span,
                                )
                                .with_code("T0003")
                                .with_label(format!("no field `@{}` on `{sname}`", u.field));
                                if let Some(cand) = Self::closest_match(
                                    &u.field,
                                    st.field_map.keys().map(String::as_str),
                                ) {
                                    diag = diag.with_help(format!("did you mean `@{cand}`?"));
                                }
                                self.errors.push(diag);
                            }
                        }
                    }
                    map.insert(u.field.clone(), u.is_mut);
                }
                uses_clause = Some(map);
            }
        }

        if let Some(sname) = self_struct {
            let self_ty = match sname {
                "Int128" => Ty::Int128,
                "I128" if !self.structs.contains_key("I128") => Ty::Int128,
                "Int" | "Int64" | "I64" => Ty::Int64,
                "Int32" | "I32" => Ty::Int32,
                "Int16" | "I16" => Ty::Int16,
                "Int8" | "I8" => Ty::Int8,
                "UInt128" => Ty::UInt128,
                "U128" if !self.structs.contains_key("U128") => Ty::UInt128,
                "UInt" | "UInt64" | "U64" | "Size" | "USize" => Ty::UInt64,
                "UInt32" | "U32" => Ty::UInt32,
                "UInt16" | "U16" => Ty::UInt16,
                "UInt8" | "U8" | "Byte" => Ty::UInt8,
                "Float" | "Float64" | "F64" => Ty::Float64,
                "Float32" | "F32" => Ty::Float32,
                "Float16" | "F16" => Ty::Float16,
                "BFloat16" | "BF16" => Ty::BFloat16,
                "Float8E4M3" | "F8E4M3" | "FP8" => Ty::Float8E4M3,
                "Float8E5M2" | "F8E5M2" => Ty::Float8E5M2,
                "Float4E2M1" | "F4E2M1" | "FP4" => Ty::Float4E2M1,
                "Float4x2" | "FP4x2" => Ty::Float4x2,
                "Bool" => Ty::Bool,
                "Char" => Ty::Char,
                "String" => Ty::String,
                "Str" | "StrView" => Ty::Str,
                "Bytes" => Ty::Bytes,
                _ => {
                    if self.traits.contains_key(sname) && !self.structs.contains_key(sname) {
                        Ty::Trait(sname.to_string())
                    } else if self.enums.contains_key(sname) && !self.structs.contains_key(sname) {
                        Ty::Enum(sname.to_string())
                    } else {
                        let is_view = self.structs.get(sname).is_some_and(|st| st.is_view);
                        Ty::Struct {
                            name: sname.to_string(),
                            is_view,
                        }
                    }
                }
            };
            env.insert("self".to_string(), VarInfo::new(self_ty, Origin::Param));
        }

        let ret_ty = f
            .ret
            .as_ref()
            .map(|r| self.resolve_type(&r.ty))
            .unwrap_or(Ty::Unit);

        let ctx = FnCtx {
            self_struct: self_struct.map(|s| s.to_string()),
            ret_ty: ret_ty.clone(),
            uses_clause,
            in_loop: false,
            in_trusted: f.modifiers.trusted_reason.is_some(),
            in_locked_block: None,
        };

        for p in &f.params {
            if let Param::Regular {
                mode,
                name,
                ty,
                default,
                ..
            } = p
            {
                let rty = self.resolve_type(ty);
                if let Some(def_expr) = default {
                    let (dty, _) = self.check_expr(def_expr, &mut env, &ctx);
                    if !dty.can_coerce_to(&rty) {
                        let dty_s = dty.display_name();
                        let rty_s = rty.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "default value for parameter `{name}` has type `{dty_s}`, expected `{rty_s}`"
                                ),
                                def_expr.span,
                            )
                            .with_code("T0001")
                            .with_label(format!("expected `{rty_s}`, found `{dty_s}`"))
                            .with_help(format!("change the default value for `{name}` to type `{rty_s}`")),
                        );
                    }
                }
                let is_immutable = *mode == ParamMode::Borrow;
                let mut vi = VarInfo::new_param(rty.clone(), is_immutable);
                if *mode == ParamMode::Take && self.is_ty_linear(&rty) {
                    vi.linear_obligation = true;
                    vi.def_span = Some(f.span);
                }
                env.insert(name.clone(), vi);
            }
        }

        let Some(body) = &f.body else {
            self.restore_generic_params(prev_tp);
            self.no_alloc = prev_no_alloc;
            return;
        };

        match body {
            FnBody::Expr(expr) => {
                let expected = if matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                    None
                } else {
                    Some(&ctx.ret_ty)
                };
                let (ty, origin) = self.check_expr_with_expected(expr, expected, &mut env, &ctx);
                if !matches!(ctx.ret_ty, Ty::Unit) {
                    self.mark_linear_consumed_if_ident(expr, &mut env);
                }
                self.check_return_safety(&ty, origin, expr.span, &ctx);
                self.check_unconsumed_linears(&env, None, expr.span);
            }
            FnBody::Block(stmts) => {
                let len = stmts.len();
                for (idx, stmt) in stmts.iter().enumerate() {
                    let is_tail = idx + 1 == len;
                    self.check_stmt(stmt, &mut env, &ctx, is_tail);
                }
                if !Self::stmts_always_return(stmts) {
                    self.check_unconsumed_linears(&env, None, f.span);
                }
            }
        }
        self.restore_generic_params(prev_tp);
        self.no_alloc = prev_no_alloc;
    }

    pub(crate) fn check_return_safety(&mut self, ty: &Ty, origin: Origin, span: Span, ctx: &FnCtx) {
        if ctx.ret_ty.is_view()
            && origin == Origin::LocalOwned
            && (ty.is_view() || matches!(ty.base_ty(), Ty::String | Ty::Unknown))
        {
            self.errors.push(
                Diagnostic::new(
                    "cannot return second-class view derived from a local variable dropped at end of scope (MVS view escape rule); return owned `String`/struct or borrow from a parameter",
                    span,
                )
                .with_code("M0005")
                .with_label("view derived from local variable cannot escape this function")
                .with_help("return an owned `String` (`.to_string`) or return a view borrowed from a function parameter"),
            );
        }
        if !matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) && !ty.can_coerce_to(&ctx.ret_ty) {
            self.errors.push(Self::type_mismatch_diag(
                format!(
                    "return type mismatch: expected `{:?}`, found `{ty:?}`",
                    ctx.ret_ty
                ),
                &ctx.ret_ty,
                ty,
                span,
            ));
        }
    }

    pub(crate) fn merge_origin(a: Origin, b: Origin) -> Origin {
        if a == Origin::LocalOwned || b == Origin::LocalOwned {
            Origin::LocalOwned
        } else if a == Origin::Param || b == Origin::Param {
            Origin::Param
        } else {
            Origin::StaticLit
        }
    }

    pub(crate) fn check_stmt(&mut self, stmt: &Stmt, env: &mut HashMap<String, VarInfo>, ctx: &FnCtx, is_tail: bool) {
        if self.depth >= MAX_TYPECK_DEPTH {
            if !self.depth_exceeded {
                self.depth_exceeded = true;
                self.errors.push(
                    Diagnostic::new(
                        format!("maximum nesting depth ({MAX_TYPECK_DEPTH}) exceeded during type checking"),
                        stmt.span,
                    )
                    .with_code("T0012")
                    .with_label("statement nesting is too deep")
                    .with_help("extract deeply nested blocks into helper functions"),
                );
            }
            return;
        }
        self.depth += 1;
        self.check_stmt_inner(stmt, env, ctx, is_tail);
        self.depth -= 1;
    }

    pub(crate) fn check_stmt_inner(&mut self, stmt: &Stmt, env: &mut HashMap<String, VarInfo>, ctx: &FnCtx, is_tail: bool) {
        match &stmt.kind {
            StmtKind::Expr(expr) => {
                let expected = if is_tail && !matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                    Some(&ctx.ret_ty)
                } else {
                    None
                };
                let (ty, origin) = self.check_expr_with_expected(expr, expected, env, ctx);
                if is_tail && !matches!(ctx.ret_ty, Ty::Unit) {
                    self.mark_linear_consumed_if_ident(expr, env);
                    self.check_return_safety(&ty, origin, expr.span, ctx);
                } else if !is_tail && self.is_ty_linear(&ty) {
                    let ty_s = ty.display_name();
                    self.errors.push(
                        Diagnostic::new(
                            format!("linear view value of type `{ty_s}` is discarded without being consumed"),
                            expr.span,
                        )
                        .with_code("M0042")
                        .with_label(format!("unconsumed `linear view struct` value `{ty_s}`"))
                        .with_help("bind the linear view to a variable and pass it to a consuming `take` function, or return it"),
                    );
                }
                // Control-flow Option[T] narrowing after diverging `if` guards:
                // e.g. `if x == nil; return 0; end` narrows `x` for the rest of the block!
                if let ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                } = &expr.kind
                {
                    if elsifs.is_empty() {
                        if let IfCond::Expr(cond_e) = cond.as_ref() {
                            if else_branch.is_none() && Self::stmts_always_diverge(then_branch) {
                                for name in Self::extract_narrowings_when_false(cond_e) {
                                    Self::narrow_var_to_inner(env, &name);
                                }
                            } else if let Some(eb) = else_branch {
                                if Self::stmts_always_diverge(eb)
                                    && !Self::stmts_always_diverge(then_branch)
                                {
                                    for name in Self::extract_narrowings_when_true(cond_e) {
                                        if !Self::stmts_assign_var(then_branch, &name) {
                                            Self::narrow_var_to_inner(env, &name);
                                        }
                                    }
                                } else if Self::stmts_always_diverge(then_branch)
                                    && !Self::stmts_always_diverge(eb)
                                {
                                    for name in Self::extract_narrowings_when_false(cond_e) {
                                        if !Self::stmts_assign_var(eb, &name) {
                                            Self::narrow_var_to_inner(env, &name);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            StmtKind::TypedLet { name, ty, value } => {
                let declared = self.resolve_type(ty);
                let (val_ty, origin) =
                    self.check_expr_with_expected(value, Some(&declared), env, ctx);
                self.mark_linear_consumed_if_ident(value, env);
                if let Some(existing) = env.get(name) {
                    if existing.linear_obligation && !existing.moved {
                        let ty_s = existing.ty.display_name();
                        let mut diag = Diagnostic::new(
                            format!("cannot overwrite unconsumed linear view `{name}` of type `{ty_s}`"),
                            stmt.span,
                        )
                        .with_code("M0042")
                        .with_label(format!("`{name}` has not been consumed yet"))
                        .with_help(format!("consume `{name}` before rebinding it"));
                        if let Some(sp) = existing.def_span {
                            diag = diag.with_secondary_label(sp, "linear view created here");
                        }
                        self.errors.push(diag);
                    }
                }
                if !val_ty.can_coerce_to(&declared) {
                    self.errors.push(Self::type_mismatch_diag(
                        format!("type mismatch in binding `{name}`: expected `{declared:?}`, found `{val_ty:?}`"),
                        &declared,
                        &val_ty,
                        value.span,
                    ));
                }
                let final_origin = if declared.is_copy() && !declared.is_view() {
                    Origin::StaticLit
                } else if declared.is_view() {
                    origin
                } else {
                    Origin::LocalOwned
                };
                let cursor_root = if Self::ty_has_pool_cursor(&declared) {
                    Self::extract_cursor_pool_root(value, env)
                } else {
                    None
                };
                let is_lin = self.is_ty_linear(&declared);
                let mut vi = VarInfo::new(declared, final_origin);
                vi.cursor_pool_root = cursor_root;
                if is_lin {
                    vi.linear_obligation = true;
                    vi.def_span = Some(stmt.span);
                }
                env.insert(name.clone(), vi);
            }
            StmtKind::Assign { target, op, value } => {
                // Propagate the LHS variable/field type as expected type for unsuffixed literals
                // and empty collections (`energia -= 10`, `x = []`, `@count = 0`).
                let lhs_expected: Option<Ty> = match target {
                    AssignTarget::Expr(lhs) => match &lhs.kind {
                        ExprKind::Ident(name) => env
                            .get(name)
                            .map(|i| i.ty.clone())
                            .or_else(|| self.statics.get(name).map(|(t, _)| t.clone())),
                        ExprKind::FieldRef(field) => ctx
                            .self_struct
                            .as_ref()
                            .and_then(|s| self.structs.get(s))
                            .and_then(|st| st.field_map.get(field))
                            .cloned(),
                        _ => None,
                    },
                    _ => None,
                };
                let (val_ty, origin) =
                    self.check_expr_with_expected(value, lhs_expected.as_ref(), env, ctx);
                if *op == AssignOp::CoalesceAssign {
                    match target {
                        AssignTarget::Expr(lhs) => match &lhs.kind {
                            ExprKind::Ident(name) => {
                                if let Some(info) = env.get(name).cloned() {
                                    let slot_ty = info
                                        .original_option_ty
                                        .clone()
                                        .unwrap_or_else(|| info.ty.clone());
                                    match slot_ty.base_ty() {
                                        Ty::Option(inner) => {
                                            if !val_ty.can_coerce_to(&slot_ty) {
                                                let inner_s = inner.display_name();
                                                let slot_s = slot_ty.display_name();
                                                let val_s = val_ty.display_name();
                                                self.errors.push(
                                                    Diagnostic::new(
                                                        format!(
                                                            "type mismatch in `??=` for `{name}`: expected `{inner_s}` or `{slot_s}`, found `{val_s}`"
                                                        ),
                                                        value.span,
                                                    )
                                                    .with_code("T0001")
                                                    .with_label(format!("expected `{inner_s}` or `{slot_s}`, found `{val_s}`"))
                                                    .with_help(format!("provide a fallback of type `{inner_s}` or `{slot_s}`")),
                                                );
                                            }
                                            let refined_ty = if matches!(inner.as_ref(), Ty::Unknown) {
                                                match &val_ty {
                                                    Ty::Option(_) => val_ty.clone(),
                                                    other => Ty::Option(Box::new(other.clone())),
                                                }
                                            } else {
                                                slot_ty
                                            };
                                            env.insert(
                                                name.clone(),
                                                VarInfo::new(
                                                    refined_ty,
                                                    Self::merge_origin(info.origin, origin),
                                                ),
                                            );
                                        }
                                        Ty::Unknown | Ty::TypeParam(_) => {
                                            let refined_ty = match &val_ty {
                                                Ty::Option(_) => val_ty.clone(),
                                                other => Ty::Option(Box::new(other.clone())),
                                            };
                                            env.insert(
                                                name.clone(),
                                                VarInfo::new(
                                                    refined_ty,
                                                    Self::merge_origin(info.origin, origin),
                                                ),
                                            );
                                        }
                                        other => {
                                            let other_s = other.display_name();
                                            self.errors.push(
                                                Diagnostic::new(
                                                    format!(
                                                        "operator `??=` requires an `Option[T]` target, found `{other_s}`"
                                                    ),
                                                    lhs.span,
                                                )
                                                .with_code("T0008")
                                                .with_label(format!("expected `Option[T]`, found `{other_s}`"))
                                                .with_help("use `=` for non-optional variables, or declare this variable as `Option[T]`"),
                                            );
                                        }
                                    }
                                } else {
                                    let mut diag = Diagnostic::new(
                                        format!("cannot apply `??=` to undefined variable `{name}`"),
                                        lhs.span,
                                    )
                                    .with_code("T0002")
                                    .with_label(format!("`{name}` is not defined in this scope"));
                                    if let Some(cand) =
                                        Self::closest_match(name, env.keys().map(String::as_str))
                                    {
                                        diag = diag.with_help(format!("did you mean `{cand}`?"));
                                    }
                                    self.errors.push(diag);
                                }
                            }
                            ExprKind::FieldRef(field) => {
                                self.check_field_access_uses(field, true, lhs.span, ctx);
                                if let Some(st_name) = &ctx.self_struct {
                                    if let Some(fty) = self
                                        .structs
                                        .get(st_name)
                                        .and_then(|st| st.field_map.get(field))
                                        .cloned()
                                    {
                                        match fty.base_ty() {
                                            Ty::Option(_) | Ty::Unknown | Ty::TypeParam(_) => {
                                                if !val_ty.can_coerce_to(&fty) {
                                                    let fty_s = fty.display_name();
                                                    let val_s = val_ty.display_name();
                                                    self.errors.push(
                                                        Diagnostic::new(
                                                            format!(
                                                                "type mismatch in `??=` for `@{field}`: expected `{fty_s}`, found `{val_s}`"
                                                            ),
                                                            value.span,
                                                        )
                                                        .with_code("T0001")
                                                        .with_label(format!("expected `{fty_s}`, found `{val_s}`")),
                                                    );
                                                }
                                            }
                                            other => {
                                                let other_s = other.display_name();
                                                self.errors.push(
                                                    Diagnostic::new(
                                                        format!(
                                                            "operator `??=` requires an `Option[T]` target, found `{other_s}`"
                                                        ),
                                                        lhs.span,
                                                    )
                                                    .with_code("T0008")
                                                    .with_label(format!("expected `Option[T]`, found `{other_s}`")),
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                            _ => {
                                let (lhs_ty, _) = self.check_expr(lhs, env, ctx);
                                match lhs_ty.base_ty() {
                                    Ty::Option(_) | Ty::Unknown | Ty::TypeParam(_) => {
                                        if !val_ty.can_coerce_to(&lhs_ty) {
                                            let lhs_s = lhs_ty.display_name();
                                            let val_s = val_ty.display_name();
                                            self.errors.push(
                                                Diagnostic::new(
                                                    format!(
                                                        "type mismatch in `??=`: expected `{lhs_s}`, found `{val_s}`"
                                                    ),
                                                    value.span,
                                                )
                                                .with_code("T0001")
                                                .with_label(format!("expected `{lhs_s}`, found `{val_s}`")),
                                            );
                                        }
                                    }
                                    other => {
                                        let other_s = other.display_name();
                                        self.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "operator `??=` requires an `Option[T]` target, found `{other_s}`"
                                                ),
                                                lhs.span,
                                            )
                                            .with_code("T0008")
                                            .with_label(format!("expected `Option[T]`, found `{other_s}`")),
                                        );
                                    }
                                }
                            }
                        },
                        _ => {
                            self.errors.push(
                                Diagnostic::new(
                                    "operator `??=` requires a single assignable target",
                                    stmt.span,
                                )
                                .with_code("T0008")
                                .with_label("cannot use `??=` with destructuring assignment")
                                .with_help("apply `??=` to a single variable or `@field`"),
                            );
                        }
                    }
                    return;
                }

                match target {
                    AssignTarget::Tuple(names) => {
                        if let Ty::Tuple(ts) = &val_ty {
                            if ts.len() != names.len() {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "tuple assignment arity mismatch: {} target(s) on LHS, but {} value(s) on RHS",
                                            names.len(),
                                            ts.len()
                                        ),
                                        stmt.span,
                                    )
                                    .with_code("T0005")
                                    .with_label(format!("expected {} target(s), found {}", ts.len(), names.len()))
                                    .with_help("match the number of variables on the left side with the tuple elements (use `_` to ignore values)"),
                                );
                            }
                        }
                        for (idx, name) in names.iter().enumerate() {
                            if name == "_" {
                                continue;
                            }
                            let elem_ty = match &val_ty {
                                Ty::Tuple(ts) => ts.get(idx).cloned().unwrap_or(Ty::Unknown),
                                _ => Ty::Unknown,
                            };
                            let elem_origin = if elem_ty.is_copy() && !elem_ty.is_view() {
                                Origin::StaticLit
                            } else if elem_ty.is_view() || matches!(elem_ty, Ty::Unknown) {
                                origin
                            } else {
                                Origin::LocalOwned
                            };
                            self.assign_ident_in_env(env, name, elem_ty, elem_origin, value.span);
                        }
                    }
                    AssignTarget::Expr(lhs) => {
                        match (&lhs.kind, op) {
                            (ExprKind::Ident(name), AssignOp::Assign) => {
                                if !env.contains_key(name) {
                                    if let Some((sty, is_mut)) = self.statics.get(name).cloned() {
                                        if !is_mut {
                                            self.errors.push(
                                                Diagnostic::new(
                                                    format!(
                                                        "cannot assign to immutable `static` `{name}`"
                                                    ),
                                                    lhs.span,
                                                )
                                                .with_code("K0007")
                                                .with_help(
                                                    "declare as `static mut` or use interior mutability (`Atomic*` / `SpinLock[T]`)",
                                                ),
                                            );
                                        } else if !ctx.in_trusted {
                                            self.errors.push(
                                                Diagnostic::new(
                                                    format!(
                                                        "mutating `static mut` `{name}` requires a `trusted(reason: \"...\")` block"
                                                    ),
                                                    lhs.span,
                                                )
                                                .with_code("K0006"),
                                            );
                                        }
                                        if !val_ty.can_coerce_to(&sty) {
                                            self.errors.push(Self::type_mismatch_diag(
                                                format!(
                                                    "type mismatch assigning to static `{name}`: expected `{}`, found `{}`",
                                                    sty.display_name(),
                                                    val_ty.display_name()
                                                ),
                                                &sty,
                                                &val_ty,
                                                value.span,
                                            ));
                                        }
                                        return;
                                    }
                                }
                                let var_origin = if val_ty.is_copy() && !val_ty.is_view() {
                                    Origin::StaticLit
                                } else if val_ty.is_view() || matches!(val_ty, Ty::Unknown) {
                                    origin
                                } else {
                                    Origin::LocalOwned
                                };
                                let cursor_root = if Self::ty_has_pool_cursor(&val_ty) {
                                    Self::extract_cursor_pool_root(value, env)
                                } else {
                                    None
                                };
                                self.mark_linear_consumed_if_ident(value, env);
                                self.assign_ident_in_env(env, name, val_ty, var_origin, value.span);
                                if let Some(info) = env.get_mut(name) {
                                    info.cursor_pool_root = cursor_root;
                                    info.invalidated_span = None;
                                }
                            }
                            (ExprKind::Ident(name), _) if !env.contains_key(name) && self.statics.contains_key(name) => {
                                if let Some((sty, is_mut)) = self.statics.get(name).cloned() {
                                    if !is_mut {
                                        self.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "cannot assign to immutable `static` `{name}`"
                                                ),
                                                lhs.span,
                                            )
                                            .with_code("K0007")
                                            .with_help(
                                                "declare as `static mut` or use interior mutability (`Atomic*` / `SpinLock[T]`)",
                                            ),
                                        );
                                    } else if !ctx.in_trusted {
                                        self.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "mutating `static mut` `{name}` requires a `trusted(reason: \"...\")` block"
                                                ),
                                                lhs.span,
                                            )
                                            .with_code("K0006"),
                                        );
                                    }
                                    self.check_compound_assign_op(*op, &sty, &val_ty, value.span);
                                }
                            }
                            (
                                ExprKind::Unary {
                                    op: UnaryOp::Mut,
                                    expr: inner,
                                },
                                AssignOp::Assign,
                            ) if matches!(&inner.kind, ExprKind::Ident(_)) => {
                                if let ExprKind::Ident(name) = &inner.kind {
                                    let var_origin = if val_ty.is_copy() && !val_ty.is_view() {
                                        Origin::StaticLit
                                    } else if val_ty.is_view() || matches!(val_ty, Ty::Unknown) {
                                        origin
                                    } else {
                                        Origin::LocalOwned
                                    };
                                    self.assign_ident_in_env(
                                        env,
                                        name,
                                        val_ty,
                                        var_origin,
                                        value.span,
                                    );
                                }
                            }
                            (ExprKind::FieldRef(field), _) => {
                                self.check_field_access_uses(field, true, lhs.span, ctx);
                                if let Some(fty) = ctx
                                    .self_struct
                                    .as_ref()
                                    .and_then(|s| self.structs.get(s))
                                    .and_then(|st| st.field_map.get(field))
                                    .cloned()
                                {
                                    if *op == AssignOp::Assign {
                                        if !val_ty.can_coerce_to(&fty) {
                                            let fty_s = fty.display_name();
                                            let val_s = val_ty.display_name();
                                            self.errors.push(
                                                Diagnostic::new(
                                                    format!(
                                                        "type mismatch in assignment to `@{field}`: expected `{fty_s}`, found `{val_s}`"
                                                    ),
                                                    value.span,
                                                )
                                                .with_code("T0001")
                                                .with_label(format!("expected `{fty_s}`, found `{val_s}`")),
                                            );
                                        }
                                    } else {
                                        self.check_compound_assign_op(
                                            *op,
                                            &fty,
                                            &val_ty,
                                            value.span,
                                        );
                                    }
                                }
                            }
                            _ => {
                                if let Some(root_field) = Self::extract_root_field_ref(lhs) {
                                    self.check_field_access_uses(root_field, true, lhs.span, ctx);
                                }
                                if let Some(proot) = Self::extract_root_key(lhs) {
                                    Self::invalidate_pool_cursors(&proot, lhs.span, env);
                                    if !proot.starts_with('@') {
                                        if let Some(info) = env.get(&proot) {
                                            if matches!(info.ty.base_ty(), Ty::Shared(_)) {
                                                self.errors.push(
                                                    Diagnostic::new(
                                                        format!(
                                                            "cannot mutate through immutable `Shared` binding `{proot}` (acyclic ARC is strictly read-only to prevent reference cycles)"
                                                        ),
                                                        lhs.span,
                                                    )
                                                    .with_code("M0002")
                                                    .with_label(format!("`{proot}` is an immutable `Shared[T]`"))
                                                    .with_help("extract an owned copy via `.get`, or use `Locked[T]` (`std.sync.mutex`) for shared mutable state"),
                                                );
                                            }
                                        }
                                    }
                                }
                                let mut handled_index_mut = false;
                                if *op == AssignOp::Assign {
                                    if let ExprKind::Index { base, index } = &lhs.kind {
                                        let (bty, _) = self.check_expr(base, env, ctx);
                                        let (ity, _) = self.check_expr(index, env, ctx);
                                        if matches!(bty.base_ty(), Ty::Struct { .. }) {
                                            if let Some(sig) = self
                                                .resolve_operator_method(&bty, "index_set!")
                                                .or_else(|| self.resolve_operator_method(&bty, "set!"))
                                            {
                                                if let Some(root) = Self::extract_root_ident(base) {
                                                    if let Some(info) = env.get(root) {
                                                        if info.is_immutable_param {
                                                            self.errors.push(
                                                                Diagnostic::new(
                                                                    format!(
                                                                        "cannot mutate immutable parameter `{root}` via index assignment (`index_set!`); declare parameter as `mut {root}`"
                                                                    ),
                                                                    lhs.span,
                                                                )
                                                                .with_code("M0002")
                                                                .with_label(format!("`{root}` is an immutable parameter"))
                                                                .with_help(format!("declare the parameter as `mut {root}`")),
                                                            );
                                                        }
                                                    }
                                                }
                                                if let Some((_, _, kty)) = sig.params.first() {
                                                    if !ity.can_coerce_to(kty)
                                                        && !kty.is_unresolved()
                                                        && !ity.is_unresolved()
                                                    {
                                                        let bty_s = bty.display_name();
                                                        let kty_s = kty.display_name();
                                                        let ity_s = ity.display_name();
                                                        self.errors.push(
                                                            Diagnostic::new(
                                                                format!(
                                                                    "index assignment key mismatch on `{bty_s}`: expected `{kty_s}`, found `{ity_s}`"
                                                                ),
                                                                index.span,
                                                            )
                                                            .with_code("T0001")
                                                            .with_label(format!("expected key type `{kty_s}`, found `{ity_s}`")),
                                                        );
                                                    }
                                                }
                                                if let Some((_, _, vty)) = sig.params.get(1) {
                                                    if !val_ty.can_coerce_to(vty)
                                                        && !vty.is_unresolved()
                                                        && !val_ty.is_unresolved()
                                                    {
                                                        let bty_s = bty.display_name();
                                                        let vty_s = vty.display_name();
                                                        let val_s = val_ty.display_name();
                                                        self.errors.push(
                                                            Diagnostic::new(
                                                                format!(
                                                                    "index assignment value mismatch on `{bty_s}`: expected `{vty_s}`, found `{val_s}`"
                                                                ),
                                                                value.span,
                                                            )
                                                            .with_code("T0001")
                                                            .with_label(format!("expected value type `{vty_s}`, found `{val_s}`")),
                                                        );
                                                    }
                                                }
                                                handled_index_mut = true;
                                            }
                                        }
                                    }
                                }
                                if !handled_index_mut {
                                    let (lhs_ty, _) = self.check_expr(lhs, env, ctx);
                                    if *op == AssignOp::Assign {
                                        if !matches!(lhs_ty, Ty::Unknown) && !val_ty.can_coerce_to(&lhs_ty) {
                                            let lhs_s = lhs_ty.display_name();
                                            let val_s = val_ty.display_name();
                                            self.errors.push(
                                                Diagnostic::new(
                                                    format!(
                                                        "type mismatch in assignment: expected `{lhs_s}`, found `{val_s}`"
                                                    ),
                                                    value.span,
                                                )
                                                .with_code("T0001")
                                                .with_label(format!("expected `{lhs_s}`, found `{val_s}`")),
                                            );
                                        }
                                    } else {
                                        self.check_compound_assign_op(*op, &lhs_ty, &val_ty, value.span);
                                    }
                                }
                            }
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        if let Ty::Tuple(ts) = &val_ty {
                            if ts.len() != targets.len() {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "multi-assignment arity mismatch: {} target(s) on LHS, but {} value(s) on RHS",
                                            targets.len(),
                                            ts.len()
                                        ),
                                        stmt.span,
                                    )
                                    .with_code("T0005")
                                    .with_label(format!("expected {} target(s), found {}", ts.len(), targets.len()))
                                    .with_help("ensure the number of assignment targets matches the tuple on the right-hand side"),
                                );
                            }
                        }
                        for (idx, t) in targets.iter().enumerate() {
                            let elem_ty = match &val_ty {
                                Ty::Tuple(ts) => ts.get(idx).cloned().unwrap_or(Ty::Unknown),
                                _ => Ty::Unknown,
                            };
                            match &t.kind {
                                ExprKind::Ident(name) if name == "_" => {}
                                ExprKind::Ident(name) => {
                                    let elem_origin = if elem_ty.is_copy() && !elem_ty.is_view() {
                                        Origin::StaticLit
                                    } else if elem_ty.is_view() || matches!(elem_ty, Ty::Unknown) {
                                        origin
                                    } else {
                                        Origin::LocalOwned
                                    };
                                    self.assign_ident_in_env(env, name, elem_ty, elem_origin, t.span);
                                }
                                ExprKind::FieldRef(field) => {
                                    self.check_field_access_uses(field, true, t.span, ctx);
                                }
                                _ => {
                                    if let Some(root_field) = Self::extract_root_field_ref(t) {
                                        self.check_field_access_uses(root_field, true, t.span, ctx);
                                    }
                                    self.check_expr(t, env, ctx);
                                }
                            }
                        }
                    }
                    AssignTarget::StructFields(fields) => match val_ty.base_ty() {
                        Ty::Struct { name, .. } => {
                            self.mark_linear_consumed_if_ident(value, env);
                            let st_opt = self.structs.get(name).cloned();
                            for (field_name, binding) in fields {
                                let fty = if let Some(st) = &st_opt {
                                    if let Some(t) = st.field_map.get(field_name) {
                                        t.clone()
                                    } else {
                                        let mut diag = Diagnostic::new(
                                            format!(
                                                "unknown field `{field_name}` in struct destructuring of `{name}`"
                                            ),
                                            stmt.span,
                                        )
                                        .with_code("T0003")
                                        .with_label(format!("no field `{field_name}` on `{name}`"));
                                        if let Some(cand) = Self::closest_match(
                                            field_name,
                                            st.field_map.keys().map(String::as_str),
                                        ) {
                                            diag = diag.with_help(format!("did you mean `{cand}`?"));
                                        }
                                        self.errors.push(diag);
                                        Ty::Unknown
                                    }
                                } else {
                                    Ty::Unknown
                                };
                                if binding != "_" {
                                    let f_origin = if fty.is_copy() && !fty.is_view() {
                                        Origin::StaticLit
                                    } else if fty.is_view() {
                                        origin
                                    } else {
                                        Origin::LocalOwned
                                    };
                                    env.insert(binding.clone(), VarInfo::new(fty, f_origin));
                                }
                            }
                        }
                        Ty::Unknown | Ty::TypeParam(_) => {
                            for (_, binding) in fields {
                                if binding != "_" {
                                    env.insert(
                                        binding.clone(),
                                        VarInfo::new(Ty::Unknown, Origin::LocalOwned),
                                    );
                                }
                            }
                        }
                        other => {
                            let other_s = other.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "cannot destructure struct fields from non-struct type `{other_s}`"
                                    ),
                                    value.span,
                                )
                                .with_code("T0011")
                                .with_label(format!("`{other_s}` is not a struct"))
                                .with_help("use a regular binding or tuple destructuring for non-struct values"),
                            );
                            for (_, binding) in fields {
                                if binding != "_" {
                                    env.insert(
                                        binding.clone(),
                                        VarInfo::new(Ty::Unknown, Origin::LocalOwned),
                                    );
                                }
                            }
                        }
                    },
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(g) = guard {
                    let (cond_expr, is_unless) = match g {
                        PostfixGuard::If(c) => (c, false),
                        PostfixGuard::Unless(c) => (c, true),
                    };
                    let (cty, _) = self.check_expr(cond_expr, env, ctx);
                    self.check_bool_cond(
                        &cty,
                        cond_expr.span,
                        if is_unless { "`unless` guard" } else { "`if` guard" },
                    );
                    if let Some(v) = value {
                        let mut taken_env = env.clone();
                        let taken_narrow = if is_unless {
                            Self::extract_narrowings_when_false(cond_expr)
                        } else {
                            Self::extract_narrowings_when_true(cond_expr)
                        };
                        for name in taken_narrow {
                            Self::narrow_var_to_inner(&mut taken_env, &name);
                        }
                        let (ty, origin) = self.check_expr_with_expected(
                            v,
                            if matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                                None
                            } else {
                                Some(&ctx.ret_ty)
                            },
                            &mut taken_env,
                            ctx,
                        );
                        self.mark_linear_consumed_if_ident(v, &mut taken_env);
                        self.check_return_safety(&ty, origin, v.span, ctx);
                        self.check_unconsumed_linears(&taken_env, None, stmt.span);
                    } else if !matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                        let ret_s = ctx.ret_ty.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!("missing return value: expected `{ret_s}`"),
                                stmt.span,
                            )
                            .with_code("T0012")
                            .with_label(format!("expected a `{ret_s}` value after `return`"))
                            .with_help(format!("write `return <expr>` returning a `{ret_s}`")),
                        );
                    } else {
                        self.check_unconsumed_linears(env, None, stmt.span);
                    }
                    // After a guarded return, execution only continues when guard was NOT taken!
                    let fallthrough_narrow = if is_unless {
                        Self::extract_narrowings_when_true(cond_expr)
                    } else {
                        Self::extract_narrowings_when_false(cond_expr)
                    };
                    for name in fallthrough_narrow {
                        Self::narrow_var_to_inner(env, &name);
                    }
                } else if let Some(v) = value {
                    let (ty, origin) = self.check_expr_with_expected(
                        v,
                        if matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                            None
                        } else {
                            Some(&ctx.ret_ty)
                        },
                        env,
                        ctx,
                    );
                    self.mark_linear_consumed_if_ident(v, env);
                    self.check_return_safety(&ty, origin, v.span, ctx);
                    self.check_unconsumed_linears(env, None, stmt.span);
                } else if !matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                    let ret_s = ctx.ret_ty.display_name();
                    self.errors.push(
                        Diagnostic::new(
                            format!("missing return value: expected `{ret_s}`"),
                            stmt.span,
                        )
                        .with_code("T0012")
                        .with_label(format!("expected a `{ret_s}` value after `return`"))
                        .with_help(format!("write `return <expr>` returning a `{ret_s}`")),
                    );
                } else {
                    self.check_unconsumed_linears(env, None, stmt.span);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if !ctx.in_loop {
                    let kw = if matches!(stmt.kind, StmtKind::Break { .. }) {
                        "break"
                    } else {
                        "next"
                    };
                    self.errors.push(
                        Diagnostic::new(
                            format!("cannot use `{kw}` outside of a loop"),
                            stmt.span,
                        )
                        .with_code("T0012")
                        .with_label(format!("`{kw}` is only valid inside `while`, `loop`, or `for`"))
                        .with_help("use `return` to exit a function early"),
                    );
                }
                if let Some(g) = guard {
                    let (cond_expr, is_unless) = match g {
                        PostfixGuard::If(c) => (c, false),
                        PostfixGuard::Unless(c) => (c, true),
                    };
                    let (cty, _) = self.check_expr(cond_expr, env, ctx);
                    self.check_bool_cond(
                        &cty,
                        cond_expr.span,
                        if is_unless { "`unless` guard" } else { "`if` guard" },
                    );
                    let fallthrough_narrow = if is_unless {
                        Self::extract_narrowings_when_true(cond_expr)
                    } else {
                        Self::extract_narrowings_when_false(cond_expr)
                    };
                    for name in fallthrough_narrow {
                        Self::narrow_var_to_inner(env, &name);
                    }
                }
            }
            StmtKind::While { cond, body, .. } => {
                let (cty, _) = self.check_expr(cond, env, ctx);
                self.check_bool_cond(&cty, cond.span, "`while` condition");
                let mut inner = env.clone();
                for name in Self::extract_narrowings_when_true(cond) {
                    Self::narrow_var_to_inner(&mut inner, &name);
                }
                let loop_ctx = FnCtx {
                    in_loop: true,
                    ..ctx.clone()
                };
                let outer_keys: HashSet<String> = env.keys().cloned().collect();
                for s in body {
                    self.check_stmt(s, &mut inner, &loop_ctx, false);
                }
                if !Self::stmts_always_diverge(body) {
                    self.check_unconsumed_linears(&inner, Some(&outer_keys), stmt.span);
                }
                self.check_loop_moved_outer_vars(env, &inner, body);
                Self::propagate_unnarrowings(env, &inner);
                Self::propagate_moves(env, &inner);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                let (iter_ty, iter_orig) = self.check_expr(iter, env, ctx);
                let elem_ty = self.infer_for_elem_ty(iter, &iter_ty);
                let mut inner = env.clone();
                self.check_pattern(pattern, &elem_ty, stmt.span, &mut inner, ctx);
                let elem_orig = if elem_ty.is_copy() && !elem_ty.is_view() {
                    Origin::StaticLit
                } else if elem_ty.is_view() {
                    iter_orig
                } else {
                    Origin::LocalOwned
                };
                self.bind_pattern(pattern, &elem_ty, elem_orig, &mut inner, false);
                let loop_ctx = FnCtx {
                    in_loop: true,
                    ..ctx.clone()
                };
                let outer_keys: HashSet<String> = env.keys().cloned().collect();
                for s in body {
                    self.check_stmt(s, &mut inner, &loop_ctx, false);
                }
                if !Self::stmts_always_diverge(body) {
                    self.check_unconsumed_linears(&inner, Some(&outer_keys), stmt.span);
                }
                self.check_loop_moved_outer_vars(env, &inner, body);
                Self::propagate_unnarrowings(env, &inner);
                Self::propagate_moves(env, &inner);
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                let mut inner = env.clone();
                for s in body {
                    self.check_stmt(s, &mut inner, ctx, false);
                }
            }
        }
    }

    pub(crate) fn mark_linear_consumed_if_ident(
        &self,
        expr: &Expr,
        env: &mut HashMap<String, VarInfo>,
    ) {
        if let ExprKind::Ident(vname) = &expr.kind {
            if let Some(info) = env.get_mut(vname) {
                if info.linear_obligation {
                    info.moved = true;
                    info.moved_span = Some(expr.span);
                }
            }
        }
    }

    pub(crate) fn check_unconsumed_linears(
        &mut self,
        env: &HashMap<String, VarInfo>,
        outer_keys: Option<&HashSet<String>>,
        exit_span: Span,
    ) {
        let mut names: Vec<&String> = env.keys().collect();
        names.sort();
        for name in names {
            if outer_keys.is_some_and(|ok| ok.contains(name)) {
                continue;
            }
            let info = &env[name];
            if info.linear_obligation && !info.moved {
                let ty_s = info.ty.display_name();
                let mut diag = Diagnostic::new(
                    format!(
                        "linear view `{name}` of type `{ty_s}` must be explicitly consumed before leaving scope"
                    ),
                    exit_span,
                )
                .with_code("M0042")
                .with_label(format!("`{name}` is still live and unconsumed here"))
                .with_help(format!(
                    "consume `{name}` by passing it to a `take` parameter (e.g. `finish!(take {name})`) or returning it"
                ));
                if let Some(sp) = info.def_span {
                    diag = diag.with_secondary_label(sp, "linear view created here");
                }
                self.errors.push(diag);
            }
        }
    }

    pub(crate) fn check_linear_branch_agreement(
        &mut self,
        before_env: &HashMap<String, VarInfo>,
        branch_envs: &[&HashMap<String, VarInfo>],
        span: Span,
    ) {
        if branch_envs.len() < 2 {
            return;
        }
        let mut names: Vec<&String> = before_env.keys().collect();
        names.sort();
        for name in names {
            let before = &before_env[name];
            if !before.linear_obligation || before.moved {
                continue;
            }
            let any_consumed = branch_envs
                .iter()
                .any(|b| b.get(name).is_some_and(|v| v.moved));
            let any_unconsumed = branch_envs
                .iter()
                .any(|b| b.get(name).is_some_and(|v| !v.moved));
            if any_consumed && any_unconsumed {
                let ty_s = before.ty.display_name();
                let mut diag = Diagnostic::new(
                    format!(
                        "linear view `{name}` of type `{ty_s}` is consumed in some branches but not others"
                    ),
                    span,
                )
                .with_code("M0043")
                .with_label(format!("inconsistent consumption of linear view `{name}` across branches"))
                .with_help(format!(
                    "either consume `{name}` in every non-returning branch, or consume it after the `if`/`match`"
                ));
                if let Some(sp) = before.def_span {
                    diag = diag.with_secondary_label(sp, "linear view created here");
                }
                self.errors.push(diag);
            }
        }
    }

    pub(crate) fn assign_ident_in_env(
        &mut self,
        env: &mut HashMap<String, VarInfo>,
        name: &str,
        val_ty: Ty,
        var_origin: Origin,
        span: Span,
    ) {
        if let Some(existing) = env.get(name).cloned() {
            if existing.linear_obligation && !existing.moved {
                let ty_s = existing.ty.display_name();
                let mut diag = Diagnostic::new(
                    format!("cannot overwrite unconsumed linear view `{name}` of type `{ty_s}`"),
                    span,
                )
                .with_code("M0042")
                .with_label(format!("`{name}` has not been consumed yet"))
                .with_help(format!("consume `{name}` before reassigning it"));
                if let Some(sp) = existing.def_span {
                    diag = diag.with_secondary_label(sp, "linear view created here");
                }
                self.errors.push(diag);
            }
            if let Some(orig_opt_ty) = existing.original_option_ty {
                if matches!(val_ty.base_ty(), Ty::Option(_)) {
                    if !val_ty.can_coerce_to(&orig_opt_ty) {
                        let exp_s = orig_opt_ty.display_name();
                        let val_s = val_ty.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "type mismatch in reassignment to `{name}`: expected `{exp_s}`, found `{val_s}`"
                                ),
                                span,
                            )
                            .with_code("T0001")
                            .with_label(format!("expected `{exp_s}`, found `{val_s}`")),
                        );
                    }
                    let is_lin = self.is_ty_linear(&orig_opt_ty);
                    let mut vi = VarInfo::new(orig_opt_ty, var_origin);
                    if is_lin {
                        vi.linear_obligation = true;
                        vi.def_span = Some(span);
                    }
                    env.insert(name.to_string(), vi);
                    return;
                } else if let Ty::Option(inner) = orig_opt_ty.base_ty() {
                    if val_ty.can_coerce_to(inner) {
                        let is_lin = self.is_ty_linear(&orig_opt_ty);
                        env.insert(
                            name.to_string(),
                            VarInfo {
                                ty: val_ty,
                                original_option_ty: Some(orig_opt_ty),
                                origin: var_origin,
                                moved: false,
                                moved_span: None,
                                is_immutable_param: existing.is_immutable_param,
                                cursor_pool_root: existing.cursor_pool_root,
                                invalidated_span: None,
                                linear_obligation: is_lin,
                                def_span: if is_lin { Some(span) } else { None },
                            },
                        );
                        return;
                    }
                }
            }
        }
        let is_lin = self.is_ty_linear(&val_ty);
        let mut vi = VarInfo::new(val_ty, var_origin);
        if is_lin {
            vi.linear_obligation = true;
            vi.def_span = Some(span);
        }
        env.insert(name.to_string(), vi);
    }

    pub(crate) fn propagate_unnarrowings(
        outer: &mut HashMap<String, VarInfo>,
        inner: &HashMap<String, VarInfo>,
    ) {
        for (name, outer_info) in outer.iter_mut() {
            if let Some(orig_opt) = &outer_info.original_option_ty {
                if let Some(inner_info) = inner.get(name) {
                    if inner_info.original_option_ty.is_none()
                        && matches!(inner_info.ty.base_ty(), Ty::Option(_))
                    {
                        outer_info.ty = orig_opt.clone();
                        outer_info.original_option_ty = None;
                    }
                }
            }
        }
    }

    pub(crate) fn propagate_moves(
        outer: &mut HashMap<String, VarInfo>,
        inner: &HashMap<String, VarInfo>,
    ) {
        for (name, outer_info) in outer.iter_mut() {
            if !outer_info.moved {
                if let Some(inner_info) = inner.get(name) {
                    if inner_info.moved {
                        outer_info.moved = true;
                        outer_info.moved_span = inner_info.moved_span;
                    }
                }
            }
        }
    }

    pub(crate) fn check_loop_moved_outer_vars(
        &mut self,
        outer: &HashMap<String, VarInfo>,
        inner: &HashMap<String, VarInfo>,
        body: &[Stmt],
    ) {
        // Only skip if every path unconditionally exits the loop (`return` or `break` without `next`).
        // A loop ending in `next` DOES re-enter the next iteration!
        if Self::stmts_always_exit_loop(body) {
            return;
        }
        for (name, outer_info) in outer {
            if !outer_info.moved && !self.is_ty_copy(&outer_info.ty) {
                if let Some(inner_info) = inner.get(name) {
                    if inner_info.moved {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "use of moved value `{name}` in loop: `{name}` is moved inside loop body without being reassigned before the next iteration"
                                ),
                                inner_info.moved_span.unwrap_or_default(),
                            )
                            .with_code("M0001")
                            .with_label(format!("`{name}` is moved here on the first iteration"))
                            .with_help(format!(
                                "pass `{name}.clone` inside the loop, borrow it without `take`, or reassign `{name}` before the loop repeats"
                            )),
                        );
                    }
                }
            }
        }
    }

    pub(crate) fn stmts_assign_var(stmts: &[Stmt], target_name: &str) -> bool {
        for s in stmts {
            match &s.kind {
                StmtKind::TypedLet { name, .. } if name == target_name => return true,
                StmtKind::Assign { target, .. } => match target {
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(name),
                        ..
                    }) if name == target_name => return true,
                    AssignTarget::Tuple(names) if names.iter().any(|n| n == target_name) => {
                        return true;
                    }
                    AssignTarget::Multi(exprs)
                        if exprs.iter().any(|e| {
                            matches!(&e.kind, ExprKind::Ident(n) if n == target_name)
                        }) =>
                    {
                        return true;
                    }
                    AssignTarget::StructFields(fs)
                        if fs.iter().any(|(_, b)| b == target_name) =>
                    {
                        return true;
                    }
                    _ => {}
                },
                StmtKind::Expr(Expr {
                    kind:
                        ExprKind::If {
                            then_branch,
                            elsifs,
                            else_branch,
                            ..
                        },
                    ..
                }) => {
                    if Self::stmts_assign_var(then_branch, target_name)
                        || elsifs
                            .iter()
                            .any(|(_, b)| Self::stmts_assign_var(b, target_name))
                        || else_branch
                            .as_ref()
                            .is_some_and(|b| Self::stmts_assign_var(b, target_name))
                    {
                        return true;
                    }
                }
                StmtKind::Expr(Expr {
                    kind: ExprKind::Match { arms, .. },
                    ..
                }) => {
                    if arms
                        .iter()
                        .any(|a| Self::stmts_assign_var(&a.body, target_name))
                    {
                        return true;
                    }
                }
                StmtKind::While { body, .. }
                | StmtKind::For { body, .. }
                | StmtKind::Defer(body)
                | StmtKind::Proof(body)
                    if Self::stmts_assign_var(body, target_name) =>
                {
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    pub(crate) fn infer_for_elem_ty(&self, iter: &Expr, iter_ty: &Ty) -> Ty {
        if matches!(iter.kind, ExprKind::Range { .. }) {
            return Ty::Int64;
        }
        match iter_ty.base_ty() {
            Ty::Array(t) | Ty::FixedArray(t, _) | Ty::SimdVec(t, _) => (**t).clone(),
            Ty::BitOnesIter => Ty::UInt64,
            Ty::Str | Ty::String | Ty::Bytes => Ty::UInt8,
            Ty::Map(k, v) => Ty::Tuple(vec![(**k).clone(), (**v).clone()]),
            Ty::Pool(elem) => Ty::Tuple(vec![Ty::Handle(elem.clone()), (**elem).clone()]),
            Ty::Struct { name, .. } => {
                if let Some(args) = self
                    .trait_impl_args
                    .get(&(name.clone(), "Iterator".to_string()))
                {
                    if let Some(t) = args.first() {
                        return t.clone();
                    }
                }
                if let Some(args) = self
                    .trait_impl_args
                    .get(&(name.clone(), "Enumerable".to_string()))
                {
                    if let Some(t) = args.first() {
                        return t.clone();
                    }
                }
                if let Some(sig) = self.methods.get(&(name.clone(), "next!".to_string())) {
                    if let Ty::Option(inner) = sig.ret.base_ty() {
                        return (**inner).clone();
                    }
                }
                if let Some(iter_sig) = self.methods.get(&(name.clone(), "iter".to_string())) {
                    if let Ty::Struct {
                        name: iter_struct, ..
                    } = iter_sig.ret.base_ty()
                    {
                        if let Some(args) = self
                            .trait_impl_args
                            .get(&(iter_struct.clone(), "Iterator".to_string()))
                        {
                            if let Some(t) = args.first() {
                                return t.clone();
                            }
                        }
                        if let Some(next_sig) =
                            self.methods.get(&(iter_struct.clone(), "next!".to_string()))
                        {
                            if let Ty::Option(inner) = next_sig.ret.base_ty() {
                                return (**inner).clone();
                            }
                        }
                    }
                }
                Ty::Unknown
            }
            _ => Ty::Unknown,
        }
    }

    pub(crate) fn stmts_always_diverge(stmts: &[Stmt]) -> bool {
        stmts.iter().any(|s| {
            matches!(
                s.kind,
                StmtKind::Return { guard: None, .. }
                    | StmtKind::Break { guard: None }
                    | StmtKind::Next { guard: None }
            )
        })
    }

    pub(crate) fn stmts_always_return(stmts: &[Stmt]) -> bool {
        stmts
            .iter()
            .any(|s| matches!(s.kind, StmtKind::Return { guard: None, .. }))
    }

    pub(crate) fn stmts_always_exit_loop(stmts: &[Stmt]) -> bool {
        for s in stmts {
            match s.kind {
                StmtKind::Return { guard: None, .. } | StmtKind::Break { guard: None } => {
                    return true;
                }
                StmtKind::Next { guard: None } => return false,
                _ => {}
            }
        }
        false
    }

    pub(crate) fn is_nil_expr(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Nil => true,
            ExprKind::Ident(n) if n == "None" => true,
            ExprKind::Path { base, member } => {
                matches!(&base.kind, ExprKind::Ident(b) if b == "Option") && member == "None"
            }
            _ => false,
        }
    }

    pub(crate) fn extract_option_predicate(expr: &Expr) -> Option<(&str, bool)> {
        // Matches `x.some?` / `x.is_some?` (true) or `x.none?` / `x.is_none?` (false),
        // either as a FieldAccess or a 0-arg Call on a FieldAccess.
        let fa = match &expr.kind {
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => Some((base.as_ref(), field.as_str())),
            ExprKind::Call {
                callee,
                args,
                block: None,
                ..
            } if args.is_empty() => match &callee.kind {
                ExprKind::FieldAccess {
                    base,
                    field,
                    safe_nav: false,
                } => Some((base.as_ref(), field.as_str())),
                _ => None,
            },
            _ => None,
        }?;
        if let ExprKind::Ident(name) = &fa.0.kind {
            match fa.1 {
                "some?" | "is_some?" => Some((name.as_str(), true)),
                "none?" | "is_none?" => Some((name.as_str(), false)),
                _ => None,
            }
        } else {
            None
        }
    }

    pub(crate) fn extract_narrowings_when_true(expr: &Expr) -> Vec<String> {
        let mut out = Vec::new();
        match &expr.kind {
            ExprKind::Binary {
                op: BinOp::Ne,
                left,
                right,
            } => {
                if let ExprKind::Ident(name) = &left.kind {
                    if Self::is_nil_expr(right) {
                        out.push(name.clone());
                    }
                } else if let ExprKind::Ident(name) = &right.kind {
                    if Self::is_nil_expr(left) {
                        out.push(name.clone());
                    }
                }
            }
            ExprKind::Binary {
                op: BinOp::And,
                left,
                right,
            } => {
                out.extend(Self::extract_narrowings_when_true(left));
                out.extend(Self::extract_narrowings_when_true(right));
            }
            ExprKind::Unary {
                op: UnaryOp::Not,
                expr: inner,
            } => {
                out.extend(Self::extract_narrowings_when_false(inner));
            }
            _ => {
                if let Some((name, true)) = Self::extract_option_predicate(expr) {
                    out.push(name.to_string());
                }
            }
        }
        out
    }

    pub(crate) fn extract_narrowings_when_false(expr: &Expr) -> Vec<String> {
        let mut out = Vec::new();
        match &expr.kind {
            ExprKind::Binary {
                op: BinOp::Eq,
                left,
                right,
            } => {
                if let ExprKind::Ident(name) = &left.kind {
                    if Self::is_nil_expr(right) {
                        out.push(name.clone());
                    }
                } else if let ExprKind::Ident(name) = &right.kind {
                    if Self::is_nil_expr(left) {
                        out.push(name.clone());
                    }
                }
            }
            ExprKind::Binary {
                op: BinOp::Or,
                left,
                right,
            } => {
                out.extend(Self::extract_narrowings_when_false(left));
                out.extend(Self::extract_narrowings_when_false(right));
            }
            ExprKind::Unary {
                op: UnaryOp::Not,
                expr: inner,
            } => {
                out.extend(Self::extract_narrowings_when_true(inner));
            }
            _ => {
                if let Some((name, false)) = Self::extract_option_predicate(expr) {
                    out.push(name.to_string());
                }
            }
        }
        out
    }

    pub(crate) fn narrow_var_to_inner(env: &mut HashMap<String, VarInfo>, name: &str) {
        if let Some(info) = env.get_mut(name) {
            if let Ty::Option(inner) = info.ty.clone() {
                if info.original_option_ty.is_none() {
                    info.original_option_ty = Some(info.ty.clone());
                }
                info.ty = *inner;
            }
        }
    }

    pub(crate) fn check_field_access_uses(&mut self, field: &str, is_write: bool, span: Span, ctx: &FnCtx) {
        if let Some(st_name) = &ctx.self_struct {
            if let Some(st) = self.structs.get(st_name) {
                if !st.field_map.contains_key(field) {
                    let mut diag = Diagnostic::new(
                        format!("unknown field `@{field}` on struct `{st_name}`"),
                        span,
                    )
                    .with_code("T0003")
                    .with_label(format!("no field `@{field}` on `{st_name}`"));
                    if let Some(cand) = Self::closest_match(field, st.field_map.keys().map(String::as_str)) {
                        diag = diag.with_help(format!("did you mean `@{cand}`?"));
                    }
                    self.errors.push(diag);
                }
            }
        }
        if let Some(uses) = &ctx.uses_clause {
            match uses.get(field) {
                None => {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "cannot access `@{field}` because method declares explicit `uses(...)` clause without `@{field}`"
                            ),
                            span,
                        )
                        .with_code("M0002")
                        .with_label(format!("`@{field}` is not listed in `uses(...)`"))
                        .with_help(format!(
                            "add `@{field}` (or `mut @{field}` for writes) to the method's `uses(...)` clause"
                        )),
                    );
                }
                Some(false) if is_write => {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "cannot mutate `@{field}`: declared read-only in `uses(...)`; use `uses(mut @{field})`"
                            ),
                            span,
                        )
                        .with_code("M0002")
                        .with_label(format!("`@{field}` is read-only in `uses(...)`"))
                        .with_help(format!("change `@{field}` to `mut @{field}` in `uses(...)`")),
                    );
                }
                _ => {}
            }
        }
    }
}
