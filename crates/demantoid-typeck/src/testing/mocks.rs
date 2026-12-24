use std::collections::HashMap;

use demantoid_ast::*;

use crate::{Checker, FnCtx, FnSig, Origin, StructInfo, Ty, VarInfo};

impl Checker {
    // ========================================================================
    // 2. Stubs, Mocks, Spies & Trait Doubles (`#[cfg(test)]` only)
    // ========================================================================

    pub(crate) fn ensure_test_mode(&mut self, name: &str, span: Span) -> bool {
        if !self.is_test {
            self.errors.push(Diagnostic::new(
                format!(
                    "`{name}` is only available in test builds (`dm test`, `dm check --test`, or inside `#[cfg(test)]`)"
                ),
                span,
            ));
            false
        } else {
            true
        }
    }

    /// Resolves a mock target expression (`fn_name`, `mod.fn`, `Type.static`, `Type#method`, `var.method`)
    /// into `(canonical_target_key, optional_self_ty, param_tys, ret_ty)`.
    pub(crate) fn resolve_mock_target(
        &mut self,
        target: &Expr,
        env: &HashMap<String, VarInfo>,
    ) -> Option<(String, Option<Ty>, Vec<Ty>, Ty)> {
        match &target.kind {
            // Case 3: `Type#method` (any instance of Type)
            ExprKind::MethodRef { receiver, method } => {
                let Some(tname) = Self::extract_type_expr_ident(receiver) else {
                    self.errors.push(Diagnostic::new(
                        "expected type name before `#` in method reference",
                        receiver.span,
                    ));
                    return None;
                };
                if !self.structs.contains_key(tname) && !self.enums.contains_key(tname) {
                    self.errors.push(Diagnostic::new(
                        format!("unknown type `{tname}` in `{tname}#{method}`"),
                        receiver.span,
                    ));
                    return None;
                }
                let Some(sig) = self.methods.get(&(tname.to_string(), method.clone())).cloned() else {
                    self.errors.push(Diagnostic::new(
                        format!("type `{tname}` has no method `{method}`"),
                        target.span,
                    ));
                    return None;
                };
                let key = format!("inst::{tname}::{method}");
                self.mocked_targets.insert(key.clone());
                let self_ty = if let Some(st) = self.structs.get(tname) {
                    Ty::Struct {
                        name: st.name.clone(),
                        is_view: st.is_view,
                    }
                } else {
                    Ty::Enum(tname.to_string())
                };
                let params = sig.params.iter().map(|(_, _, t)| t.clone()).collect();
                Some((key, Some(self_ty), params, sig.ret))
            }

            // Case 1b, 2, 4: `a.b`
            ExprKind::FieldAccess { base, field, .. } => {
                if let ExprKind::Ident(bname) = &base.kind {
                    // Case 4: concrete instance variable `bus_a.ecam_read`
                    if let Some(vi) = env.get(bname) {
                        let base_ty = vi.ty.base_ty().clone();
                        let tname = match &base_ty {
                            Ty::Struct { name, .. } => name.clone(),
                            Ty::Enum(name) => name.clone(),
                            _ => {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "cannot mock method `{field}` on non-struct value `{bname}` of type `{base_ty:?}`"
                                    ),
                                    target.span,
                                ));
                                return None;
                            }
                        };
                        let Some(sig) = self.methods.get(&(tname.clone(), field.clone())).cloned() else {
                            self.errors.push(Diagnostic::new(
                                format!("type `{tname}` has no method `{field}`"),
                                target.span,
                            ));
                            return None;
                        };
                        let key = format!("inst::{tname}::{field}");
                        self.mocked_targets.insert(key.clone());
                        self.instance_mocked_structs.insert(tname);
                        let params = sig.params.iter().map(|(_, _, t)| t.clone()).collect();
                        return Some((key, Some(base_ty), params, sig.ret));
                    }

                    // Case 1b: imported module alias (`mod_alias.fn_name`)
                    if let Some(canon_mod) = self.import_aliases.get(bname).cloned() {
                        if let Some(sig) = self
                            .module_pub_fns
                            .get(&(canon_mod.clone(), field.clone()))
                            .cloned()
                        {
                            let key = format!("mod::{canon_mod}::{field}");
                            self.mocked_targets.insert(key.clone());
                            let params = sig.params.iter().map(|(_, _, t)| t.clone()).collect();
                            return Some((key, None, params, sig.ret));
                        }
                        self.errors.push(Diagnostic::new(
                            format!("module `{bname}` (`{canon_mod}`) has no public function `{field}`"),
                            target.span,
                        ));
                        return None;
                    }

                    // Case 1c: `extern_spec("kvm_abi")` lib function (`kvm_abi.open_rw`)
                    if self.extern_libs.contains(bname) {
                        if let Some(sig) = self.methods.get(&(bname.clone(), field.clone())).cloned() {
                            let key = format!("mod::{bname}::{field}");
                            self.mocked_targets.insert(key.clone());
                            let params = sig.params.iter().map(|(_, _, t)| t.clone()).collect();
                            return Some((key, None, params, sig.ret));
                        }
                        self.errors.push(Diagnostic::new(
                            format!("extern_spec library `{bname}` has no function `{field}`"),
                            target.span,
                        ));
                        return None;
                    }

                    // Case 2a: Builtin static namespace (`Clock.monotonic_ns`, `Clock.now_ms`, `Env.get`, etc.)
                    if let Some((params, ret)) = Self::builtin_mockable_static_sig(bname, field) {
                        let key = format!("static::{bname}::{field}");
                        self.mocked_targets.insert(key.clone());
                        return Some((key, None, params, ret));
                    }

                    // Case 2b: Static/associated method on a struct/enum (`KvmSystem.open`)
                    if self.structs.contains_key(bname) || self.enums.contains_key(bname) {
                        if let Some(sig) = self.methods.get(&(bname.clone(), field.clone())).cloned() {
                            let key = format!("static::{bname}::{field}");
                            self.mocked_targets.insert(key.clone());
                            let params = sig.params.iter().map(|(_, _, t)| t.clone()).collect();
                            return Some((key, None, params, sig.ret));
                        }
                        self.errors.push(Diagnostic::new(
                            format!("type `{bname}` has no associated method `{field}`"),
                            target.span,
                        ));
                        return None;
                    }

                    // Case 1d: Direct module name (not aliased)
                    if let Some(sig) = self
                        .module_pub_fns
                        .get(&(bname.clone(), field.clone()))
                        .cloned()
                    {
                        let key = format!("mod::{bname}::{field}");
                        self.mocked_targets.insert(key.clone());
                        let params = sig.params.iter().map(|(_, _, t)| t.clone()).collect();
                        return Some((key, None, params, sig.ret));
                    }

                    self.errors.push(Diagnostic::new(
                        format!("unknown mock target `{bname}.{field}`"),
                        target.span,
                    ));
                    return None;
                }

                self.errors.push(Diagnostic::new(
                    "invalid mock target; expected `fn_name`, `mod.fn`, `Type.method`, `Type#method`, or `instance.method`",
                    target.span,
                ));
                None
            }

            // Case 1a: Global / top-level function in current module
            ExprKind::Ident(fname) => {
                if let Some(sig) = self.functions.get(fname).cloned() {
                    let key = format!("fn::{fname}");
                    self.mocked_targets.insert(key.clone());
                    let params = sig.params.iter().map(|(_, _, t)| t.clone()).collect();
                    Some((key, None, params, sig.ret))
                } else {
                    self.errors.push(Diagnostic::new(
                        format!("unknown function `{fname}` in mock target"),
                        target.span,
                    ));
                    None
                }
            }

            _ => {
                self.errors.push(Diagnostic::new(
                    "invalid mock target; expected `fn_name`, `mod.fn`, `Type.method`, `Type#method`, or `instance.method`",
                    target.span,
                ));
                None
            }
        }
    }

    pub(crate) fn builtin_mockable_static_sig(ns: &str, method: &str) -> Option<(Vec<Ty>, Ty)> {
        match (ns, method) {
            ("Clock", "monotonic_ns" | "now_ms") => Some((vec![], Ty::Int64)),
            ("Env", "get") => Some((vec![Ty::Str], Ty::String)),
            ("Env", "has?") => Some((vec![Ty::Str], Ty::Bool)),
            _ => None,
        }
    }

    /// Synthesizes `__DmMock_<TraitName>` struct + `impl <TraitName>` metadata on first `mock(TraitName)` use.
    pub(crate) fn ensure_trait_mock_struct(&mut self, trait_name: &str, span: Span) -> Option<String> {
        let Some(tinfo) = self.traits.get(trait_name).cloned() else {
            self.errors.push(Diagnostic::new(
                format!("`mock(...)` expects a known `trait`, found `{trait_name}`"),
                span,
            ));
            return None;
        };
        let mock_struct_name = format!("__DmMock_{trait_name}");
        if !self.structs.contains_key(&mock_struct_name) {
            let mut field_map = HashMap::new();
            field_map.insert("__dm_mock_id".to_string(), Ty::UInt64);
            self.structs.insert(
                mock_struct_name.clone(),
                StructInfo {
                    name: mock_struct_name.clone(),
                    is_view: false,
                    fields: vec![("__dm_mock_id".to_string(), Ty::UInt64, span)],
                    field_map,
                },
            );
            self.trait_impls
                .entry(mock_struct_name.clone())
                .or_default()
                .insert(trait_name.to_string());
            for (mname, msig) in &tinfo.method_sigs {
                self.methods
                    .insert((mock_struct_name.clone(), mname.clone()), msig.clone());
                self.mocked_targets
                    .insert(format!("inst::{mock_struct_name}::{mname}"));
            }
        }
        self.mocked_traits.insert(trait_name.to_string());
        Some(mock_struct_name)
    }

    /// Checks parenless 0-arg methods on `Ty::MockHandle`, `Ty::Expectation`, etc.
    pub(crate) fn try_check_mock_or_expect_field_access(
        &mut self,
        base_ty: &Ty,
        field: &str,
        span: Span,
    ) -> Option<(Ty, Origin, Option<FnSig>)> {
        match base_ty {
            Ty::MockHandle { .. } => {
                match field {
                    "once" | "twice" | "never" | "ordered" | "and_call_original" => {
                        Some((base_ty.clone(), Origin::LocalOwned, None))
                    }
                    "with" | "to_return" | "and_return" | "to_return_sequence"
                    | "and_return_sequence" | "to_call" | "and_call" | "exactly" | "at_least"
                    | "at_most" | "between" => {
                        Some((base_ty.clone(), Origin::LocalOwned, None))
                    }
                    _ => {
                        self.errors.push(Diagnostic::new(
                            format!("unknown mock builder method `{field}`"),
                            span,
                        ));
                        Some((base_ty.clone(), Origin::LocalOwned, None))
                    }
                }
            }
            Ty::TraitMockBuilder(_) => {
                match field {
                    "allow" | "expect" | "expect_no_call" | "spy" => {
                        Some((Ty::Unknown, Origin::LocalOwned, None))
                    }
                    _ => {
                        self.errors.push(Diagnostic::new(
                            format!("unknown trait double builder method `{field}` (use `allow`, `expect`, or `expect_no_call`)"),
                            span,
                        ));
                        Some((Ty::Unknown, Origin::LocalOwned, None))
                    }
                }
            }
            Ty::Expectation(inner) => {
                self.check_expectation_zero_arg_method(inner, field, span);
                Some((base_ty.clone(), Origin::LocalOwned, None))
            }
            _ => None,
        }
    }

    pub(crate) fn check_expectation_zero_arg_method(&mut self, inner: &Ty, method: &str, span: Span) -> bool {
        let base = inner.base_ty();
        match method {
            "to_be_true" | "to_be_false" => {
                if !matches!(base, Ty::Bool | Ty::Unknown) {
                    self.errors.push(Diagnostic::new(
                        format!("`{method}` requires `Bool`, got `{base:?}`"),
                        span,
                    ));
                }
                true
            }
            "to_be_nan" | "not_to_be_nan" => {
                if !matches!(base, Ty::Float64 | Ty::Float32 | Ty::Unknown) {
                    self.errors.push(Diagnostic::new(
                        format!("`{method}` requires `Float64`/`Float32`, got `{base:?}`"),
                        span,
                    ));
                }
                true
            }
            "to_be_empty" | "not_to_be_empty" => {
                if !matches!(base, Ty::String | Ty::Str | Ty::Bytes | Ty::Array(_) | Ty::Unknown) {
                    self.errors.push(Diagnostic::new(
                        format!("`{method}` requires `String`/`StrView`/`Array`, got `{base:?}`"),
                        span,
                    ));
                }
                true
            }
            "to_be_some" | "to_be_none" => {
                if !matches!(base, Ty::Option(_) | Ty::Unknown) {
                    self.errors.push(Diagnostic::new(
                        format!("`{method}` requires `Option[T]`, got `{base:?}`"),
                        span,
                    ));
                }
                true
            }
            "to_be_ok" | "to_be_err" => {
                if !matches!(base, Ty::Result(_, _) | Ty::Unknown) {
                    self.errors.push(Diagnostic::new(
                        format!("`{method}` requires `Result[T, E]`, got `{base:?}`"),
                        span,
                    ));
                }
                true
            }
            // Methods that take args (will be handled by Call)
            "to_eq" | "not_to_eq" | "to_be_gt" | "to_be_ge" | "to_be_lt" | "to_be_le"
            | "to_be_between" | "to_satisfy" | "not_to_satisfy" | "to_approx" | "to_contain"
            | "not_to_contain" | "to_start_with" | "to_end_with" | "to_have_len" | "to_include"
            | "to_be_some_eq" | "to_be_ok_eq" | "to_match" | "not_to_match" => true,
            _ => {
                self.errors.push(Diagnostic::new(
                    format!("unknown expectation matcher `{method}` on `Expectation[{base:?}]`"),
                    span,
                ));
                false
            }
        }
    }

    /// Checks mock/spy/double/RSpec calls and fluent mock/expectation method chains.
    pub(crate) fn try_check_testing_call(
        &mut self,
        callee: &Expr,
        args: &[Arg],
        block: &Option<Block>,
        span: Span,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> Option<(Ty, Origin)> {
        // A. Direct calls: `allow`, `expect_call`, `expect_no_call`, `spy`, `mock`, `with_mocks`, `in_order`,
        //    `describe`, `context`, `it`, `xit`, `pending`, `before_each`, `after_each`, `before_all`, `after_all`, `expect`
        if let ExprKind::Ident(fname) = &callee.kind {
            if !env.contains_key(fname) && !self.local_user_fns.contains(fname) {
                match fname.as_str() {
                    "allow" | "expect_call" | "expect_no_call" | "spy" => {
                        self.ensure_test_mode(fname, span);
                        if args.len() != 1 {
                            self.errors.push(Diagnostic::new(
                                format!("`{fname}` expects exactly 1 target argument"),
                                span,
                            ));
                            return Some((Ty::Unknown, Origin::LocalOwned));
                        }
                        let Some((target_key, self_ty, param_tys, ret_ty)) =
                            self.resolve_mock_target(&args[0].value, env)
                        else {
                            return Some((Ty::Unknown, Origin::LocalOwned));
                        };
                        return Some((
                            Ty::MockHandle {
                                target_key,
                                self_ty: self_ty.map(Box::new),
                                param_tys,
                                ret_ty: Box::new(ret_ty),
                                is_expectation: matches!(
                                    fname.as_str(),
                                    "expect_call" | "expect_no_call"
                                ),
                            },
                            Origin::LocalOwned,
                        ));
                    }

                    "mock" => {
                        self.ensure_test_mode("mock", span);
                        if args.len() != 1 {
                            self.errors.push(Diagnostic::new(
                                "`mock(TraitName)` expects exactly 1 trait argument",
                                span,
                            ));
                            return Some((Ty::Unknown, Origin::LocalOwned));
                        }
                        let Some(trait_name) = Self::extract_type_expr_ident(&args[0].value) else {
                            self.errors.push(Diagnostic::new(
                                "`mock(...)` argument must be a trait name",
                                args[0].span,
                            ));
                            return Some((Ty::Unknown, Origin::LocalOwned));
                        };
                        let Some(mock_struct_name) =
                            self.ensure_trait_mock_struct(trait_name, args[0].span)
                        else {
                            return Some((Ty::Unknown, Origin::LocalOwned));
                        };
                        if let Some(blk) = block {
                            let mut blk_env = env.clone();
                            if let Some(p0) = blk.params.first() {
                                blk_env.insert(
                                    p0.clone(),
                                    VarInfo::new(
                                        Ty::TraitMockBuilder(trait_name.to_string()),
                                        Origin::LocalOwned,
                                    ),
                                );
                            }
                            for s in &blk.body {
                                self.check_stmt(s, &mut blk_env, ctx, false);
                            }
                        }
                        return Some((
                            Ty::Struct {
                                name: mock_struct_name,
                                is_view: false,
                            },
                            Origin::LocalOwned,
                        ));
                    }

                    "with_mocks" | "in_order" => {
                        self.ensure_test_mode(fname, span);
                        if let Some(blk) = block {
                            let mut blk_env = env.clone();
                            for s in &blk.body {
                                self.check_stmt(s, &mut blk_env, ctx, false);
                            }
                        } else {
                            self.errors.push(Diagnostic::new(
                                format!("`{fname}` requires a `do ... end` block"),
                                span,
                            ));
                        }
                        return Some((Ty::Unit, Origin::StaticLit));
                    }

                    // Ambient RSpec DSL (`describe`, `context`, `it`, `xit`, `pending`, hooks)
                    "describe" | "context" | "it" | "xit" => {
                        // Backwards compatibility: `describe("...") do |mut s| ... end` uses `std.test.describe`
                        if matches!(fname.as_str(), "describe" | "context")
                            && block.as_ref().is_some_and(|b| !b.params.is_empty())
                        {
                            return None;
                        }
                        if args.len() != 1 {
                            self.errors.push(Diagnostic::new(
                                format!("`{fname}` expects a description string and a `do ... end` block"),
                                span,
                            ));
                            return Some((Ty::Unit, Origin::StaticLit));
                        }
                        let (dty, _) = self.check_expr(&args[0].value, env, ctx);
                        if !dty.can_coerce_to(&Ty::Str) {
                            self.errors.push(Diagnostic::new(
                                format!("`{fname}` description must be a string, got `{dty:?}`"),
                                args[0].span,
                            ));
                        }
                        if let Some(blk) = block {
                            let mut blk_env = env.clone();
                            // Backwards compatibility if someone writes `describe("...") do |mut s| ... end`
                            if blk.params.len() == 1 && matches!(fname.as_str(), "describe" | "context") {
                                blk_env.insert(
                                    blk.params[0].clone(),
                                    VarInfo::new(
                                        Ty::Struct {
                                            name: "SpecSuite".to_string(),
                                            is_view: false,
                                        },
                                        Origin::LocalOwned,
                                    ),
                                );
                            }
                            for s in &blk.body {
                                self.check_stmt(s, &mut blk_env, ctx, false);
                            }
                        }
                        return Some((Ty::Unit, Origin::StaticLit));
                    }

                    "pending" => {
                        if args.len() == 1 {
                            let (dty, _) = self.check_expr(&args[0].value, env, ctx);
                            if !dty.can_coerce_to(&Ty::Str) {
                                self.errors.push(Diagnostic::new(
                                    format!("`pending` description must be a string, got `{dty:?}`"),
                                    args[0].span,
                                ));
                            }
                        }
                        return Some((Ty::Unit, Origin::StaticLit));
                    }

                    "before_each" | "after_each" | "before_all" | "after_all" => {
                        if let Some(blk) = block {
                            let mut blk_env = env.clone();
                            for s in &blk.body {
                                self.check_stmt(s, &mut blk_env, ctx, false);
                            }
                        }
                        return Some((Ty::Unit, Origin::StaticLit));
                    }

                    "expect" => {
                        if args.len() != 1 {
                            self.errors.push(Diagnostic::new(
                                "`expect(val)` takes exactly 1 argument",
                                span,
                            ));
                            return Some((Ty::Expectation(Box::new(Ty::Unknown)), Origin::LocalOwned));
                        }
                        let (vty, _) = self.check_expr(&args[0].value, env, ctx);
                        return Some((Ty::Expectation(Box::new(vty)), Origin::LocalOwned));
                    }

                    _ => {}
                }
            }
        }

        // B. Method calls on `Ty::MockHandle`, `Ty::TraitMockBuilder`, or `Ty::Expectation`
        // Guard carefully so we NEVER speculatively evaluate `base` (which could trigger `take` moves twice)
        // unless `base` is actually rooted in a mock/trait-builder/expectation expression!
        if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
            if !Self::expr_is_testing_receiver(base, env) {
                return None;
            }
            let (base_ty, _) = self.check_expr(base, env, ctx);

            // B1. TraitMockBuilder: `m.allow(:method)`, `m.expect(:method)`, `m.expect_no_call(:method)`
            if let Ty::TraitMockBuilder(ref trait_name) = base_ty {
                let trait_name = trait_name.clone();
                if matches!(field.as_str(), "allow" | "expect" | "expect_no_call" | "spy") {
                    if args.len() != 1 {
                        self.errors.push(Diagnostic::new(
                            format!("`m.{field}(:method)` expects 1 method symbol argument"),
                            span,
                        ));
                        return Some((Ty::Unknown, Origin::LocalOwned));
                    }
                    let mname = match &args[0].value.kind {
                        ExprKind::Symbol(s) | ExprKind::StringLit(s) => s.clone(),
                        _ => {
                            self.errors.push(Diagnostic::new(
                                format!("`m.{field}` argument must be a method symbol like `:read_sector`"),
                                args[0].span,
                            ));
                            return Some((Ty::Unknown, Origin::LocalOwned));
                        }
                    };
                    let Some(tinfo) = self.traits.get(&trait_name).cloned() else {
                        return Some((Ty::Unknown, Origin::LocalOwned));
                    };
                    let Some(sig) = tinfo.method_sigs.get(&mname).cloned() else {
                        self.errors.push(Diagnostic::new(
                            format!("trait `{trait_name}` has no method `{mname}`"),
                            args[0].span,
                        ));
                        return Some((Ty::Unknown, Origin::LocalOwned));
                    };
                    let mock_struct = format!("__DmMock_{trait_name}");
                    let key = format!("inst::{mock_struct}::{mname}");
                    self.mocked_targets.insert(key.clone());
                    let params = sig.params.iter().map(|(_, _, t)| t.clone()).collect();
                    return Some((
                        Ty::MockHandle {
                            target_key: key,
                            self_ty: Some(Box::new(Ty::Struct {
                                name: mock_struct,
                                is_view: false,
                            })),
                            param_tys: params,
                            ret_ty: Box::new(sig.ret),
                            is_expectation: matches!(field.as_str(), "expect" | "expect_no_call"),
                        },
                        Origin::LocalOwned,
                    ));
                }
            }

            // B2. Fluent methods on `Ty::MockHandle`
            if let Ty::MockHandle {
                ref target_key,
                ref self_ty,
                ref param_tys,
                ref ret_ty,
                ..
            } = base_ty
            {
                let target_key = target_key.clone();
                let self_ty = self_ty.clone();
                let param_tys = param_tys.clone();
                let ret_ty = ret_ty.clone();

                match field.as_str() {
                    "with" => {
                        if args.len() != param_tys.len() {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "`.with(...)` on `{target_key}` expects {} argument(s), got {}",
                                    param_tys.len(),
                                    args.len()
                                ),
                                span,
                            ));
                        } else {
                            for (idx, (arg, expected_pty)) in
                                args.iter().zip(param_tys.iter()).enumerate()
                            {
                                self.check_mock_arg_matcher(
                                    &arg.value,
                                    expected_pty,
                                    idx,
                                    &target_key,
                                    env,
                                    ctx,
                                );
                            }
                        }
                        return Some((base_ty, Origin::LocalOwned));
                    }

                    "to_return" | "and_return" => {
                        if matches!(ret_ty.as_ref(), Ty::Unit) {
                            self.errors.push(Diagnostic::new(
                                format!("cannot use `.{field}(...)` on void target `{target_key}`"),
                                span,
                            ));
                        } else if args.len() != 1 {
                            self.errors.push(Diagnostic::new(
                                format!("`.{field}` expects exactly 1 return value"),
                                span,
                            ));
                        } else {
                            let (vty, _) = self.check_expr_with_expected(
                                &args[0].value,
                                Some(&ret_ty),
                                env,
                                ctx,
                            );
                            if !vty.can_coerce_to(&ret_ty) {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "`.{field}` on `{target_key}` expects `{ret_ty:?}`, got `{vty:?}`"
                                    ),
                                    args[0].span,
                                ));
                            }
                        }
                        return Some((base_ty, Origin::LocalOwned));
                    }

                    "to_return_sequence" | "and_return_sequence" => {
                        if matches!(ret_ty.as_ref(), Ty::Unit) {
                            self.errors.push(Diagnostic::new(
                                format!("cannot use `.{field}(...)` on void target `{target_key}`"),
                                span,
                            ));
                        } else if args.len() != 1 {
                            self.errors.push(Diagnostic::new(
                                format!("`.{field}` expects 1 array argument"),
                                span,
                            ));
                        } else {
                            let expected_arr = Ty::Array(ret_ty.clone());
                            let (vty, _) = self.check_expr_with_expected(
                                &args[0].value,
                                Some(&expected_arr),
                                env,
                                ctx,
                            );
                            if !vty.can_coerce_to(&expected_arr) {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "`.{field}` on `{target_key}` expects `Array[{ret_ty:?}]`, got `{vty:?}`"
                                    ),
                                    args[0].span,
                                ));
                            }
                        }
                        return Some((base_ty, Origin::LocalOwned));
                    }

                    "to_call" | "and_call" => {
                        if let Some(blk) = block {
                            let mut expected_params: Vec<Ty> = Vec::new();
                            if let Some(ref sty) = self_ty {
                                if blk.params.len() == param_tys.len() + 1 {
                                    expected_params.push(sty.as_ref().clone());
                                }
                            }
                            expected_params.extend(param_tys.iter().cloned());
                            if blk.params.len() != expected_params.len() {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "`.{field}` block on `{target_key}` expects {} parameter(s), got {}",
                                        expected_params.len(),
                                        blk.params.len()
                                    ),
                                    blk.span,
                                ));
                            } else {
                                let mut blk_env = env.clone();
                                for (pname, pty) in blk.params.iter().zip(expected_params.iter()) {
                                    blk_env.insert(
                                        pname.clone(),
                                        VarInfo::new(pty.clone(), Origin::Param),
                                    );
                                }
                                let blk_ctx = FnCtx {
                                    self_struct: None,
                                    ret_ty: ret_ty.as_ref().clone(),
                                    uses_clause: None,
                                    in_loop: false,
                                    in_trusted: ctx.in_trusted,
                                };
                                let got_ret = self.check_block_value(
                                    &blk.body,
                                    Some(&ret_ty),
                                    &mut blk_env,
                                    &blk_ctx,
                                );
                                if !matches!(ret_ty.as_ref(), Ty::Unit)
                                    && !got_ret.can_coerce_to(&ret_ty)
                                {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "`.{field}` block on `{target_key}` must return `{ret_ty:?}`, got `{got_ret:?}`"
                                        ),
                                        blk.span,
                                    ));
                                }
                            }
                        } else {
                            self.errors.push(Diagnostic::new(
                                format!("`.{field}` requires a `{{ |...| ... }}` or `do |...| ... end` block"),
                                span,
                            ));
                        }
                        return Some((base_ty, Origin::LocalOwned));
                    }

                    "once" | "twice" | "never" | "ordered" | "and_call_original" => {
                        if !args.is_empty() {
                            self.errors.push(Diagnostic::new(
                                format!("`.{field}` takes 0 arguments"),
                                span,
                            ));
                        }
                        return Some((base_ty, Origin::LocalOwned));
                    }

                    "exactly" | "at_least" | "at_most" => {
                        if args.len() != 1 {
                            self.errors.push(Diagnostic::new(
                                format!("`.{field}` expects 1 integer argument"),
                                span,
                            ));
                        } else {
                            let (nty, _) = self.check_expr(&args[0].value, env, ctx);
                            if !nty.is_numeric() && !matches!(nty, Ty::Unknown) {
                                self.errors.push(Diagnostic::new(
                                    format!("`.{field}` expects an integer, got `{nty:?}`"),
                                    args[0].span,
                                ));
                            }
                        }
                        return Some((base_ty, Origin::LocalOwned));
                    }

                    "between" => {
                        if args.len() == 1 {
                            if let ExprKind::Range { start, end, .. } = &args[0].value.kind {
                                if let Some(s) = start {
                                    let _ = self.check_expr(s, env, ctx);
                                }
                                if let Some(e) = end {
                                    let _ = self.check_expr(e, env, ctx);
                                }
                            } else {
                                self.errors.push(Diagnostic::new(
                                    "`.between(...)` expects a range like `1..3` or two integers `lo, hi`",
                                    args[0].span,
                                ));
                            }
                        } else if args.len() == 2 {
                            let _ = self.check_expr(&args[0].value, env, ctx);
                            let _ = self.check_expr(&args[1].value, env, ctx);
                        } else {
                            self.errors.push(Diagnostic::new(
                                "`.between(...)` expects a range `lo..hi` or two integers `lo, hi`",
                                span,
                            ));
                        }
                        return Some((base_ty, Origin::LocalOwned));
                    }

                    _ => {
                        self.errors.push(Diagnostic::new(
                            format!("unknown mock method `{field}`"),
                            span,
                        ));
                        return Some((base_ty, Origin::LocalOwned));
                    }
                }
            }

            // B3. Unified `Ty::Expectation(inner)` matcher calls
            if let Ty::Expectation(inner) = base_ty {
                let inner_base = inner.base_ty().clone();
                match field.as_str() {
                    "to_eq" | "not_to_eq" | "to_be_gt" | "to_be_ge" | "to_be_lt" | "to_be_le" => {
                        if args.len() != 1 {
                            self.errors.push(Diagnostic::new(
                                format!("`.{field}` expects 1 argument"),
                                span,
                            ));
                        } else {
                            let (aty, _) = self.check_expr_with_expected(
                                &args[0].value,
                                Some(&inner_base),
                                env,
                                ctx,
                            );
                            let str_compat = matches!(
                                (&inner_base, aty.base_ty()),
                                (Ty::String | Ty::Str, Ty::String | Ty::Str)
                            );
                            if !str_compat && !aty.can_coerce_to(&inner_base) {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "`.{field}` expects `{inner_base:?}`, got `{aty:?}`"
                                    ),
                                    args[0].span,
                                ));
                            }
                        }
                        return Some((Ty::Expectation(inner), Origin::LocalOwned));
                    }
                    "to_be_between" => {
                        if args.len() != 2 {
                            self.errors.push(Diagnostic::new(
                                "`.to_be_between(lo, hi)` expects 2 arguments",
                                span,
                            ));
                        } else {
                            let _ = self.check_expr_with_expected(&args[0].value, Some(&inner_base), env, ctx);
                            let _ = self.check_expr_with_expected(&args[1].value, Some(&inner_base), env, ctx);
                        }
                        return Some((Ty::Expectation(inner), Origin::LocalOwned));
                    }
                    "to_approx" => {
                        if !matches!(inner_base, Ty::Float64 | Ty::Float32 | Ty::Unknown) {
                            self.errors.push(Diagnostic::new(
                                format!("`.to_approx` requires Float64/Float32, got `{inner_base:?}`"),
                                span,
                            ));
                        }
                        for a in args {
                            let _ = self.check_expr(&a.value, env, ctx);
                        }
                        return Some((Ty::Expectation(inner), Origin::LocalOwned));
                    }
                    "to_contain" | "not_to_contain" | "to_start_with" | "to_end_with" => {
                        if !matches!(inner_base, Ty::String | Ty::Str | Ty::Unknown) {
                            self.errors.push(Diagnostic::new(
                                format!("`.{field}` requires String/StrView, got `{inner_base:?}`"),
                                span,
                            ));
                        }
                        for a in args {
                            let _ = self.check_expr(&a.value, env, ctx);
                        }
                        return Some((Ty::Expectation(inner), Origin::LocalOwned));
                    }
                    "to_have_len" => {
                        if !matches!(
                            inner_base,
                            Ty::String | Ty::Str | Ty::Bytes | Ty::Array(_) | Ty::Unknown
                        ) {
                            self.errors.push(Diagnostic::new(
                                format!("`.to_have_len` requires String/StrView/Array, got `{inner_base:?}`"),
                                span,
                            ));
                        }
                        for a in args {
                            let _ = self.check_expr(&a.value, env, ctx);
                        }
                        return Some((Ty::Expectation(inner), Origin::LocalOwned));
                    }
                    "to_include" => {
                        if let Ty::Array(elem_ty) = &inner_base {
                            if args.len() == 1 {
                                let (aty, _) = self.check_expr_with_expected(
                                    &args[0].value,
                                    Some(elem_ty),
                                    env,
                                    ctx,
                                );
                                if !aty.can_coerce_to(elem_ty) {
                                    self.errors.push(Diagnostic::new(
                                        format!("`.to_include` expects `{elem_ty:?}`, got `{aty:?}`"),
                                        args[0].span,
                                    ));
                                }
                            }
                        } else if matches!(inner_base, Ty::String | Ty::Str) {
                            for a in args {
                                let _ = self.check_expr(&a.value, env, ctx);
                            }
                        } else if !matches!(inner_base, Ty::Unknown) {
                            self.errors.push(Diagnostic::new(
                                format!("`.to_include` requires Array or String, got `{inner_base:?}`"),
                                span,
                            ));
                        }
                        return Some((Ty::Expectation(inner), Origin::LocalOwned));
                    }
                    "to_be_some_eq" => {
                        if let Ty::Option(elem) = &inner_base {
                            if args.len() == 1 {
                                let (aty, _) = self.check_expr_with_expected(
                                    &args[0].value,
                                    Some(elem),
                                    env,
                                    ctx,
                                );
                                if !aty.can_coerce_to(elem) {
                                    self.errors.push(Diagnostic::new(
                                        format!("`.to_be_some_eq` expects `{elem:?}`, got `{aty:?}`"),
                                        args[0].span,
                                    ));
                                }
                            }
                        } else if !matches!(inner_base, Ty::Unknown) {
                            self.errors.push(Diagnostic::new(
                                format!("`.to_be_some_eq` requires Option[T], got `{inner_base:?}`"),
                                span,
                            ));
                        }
                        return Some((Ty::Expectation(inner), Origin::LocalOwned));
                    }
                    "to_be_ok_eq" => {
                        if let Ty::Result(ok_ty, _) = &inner_base {
                            if args.len() == 1 {
                                let (aty, _) = self.check_expr_with_expected(
                                    &args[0].value,
                                    Some(ok_ty),
                                    env,
                                    ctx,
                                );
                                if !aty.can_coerce_to(ok_ty) {
                                    self.errors.push(Diagnostic::new(
                                        format!("`.to_be_ok_eq` expects `{ok_ty:?}`, got `{aty:?}`"),
                                        args[0].span,
                                    ));
                                }
                            }
                        } else if !matches!(inner_base, Ty::Unknown) {
                            self.errors.push(Diagnostic::new(
                                format!("`.to_be_ok_eq` requires Result[T, E], got `{inner_base:?}`"),
                                span,
                            ));
                        }
                        return Some((Ty::Expectation(inner), Origin::LocalOwned));
                    }
                    "to_be_true" | "to_be_false" | "to_be_nan" | "not_to_be_nan"
                    | "to_be_empty" | "not_to_be_empty" | "to_be_some" | "to_be_none"
                    | "to_be_ok" | "to_be_err" => {
                        self.check_expectation_zero_arg_method(&inner, field, span);
                        return Some((Ty::Expectation(inner), Origin::LocalOwned));
                    }
                    "to_satisfy" | "not_to_satisfy" => {
                        for a in args {
                            let _ = self.check_expr(&a.value, env, ctx);
                        }
                        if let Some(blk) = block {
                            let mut blk_env = env.clone();
                            if let Some(p0) = blk.params.first() {
                                blk_env.insert(
                                    p0.clone(),
                                    VarInfo::new(inner_base.clone(), Origin::Param),
                                );
                            }
                            let _ = self.check_block_value(&blk.body, Some(&Ty::Bool), &mut blk_env, ctx);
                        }
                        return Some((Ty::Expectation(inner), Origin::LocalOwned));
                    }
                    _ => {
                        self.errors.push(Diagnostic::new(
                            format!("unknown expectation matcher `{field}` on `Expectation[{inner_base:?}]`"),
                            span,
                        ));
                        return Some((Ty::Expectation(inner), Origin::LocalOwned));
                    }
                }
            }
        }

        None
    }

    pub(crate) fn expr_is_testing_receiver(expr: &Expr, env: &HashMap<String, VarInfo>) -> bool {
        match &expr.kind {
            ExprKind::Ident(name) => env.get(name).is_some_and(|vi| {
                matches!(
                    vi.ty.base_ty(),
                    Ty::MockHandle { .. } | Ty::TraitMockBuilder(_) | Ty::Expectation(_)
                )
            }),
            ExprKind::FieldAccess { base, .. } => Self::expr_is_testing_receiver(base, env),
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Ident(name) => matches!(
                    name.as_str(),
                    "allow" | "expect_call" | "expect_no_call" | "spy" | "expect"
                ),
                ExprKind::FieldAccess { base, .. } => Self::expr_is_testing_receiver(base, env),
                _ => false,
            },
            _ => false,
        }
    }

    pub(crate) fn check_mock_arg_matcher(
        &mut self,
        expr: &Expr,
        expected_ty: &Ty,
        arg_idx: usize,
        target_key: &str,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) {
        // 1. Wildcard: `any_arg` or `_`
        if let ExprKind::Ident(s) = &expr.kind {
            if s == "any_arg" || s == "_" {
                return;
            }
        }
        // 2. Predicate: `matching { |x| x > 100 }`
        if let ExprKind::Call {
            callee,
            args,
            block: Some(blk),
            ..
        } = &expr.kind
        {
            if matches!(&callee.kind, ExprKind::Ident(s) if s == "matching") && args.is_empty() {
                if blk.params.len() != 1 {
                    self.errors.push(Diagnostic::new(
                        "`matching { |x| ... }` expects exactly 1 block parameter",
                        blk.span,
                    ));
                    return;
                }
                let mut blk_env = env.clone();
                blk_env.insert(
                    blk.params[0].clone(),
                    VarInfo::new(expected_ty.clone(), Origin::Param),
                );
                let blk_ctx = FnCtx {
                    self_struct: None,
                    ret_ty: Ty::Bool,
                    uses_clause: None,
                    in_loop: false,
                    in_trusted: ctx.in_trusted,
                };
                let rty = self.check_block_value(&blk.body, Some(&Ty::Bool), &mut blk_env, &blk_ctx);
                if !matches!(rty, Ty::Bool | Ty::Unknown) {
                    self.errors.push(Diagnostic::new(
                        format!("`matching` predicate must return `Bool`, got `{rty:?}`"),
                        blk.span,
                    ));
                }
                return;
            }
        }
        // 3. Range: `in_range(0..1024)` / `in_range(0...1024)`
        if let ExprKind::Call { callee, args, .. } = &expr.kind {
            if matches!(&callee.kind, ExprKind::Ident(s) if s == "in_range") && args.len() == 1 {
                if !expected_ty.is_numeric() && !matches!(expected_ty, Ty::Unknown) {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "`in_range(...)` matcher on argument #{arg_idx} of `{target_key}` requires numeric parameter, got `{expected_ty:?}`"
                        ),
                        expr.span,
                    ));
                    return;
                }
                if let ExprKind::Range { start, end, .. } = &args[0].value.kind {
                    if let Some(s) = start {
                        let _ = self.check_expr(s, env, ctx);
                    }
                    if let Some(e) = end {
                        let _ = self.check_expr(e, env, ctx);
                    }
                } else {
                    self.errors.push(Diagnostic::new(
                        "`in_range(...)` expects a range expression like `0..1024`",
                        args[0].span,
                    ));
                }
                return;
            }
        }
        // 4. Exact value match
        let (vty, _) = self.check_expr_with_expected(expr, Some(expected_ty), env, ctx);
        let str_compat = matches!(
            (expected_ty.base_ty(), vty.base_ty()),
            (Ty::String | Ty::Str, Ty::String | Ty::Str)
        );
        if !str_compat && !vty.can_coerce_to(expected_ty) {
            self.errors.push(Diagnostic::new(
                format!(
                    "`.with(...)` argument #{arg_idx} on `{target_key}` expects `{expected_ty:?}`, got `{vty:?}`"
                ),
                expr.span,
            ));
        }
    }
}
