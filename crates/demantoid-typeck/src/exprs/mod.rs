mod call;
mod field_access;
mod helpers;
mod lambda;

use std::collections::{HashMap, HashSet};

use demantoid_ast::*;

use crate::{Checker, FnCtx, Origin, Ty, VarInfo, MAX_TYPECK_DEPTH};

impl Checker {
    pub(crate) fn check_expr_with_expected(
        &mut self,
        expr: &Expr,
        expected: Option<&Ty>,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> (Ty, Origin) {
        if self.depth >= MAX_TYPECK_DEPTH {
            if !self.depth_exceeded {
                self.depth_exceeded = true;
                self.errors.push(
                    Diagnostic::new(
                        format!("maximum nesting depth ({MAX_TYPECK_DEPTH}) exceeded during type checking"),
                        expr.span,
                    )
                    .with_code("T0012")
                    .with_label("expression nesting is too deep")
                    .with_help("split deeply nested expressions into local variables or helper functions"),
                );
            }
            return (Ty::Unknown, Origin::LocalOwned);
        }
        self.depth += 1;
        let res = self.check_expr_with_expected_inner(expr, expected, env, ctx);
        self.depth -= 1;
        res
    }

    pub(crate) fn check_expr_with_expected_inner(
        &mut self,
        expr: &Expr,
        expected: Option<&Ty>,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> (Ty, Origin) {
        if let ExprKind::Lambda {
            params,
            param_types,
            ret_ty,
            body,
            block_body,
        } = &expr.kind
        {
            return self.check_lambda(
                params,
                param_types,
                ret_ty.as_ref(),
                body,
                block_body.as_deref(),
                expected,
                env,
                ctx,
            );
        }
        // Allow 0-arg function name `my_thunk` where `Fn() -> R` is expected!
        if let Some(Ty::Fn {
            params: exp_params, ..
        }) = expected.map(Ty::base_ty)
        {
            if exp_params.is_empty() {
                if let ExprKind::Ident(name) = &expr.kind {
                    if !env.contains_key(name) {
                        if let Some(sig) = self.functions.get(name) {
                            if sig.params.is_empty() {
                                return (
                                    Ty::Fn {
                                        params: Vec::new(),
                                        ret: Box::new(sig.ret.clone()),
                                    },
                                    Origin::StaticLit,
                                );
                            }
                        }
                    }
                } else if let ExprKind::FieldAccess { base, field, .. } = &expr.kind {
                    let mod_name = match &base.kind {
                        ExprKind::Ident(bname) if !env.contains_key(bname) => {
                            self.import_aliases.get(bname).cloned().or_else(|| {
                                if self
                                    .module_pub_fns
                                    .contains_key(&(bname.clone(), field.clone()))
                                {
                                    Some(bname.clone())
                                } else {
                                    None
                                }
                            })
                        }
                        _ => Self::extract_dotted_ident(base)
                            .and_then(|d| self.import_aliases.get(&d).cloned()),
                    };
                    if let Some(m) = mod_name {
                        if let Some(sig) = self.module_pub_fns.get(&(m, field.clone())) {
                            if sig.params.is_empty() {
                                return (
                                    Ty::Fn {
                                        params: Vec::new(),
                                        ret: Box::new(sig.ret.clone()),
                                    },
                                    Origin::StaticLit,
                                );
                            }
                        }
                    }
                }
            }
        }
        // Bidirectional literal inference: unsuffixed `10` / `0.5` adopt the expected numeric type!
        if let Some(exp) = expected.map(Ty::base_ty) {
            if Self::is_unsuffixed_int_lit(expr) && exp.is_int() {
                return (exp.clone(), Origin::StaticLit);
            }
            if Self::is_unsuffixed_float_lit(expr) && exp.is_float() {
                return (exp.clone(), Origin::StaticLit);
            }
            if let (ExprKind::ArrayLit(elems), Ty::Array(exp_elem)) = (&expr.kind, exp) {
                if elems.is_empty() {
                    if self.no_alloc {
                        self.errors.push(
                            Diagnostic::new(
                                "dynamic array literal `[...]` allocates on the heap, which is forbidden in a `no_alloc` module; use `FixedArray`",
                                expr.span,
                            )
                            .with_code("N0001")
                            .with_label("heap allocation forbidden in `no_alloc`")
                            .with_help("use `FixedArray[T, N]` (stack-allocated) instead of a dynamic `[...]` literal"),
                        );
                    }
                    return (Ty::Array(exp_elem.clone()), Origin::LocalOwned);
                }
            }
            if let (ExprKind::MapLit(entries), Ty::Map(ek, ev)) = (&expr.kind, exp) {
                if entries.is_empty() {
                    if self.no_alloc {
                        self.errors.push(
                            Diagnostic::new(
                                "map literal `{...}` allocates on the heap, which is forbidden in a `no_alloc` module",
                                expr.span,
                            )
                            .with_code("N0001")
                            .with_label("heap allocation forbidden in `no_alloc`")
                            .with_help("avoid map literals in `no_alloc` modules"),
                        );
                    }
                    return (Ty::Map(ek.clone(), ev.clone()), Origin::LocalOwned);
                }
            }
        }
        // Propagate expected `Array[Fn(...)]` element type into array literal elements!
        if let (ExprKind::ArrayLit(elems), Some(Ty::Array(exp_elem))) =
            (&expr.kind, expected.map(Ty::base_ty))
        {
            if matches!(exp_elem.base_ty(), Ty::Fn { .. }) {
                if self.no_alloc {
                    self.errors.push(
                        Diagnostic::new(
                            "dynamic array literal `[...]` allocates on the heap, which is forbidden in a `no_alloc` module; use `FixedArray`",
                            expr.span,
                        )
                        .with_code("N0001")
                        .with_label("heap allocation forbidden in `no_alloc`")
                        .with_help("use `FixedArray[T, N]` (stack-allocated) instead of a dynamic `[...]` literal"),
                    );
                }
                for e in elems {
                    let (t, _) = self.check_expr_with_expected(e, Some(exp_elem), env, ctx);
                    if !t.can_coerce_to(exp_elem) {
                        let exp_s = exp_elem.display_name();
                        let got_s = t.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "type mismatch in array literal: expected `{exp_s}`, found `{got_s}`"
                                ),
                                e.span,
                            )
                            .with_code("T0001")
                            .with_label(format!("expected `{exp_s}`, found `{got_s}`")),
                        );
                    }
                }
                return (Ty::Array(exp_elem.clone()), Origin::LocalOwned);
            }
        }
        self.check_expr(expr, env, ctx)
    }


    pub(crate) fn check_expr(
        &mut self,
        expr: &Expr,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> (Ty, Origin) {
        match &expr.kind {
            ExprKind::IntLit(raw) => (Self::parse_int_lit_ty(raw), Origin::StaticLit),
            ExprKind::FloatLit(raw) => (Self::parse_float_lit_ty(raw), Origin::StaticLit),
            ExprKind::CharLit(_) => (Ty::Char, Origin::StaticLit),
            ExprKind::BoolLit(_) => (Ty::Bool, Origin::StaticLit),
            ExprKind::Nil => (Ty::Option(Box::new(Ty::Unknown)), Origin::StaticLit),
            ExprKind::StringLit(_) => (Ty::String, Origin::StaticLit),
            ExprKind::Symbol(_) => (Ty::Str, Origin::StaticLit),
            ExprKind::InterpolatedString(parts) => {
                if self.no_alloc {
                    self.errors.push(
                        Diagnostic::new(
                            "string interpolation allocates dynamic memory, which is forbidden in a `no_alloc` module",
                            expr.span,
                        )
                        .with_code("N0001")
                        .with_label("`#{...}` allocates a heap `String`")
                        .with_help("use static `StrView` literals or write directly into a fixed `Bytes` buffer"),
                    );
                }
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        let (ety, _) = self.check_expr(e, env, ctx);
                        if matches!(ety.base_ty(), Ty::Struct { .. })
                            && self.resolve_operator_method(&ety, "to_s").is_none()
                        {
                            let ety_s = ety.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "cannot interpolate `{ety_s}` in string: type does not implement `Printable` (`to_s`)"
                                    ),
                                    e.span,
                                )
                                .with_code("T0007")
                                .with_label(format!("`{ety_s}` does not implement `Printable`"))
                                .with_help(format!("add `#[derive(Printable)]` or `impl Printable for {ety_s}`")),
                            );
                        }
                    }
                }
                (Ty::String, Origin::LocalOwned)
            }
            ExprKind::Ident(name) => {
                if let Some(info) = env.get(name).cloned() {
                    if info.moved {
                        let mut diag = Diagnostic::new(
                            format!(
                                "use of moved value `{name}` (ownership was already transferred via `take`)"
                            ),
                            expr.span,
                        )
                        .with_code("M0001")
                        .with_label(format!("`{name}` used here after move"))
                        .with_help(
                            "ownership of this value was already transferred (via `take` or `consumes`); pass by borrow or `.clone` first if you need to reuse it",
                        );
                        if let Some(mspan) = info.moved_span {
                            diag = diag.with_secondary_label(mspan, format!("`{name}` was moved here"));
                        }
                        self.errors.push(diag);
                    }
                    if let Some(mspan) = info.invalidated_span {
                        let pool_desc = info
                            .cursor_pool_root
                            .as_deref()
                            .unwrap_or("pool");
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "cannot use `PoolCursor` `{name}` after mutating backing `Pool` `{pool_desc}` (MVS exclusive mutability)"
                                ),
                                expr.span,
                            )
                            .with_code("M0004")
                            .with_label(format!("`{name}` used here after `{pool_desc}` was mutated"))
                            .with_secondary_label(mspan, format!("`{pool_desc}` was mutated here"))
                            .with_help(format!(
                                "re-acquire a fresh cursor via `{pool_desc}.at(h)` after mutating `{pool_desc}`, or extract `{name}.handle` beforehand"
                            )),
                        );
                    }
                    (info.ty, info.origin)
                } else if let Some(cty) = self.consts.get(name).or_else(|| {
                    self.module_pub_consts
                        .iter()
                        .find(|((_, c), _)| c == name)
                        .map(|(_, t)| t)
                }) {
                    (cty.clone(), Origin::StaticLit)
                } else if let Some((sty, is_mut)) = self.statics.get(name).cloned() {
                    if is_mut && !ctx.in_trusted {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "accessing `static mut` `{name}` requires a `trusted(reason: \"...\")` block"
                                ),
                                expr.span,
                            )
                            .with_code("K0006"),
                        );
                    }
                    (sty, Origin::StaticLit)
                } else if let Some(st) = self.structs.get(name) {
                    (
                        Ty::Struct {
                            name: st.name.clone(),
                            is_view: st.is_view,
                        },
                        Origin::StaticLit,
                    )
                } else if name == "None" {
                    (Ty::Option(Box::new(Ty::Unknown)), Origin::StaticLit)
                } else if name == "Unit" {
                    (Ty::Unit, Origin::StaticLit)
                } else if self.enums.contains_key(name) {
                    (Ty::Enum(name.clone()), Origin::StaticLit)
                } else if let Some(sig) = ctx.self_struct.as_ref().and_then(|s| {
                    self.methods
                        .get(&(s.clone(), name.clone()))
                        .or_else(|| self.traits.get(s).and_then(|t| t.method_sigs.get(name)))
                        .or_else(|| {
                            self.trait_impls.get(s).and_then(|impld| {
                                impld
                                    .iter()
                                    .find_map(|tr| self.traits.get(tr).and_then(|t| t.method_sigs.get(name)))
                            })
                        })
                })
                .cloned()
                {
                    if sig.params.is_empty() {
                        self.check_trusted_call_requirement(&sig, expr.span, ctx);
                        (sig.effective_ret(), Origin::StaticLit)
                    } else {
                        (
                            Ty::Fn {
                                params: sig.params.iter().map(|(_, _, t)| t.clone()).collect(),
                                ret: Box::new(sig.ret.clone()),
                            },
                            Origin::StaticLit,
                        )
                    }
                } else if ctx.self_struct.as_ref().is_some_and(|s| {
                    self.traits.get(s).is_some_and(|t| t.all_methods.contains(name))
                        || self.trait_impls.get(s).is_some_and(|impld| {
                            impld.iter().any(|tr| {
                                self.traits.get(tr).is_some_and(|t| t.all_methods.contains(name))
                            })
                        })
                }) {
                    (Ty::Unknown, Origin::StaticLit)
                } else if let Some(sig) = self
                    .functions
                    .get(name)
                    .or_else(|| {
                        self.module_pub_fns
                            .iter()
                            .find(|((_, f), _)| f == name)
                            .map(|(_, sig)| sig)
                    })
                    .cloned()
                {
                    if sig.params.is_empty() {
                        self.check_trusted_call_requirement(&sig, expr.span, ctx);
                        (sig.effective_ret(), Origin::StaticLit)
                    } else {
                        (
                            Ty::Fn {
                                params: sig.params.iter().map(|(_, _, t)| t.clone()).collect(),
                                ret: Box::new(sig.ret.clone()),
                            },
                            Origin::StaticLit,
                        )
                    }
                } else if self.traits.contains_key(name)
                    || self.type_aliases.contains_key(name)
                    || self.import_aliases.contains_key(name)
                    || self.extern_libs.contains(name)
                    || self.factories.contains_key(name)
                    || self.active_type_params.contains(name)
                    || self.module_pub_fns.keys().any(|(m, _)| m == name)
                    || self.module_pub_consts.keys().any(|(m, _)| m == name)
                    || matches!(
                        name.as_str(),
                        "puts"
                            | "print"
                            | "eprint"
                            | "eputs"
                            | "assert"
                            | "panic"
                            | "Some"
                            | "Ok"
                            | "Err"
                            | "task_scope"
                            | "io_scope"
                            | "spawn_detached"
                            | "region"
                            | "describe"
                            | "context"
                            | "it"
                            | "before"
                            | "after"
                            | "expect"
                            | "mock"
                            | "spy"
                            | "expect_call"
                            | "expect_no_call"
                            | "any_arg"
                            | "in_range"
                            | "matching"
                            | "old"
                            | "forall"
                            | "exists"
                            | "Factory"
                            | "Ptr"
                            | "Simd"
                            | "Array"
                            | "String"
                            | "Map"
                            | "Hash"
                            | "Set"
                            | "Deque"
                            | "Pool"
                            | "PoolCursor"
                            | "Handle"
                            | "Shared"
                            | "Box"
                            | "FixedArray"
                            | "Result"
                            | "Option"
                            | "Vec"
                            | "GpuSlice"
                            | "AtomicI64"
                            | "AtomicU64"
                            | "AtomicI32"
                            | "AtomicU32"
                            | "AtomicBool"
                            | "BitOnesIter"
                            | "Range"
                            | "Bool"
                            | "Char"
                            | "Int"
                            | "Int8"
                            | "Int16"
                            | "Int32"
                            | "Int64"
                            | "Int128"
                            | "I8"
                            | "I16"
                            | "I32"
                            | "I64"
                            | "I128"
                            | "ISize"
                            | "UInt"
                            | "UInt8"
                            | "UInt16"
                            | "UInt32"
                            | "UInt64"
                            | "UInt128"
                            | "U8"
                            | "U16"
                            | "U32"
                            | "U64"
                            | "U128"
                            | "Byte"
                            | "Size"
                            | "USize"
                            | "Float"
                            | "Float16"
                            | "BFloat16"
                            | "Float32"
                            | "Float64"
                            | "Float8E4M3"
                            | "Float8E5M2"
                            | "Float4E2M1"
                            | "Float4x2"
                            | "FP4x2"
                            | "F32"
                            | "F64"
                            | "u8x16"
                            | "u8x32"
                            | "i8x16"
                            | "i32x4"
                            | "i32x8"
                            | "u32x4"
                            | "u64x2"
                            | "u64x4"
                            | "f16x8"
                            | "bf16x8"
                            | "f32x4"
                            | "f32x8"
                            | "f64x2"
                            | "f64x4"
                            | "StrView"
                            | "Bytes"
                            | "CStr"
                            | "RawPtr"
                            | "Path"
                            | "Region"
                            | "Math"
                            | "Bits"
                            | "Cpu"
                            | "Gpu"
                            | "gpu"
                            | "Clock"
                            | "Env"
                            | "File"
                            | "Ffi"
                            | "Html"
                            | "CryptoHw"
                            | "CryptoRt"
                            | "Seq"
                            | "Target"
                            | "Mem"
                            | "Atomic"
                            | "self"
                    )
                {
                    (Ty::Unknown, Origin::StaticLit)
                } else {
                    let mut diag = Diagnostic::new(
                        format!("undefined variable or symbol `{name}`"),
                        expr.span,
                    )
                    .with_code("T0002")
                    .with_label(format!("`{name}` is not defined in this scope"));
                    let candidates = env
                        .keys()
                        .chain(self.consts.keys())
                        .chain(self.functions.keys())
                        .map(String::as_str);
                    if let Some(cand) = Self::closest_match(name, candidates) {
                        diag = diag
                            .with_help(format!("did you mean `{cand}`?"))
                            .with_fix_it(expr.span, cand, format!("replace with `{cand}`"));
                    }
                    self.errors.push(diag);
                    (Ty::Unknown, Origin::StaticLit)
                }
            }
            ExprKind::FieldRef(field) => {
                self.check_field_access_uses(field, false, expr.span, ctx);
                let ty = if let Some(sname) = ctx.self_struct.as_ref() {
                    if let Some(st) = self.structs.get(sname).cloned() {
                        if let Some(fty) = st.field_map.get(field) {
                            fty.clone()
                        } else {
                            let mut diag = Diagnostic::new(
                                format!("unknown field `@{field}` on struct `{sname}`"),
                                expr.span,
                            )
                            .with_code("T0003")
                            .with_label(format!("no field `@{field}` on `{sname}`"));
                            if let Some(cand) = Self::closest_match(
                                field,
                                st.field_map.keys().map(String::as_str),
                            ) {
                                diag = diag.with_help(format!("did you mean `@{cand}`?"));
                            }
                            self.errors.push(diag);
                            Ty::Unknown
                        }
                    } else {
                        Ty::Unknown
                    }
                } else {
                    Ty::Unknown
                };
                (ty, Origin::Param)
            }
            ExprKind::ArrayLit(elems) => {
                if self.no_alloc {
                    self.errors.push(
                        Diagnostic::new(
                            "dynamic array literal `[...]` allocates on the heap, which is forbidden in a `no_alloc` module; use `FixedArray`",
                            expr.span,
                        )
                        .with_code("N0001")
                        .with_label("heap allocation forbidden in `no_alloc`")
                        .with_help("use `FixedArray[T, N]` (stack-allocated) instead of a dynamic `[...]` literal"),
                    );
                }
                let mut elem_ty = Ty::Unknown;
                for e in elems {
                    let t = if let ExprKind::Spread(inner) = &e.kind {
                        let (inner_ty, _) = self.check_expr(inner, env, ctx);
                        match inner_ty.base_ty() {
                            Ty::Array(et) | Ty::FixedArray(et, _) => (**et).clone(),
                            Ty::Unknown | Ty::TypeParam(_) => Ty::Unknown,
                            other => {
                                let other_s = other.display_name();
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "cannot spread non-array type `{other_s}` inside array literal"
                                        ),
                                        e.span,
                                    )
                                    .with_code("T0009")
                                    .with_label(format!("`{other_s}` cannot be spread with `*`"))
                                    .with_help("only `Array[T]` and `FixedArray[T, N]` can be spread inside `[...]`"),
                                );
                                Ty::Unknown
                            }
                        }
                    } else {
                        self.check_expr(e, env, ctx).0
                    };
                    if t.contains_view() {
                        self.errors.push(
                            Diagnostic::new(
                                "cannot store second-class view inside dynamic `Array` (MVS rule: views never escape into heap containers)",
                                e.span,
                            )
                            .with_code("M0005")
                            .with_label("view cannot be stored in heap-allocated `Array`")
                            .with_help("convert the view to an owned value (e.g. `.to_string`) before storing it"),
                        );
                    }
                    if matches!(elem_ty, Ty::Unknown) {
                        elem_ty = t;
                    } else if !t.can_coerce_to(&elem_ty) {
                        // Heterogeneous structs (e.g. `[take btn, take lbl]` -> `Array[any Widget]`)
                        // widen to `Ty::Unknown` rather than rejecting trait-object arrays.
                        if matches!(
                            (elem_ty.base_ty(), t.base_ty()),
                            (Ty::Struct { .. }, Ty::Struct { .. })
                        ) {
                            elem_ty = Ty::Unknown;
                        } else {
                            let exp_s = elem_ty.display_name();
                            let got_s = t.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "type mismatch in array literal: expected `{exp_s}`, found `{got_s}`"
                                    ),
                                    e.span,
                                )
                                .with_code("T0001")
                                .with_label(format!("expected `{exp_s}`, found `{got_s}`"))
                                .with_help("all elements in an array literal must have the same type"),
                            );
                        }
                    }
                }
                (Ty::Array(Box::new(elem_ty)), Origin::LocalOwned)
            }
            ExprKind::Tuple(elems) => {
                let mut tys = Vec::new();
                let mut origin = Origin::StaticLit;
                for e in elems {
                    let (t, o) = self.check_expr(e, env, ctx);
                    if o == Origin::LocalOwned {
                        origin = Origin::LocalOwned;
                    } else if o == Origin::Param && origin == Origin::StaticLit {
                        origin = Origin::Param;
                    }
                    tys.push(t);
                }
                (Ty::Tuple(tys), origin)
            }
            ExprKind::Unary { op, expr: inner } => {
                match op {
                    UnaryOp::Take => {
                        let (ty, _) = self.check_expr(inner, env, ctx);
                        if let ExprKind::Ident(name) = &inner.kind {
                            let is_copy = env
                                .get(name)
                                .map(|v| self.is_ty_copy(&v.ty))
                                .unwrap_or(true);
                            if !is_copy {
                                if let Some(v) = env.get_mut(name) {
                                    v.moved = true;
                                    v.moved_span = Some(expr.span);
                                }
                            }
                        }
                        (ty, Origin::LocalOwned)
                    }
                    UnaryOp::Mut => {
                        if let ExprKind::FieldAccess { base, field, .. } = &inner.kind {
                            let (bty, _) = self.check_expr(base, env, ctx);
                            if let Ty::Struct { name: sname, .. } = bty.base_ty() {
                                if self.structs.get(sname).is_some_and(|st| st.is_packed) {
                                    self.errors.push(
                                        Diagnostic::new(
                                            format!(
                                                "cannot take mutable reference to field `{field}` of `#[repr(packed)]` struct `{sname}`"
                                            ),
                                            expr.span,
                                        )
                                        .with_code("K0008")
                                        .with_help("copy the field by value into a local variable instead"),
                                    );
                                }
                            }
                        }
                        if let Some(root_field) = Self::extract_root_field_ref(inner) {
                            self.check_field_access_uses(root_field, true, expr.span, ctx);
                        } else {
                            let mut cur = inner.as_ref();
                            while let ExprKind::FieldAccess { base, .. }
                            | ExprKind::Index { base, .. } = &cur.kind
                            {
                                cur = base;
                            }
                            if let ExprKind::Ident(root) = &cur.kind {
                                if !env.contains_key(root) {
                                    let mut diag = Diagnostic::new(
                                        format!(
                                            "cannot pass undeclared variable `{root}` as `mut` argument"
                                        ),
                                        inner.span,
                                    )
                                    .with_code("T0002")
                                    .with_label(format!("`{root}` is not declared in this scope"));
                                    if let Some(cand) = Self::closest_match(root, env.keys().map(String::as_str)) {
                                        diag = diag.with_help(format!("did you mean `{cand}`?"));
                                    } else {
                                        diag = diag.with_help(format!("declare `{root}` before passing `mut {root}`"));
                                    }
                                    self.errors.push(diag);
                                }
                            }
                        }
                        self.check_expr(inner, env, ctx)
                    }
                    UnaryOp::Not => {
                        let (ty, _) = self.check_expr(inner, env, ctx);
                        let tb = ty.base_ty();
                        if let Ty::SimdVec(elem, n) = tb {
                            if !matches!(elem.base_ty(), Ty::Bool) && !elem.is_unresolved() {
                                let ty_s = ty.display_name();
                                self.errors.push(
                                    Diagnostic::new(
                                        format!("cannot apply `!` to `{ty_s}` (expected `Bool` or SIMD bool mask)"),
                                        expr.span,
                                    )
                                    .with_code("T0009")
                                    .with_label(format!("expected `Bool` or SIMD bool mask, found `{ty_s}`")),
                                );
                            }
                            (Ty::SimdVec(Box::new(Ty::Bool), *n), Origin::StaticLit)
                        } else {
                            if !matches!(tb, Ty::Bool) && !ty.is_unresolved() {
                                let ty_s = ty.display_name();
                                self.errors.push(
                                    Diagnostic::new(
                                        format!("cannot apply `!` to `{ty_s}` (expected `Bool`)"),
                                        expr.span,
                                    )
                                    .with_code("T0009")
                                    .with_label(format!("expected `Bool`, found `{ty_s}`"))
                                    .with_help("for bitwise inversion of integers, use `x ^ 0xFF` (XOR mask); for booleans, use `!cond`"),
                                );
                            }
                            (Ty::Bool, Origin::StaticLit)
                        }
                    }
                    UnaryOp::Neg => {
                        let (ty, _) = self.check_expr(inner, env, ctx);
                        let tb = ty.base_ty();
                        let ok = ty.is_unresolved()
                            || ty.is_int()
                            || ty.is_float()
                            || matches!(tb, Ty::TypeParam(_))
                            || matches!(tb, Ty::SimdVec(e, _) if e.is_int() || e.is_float() || e.is_unresolved());
                        if ok {
                            (ty, Origin::StaticLit)
                        } else if let Some(sig) = self.resolve_operator_method(&ty, "neg") {
                            (sig.ret, Origin::StaticLit)
                        } else {
                            let ty_s = ty.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!("cannot apply unary `-` to non-numeric type `{ty_s}` (implement `Neg` trait to overload `-`)"),
                                    expr.span,
                                )
                                .with_code("T0009")
                                .with_label(format!("`{ty_s}` does not support unary `-`"))
                                .with_help(format!("implement `impl Neg for {ty_s}` or convert to a signed numeric type")),
                            );
                            (ty, Origin::StaticLit)
                        }
                    }
                    UnaryOp::Try => {
                        let (ty, origin) = self.check_expr(inner, env, ctx);
                        let unwrapped = match ty {
                            Ty::Result(ok, _) => *ok,
                            Ty::Option(val) => *val,
                            other => other,
                        };
                        (unwrapped, origin)
                    }
                }
            }
            ExprKind::Binary { op, left, right } => {
                let (lt, lo, rt, ro) = match op {
                    BinOp::And | BinOp::Implies => {
                        let (lt, lo) = self.check_expr(left, env, ctx);
                        let narrows = Self::extract_narrowings_when_true(left);
                        let (rt, ro) = if narrows.is_empty() {
                            self.check_expr(right, env, ctx)
                        } else {
                            let mut r_env = env.clone();
                            for name in narrows {
                                Self::narrow_var_to_inner(&mut r_env, &name);
                            }
                            let res = self.check_expr(right, &mut r_env, ctx);
                            Self::propagate_moves(env, &r_env);
                            res
                        };
                        (lt, lo, rt, ro)
                    }
                    BinOp::Or => {
                        let (lt, lo) = self.check_expr(left, env, ctx);
                        let narrows = Self::extract_narrowings_when_false(left);
                        let (rt, ro) = if narrows.is_empty() {
                            self.check_expr(right, env, ctx)
                        } else {
                            let mut r_env = env.clone();
                            for name in narrows {
                                Self::narrow_var_to_inner(&mut r_env, &name);
                            }
                            let res = self.check_expr(right, &mut r_env, ctx);
                            Self::propagate_moves(env, &r_env);
                            res
                        };
                        (lt, lo, rt, ro)
                    }
                    _ if Self::is_unsuffixed_int_lit(left) || Self::is_unsuffixed_float_lit(left) => {
                        let (rt, ro) = self.check_expr(right, env, ctx);
                        let (lt, lo) = self.check_expr_with_expected(left, Some(&rt), env, ctx);
                        (lt, lo, rt, ro)
                    }
                    _ => {
                        let (lt, lo) = self.check_expr(left, env, ctx);
                        let (rt, ro) = self.check_expr_with_expected(right, Some(&lt), env, ctx);
                        (lt, lo, rt, ro)
                    }
                };
                if *op == BinOp::In && !matches!(right.kind, ExprKind::Range { .. }) {
                    let rhs_ok = matches!(
                        rt.base_ty(),
                        Ty::Tuple(_)
                            | Ty::Array(_)
                            | Ty::FixedArray(_, _)
                            | Ty::Map(_, _)
                            | Ty::Str
                            | Ty::String
                            | Ty::Bytes
                            | Ty::Struct { .. }
                            | Ty::Trait(_)
                            | Ty::AnyTrait(_)
                            | Ty::TypeParam(_)
                            | Ty::Unknown
                    );
                    if !rhs_ok {
                        let rt_s = rt.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "right-hand side of `in` must be a Range, Tuple, Array, Map, Set, or Str; found `{rt_s}`"
                                ),
                                right.span,
                            )
                            .with_code("T0009")
                            .with_label(format!("cannot check membership in `{rt_s}`")),
                        );
                    }
                }
                if self.no_alloc
                    && *op == BinOp::Add
                    && (matches!(lt.base_ty(), Ty::String | Ty::Str)
                        || matches!(rt.base_ty(), Ty::String | Ty::Str))
                {
                    self.errors.push(
                        Diagnostic::new(
                            "string concatenation (`+`) allocates on the heap, which is forbidden in a `no_alloc` module",
                            expr.span,
                        )
                        .with_code("N0001")
                        .with_label("`+` on strings allocates a new heap `String`")
                        .with_help("write into a fixed stack buffer (`FixedArray[UInt8, N]`) instead of concatenating strings"),
                    );
                }
                if *op == BinOp::Shl && matches!(lt.base_ty(), Ty::String) {
                    if self.no_alloc {
                        let lt_s = lt.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "operator `<<` on `{lt_s}` may allocate on the heap, which is forbidden in a `no_alloc` module"
                                ),
                                expr.span,
                            )
                            .with_code("N0001")
                            .with_label("`<<` may grow heap capacity in `no_alloc`")
                            .with_help("use a fixed-capacity buffer in `no_alloc` code"),
                        );
                    }
                    self.check_string_receiver_mutable(left, "`<<`", expr.span, env, ctx);
                }
                let ty = match op {
                    BinOp::Eq
                    | BinOp::Ne
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge => {
                        let op_str = match op {
                            BinOp::Eq => "==",
                            BinOp::Ne => "!=",
                            BinOp::Lt => "<",
                            BinOp::Le => "<=",
                            BinOp::Gt => ">",
                            BinOp::Ge => ">=",
                            _ => "==",
                        };
                        if !Self::tys_comparable(&lt, &rt) {
                            let lt_s = lt.display_name();
                            let rt_s = rt.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "cannot compare incompatible types `{lt_s}` and `{rt_s}` with `{op_str}`"
                                    ),
                                    expr.span,
                                )
                                .with_code("T0009")
                                .with_label(format!("cannot compare `{lt_s}` with `{rt_s}`"))
                                .with_help("convert both sides to the same type before comparing"),
                            );
                        } else if matches!(lt.base_ty(), Ty::Struct { .. })
                            && matches!(rt.base_ty(), Ty::Struct { .. })
                        {
                            if matches!(op, BinOp::Eq | BinOp::Ne) {
                                if self.resolve_operator_method(&lt, "equals?").is_none() {
                                    let lt_s = lt.display_name();
                                    self.errors.push(
                                        Diagnostic::new(
                                            format!(
                                                "cannot compare `{lt_s}` with `{op_str}`: type does not implement `Equatable` (add `#[derive(Equatable)]` or `impl Equatable`)"
                                            ),
                                            expr.span,
                                        )
                                        .with_code("T0007")
                                        .with_label(format!("`{lt_s}` does not implement `Equatable`"))
                                        .with_help(format!("add `#[derive(Equatable)]` above `struct {lt_s}`")),
                                    );
                                }
                            } else if self.resolve_operator_method(&lt, "compare").is_none() {
                                let lt_s = lt.display_name();
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "cannot order `{lt_s}` with `{op_str}`: type does not implement `Comparable` (add `#[derive(Comparable)]` or `impl Comparable`)"
                                        ),
                                        expr.span,
                                    )
                                    .with_code("T0007")
                                    .with_label(format!("`{lt_s}` does not implement `Comparable`"))
                                    .with_help(format!("add `#[derive(Comparable)]` above `struct {lt_s}`")),
                                );
                            }
                        } else if matches!(lt.base_ty(), Ty::Enum(_))
                            && matches!(rt.base_ty(), Ty::Enum(_))
                            && matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge)
                            && self.resolve_operator_method(&lt, "compare").is_none()
                        {
                            let lt_s = lt.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "cannot order `{lt_s}` with `{op_str}`: type does not implement `Comparable` (add `#[derive(Comparable)]` or `impl Comparable`)"
                                    ),
                                    expr.span,
                                )
                                .with_code("T0007")
                                .with_label(format!("`{lt_s}` does not implement `Comparable`"))
                                .with_help(format!("add `#[derive(Comparable)]` above `enum {lt_s}`")),
                            );
                        }
                        if let Ty::SimdVec(_, n) = lt.base_ty() {
                            Ty::SimdVec(Box::new(Ty::Bool), *n)
                        } else {
                            Ty::Bool
                        }
                    }
                    BinOp::In => Ty::Bool,
                    BinOp::And | BinOp::Or | BinOp::Implies => {
                        let op_str = match op {
                            BinOp::And => "&&",
                            BinOp::Or => "||",
                            _ => "==>",
                        };
                        if !matches!(lt.base_ty(), Ty::Bool) && !lt.is_unresolved() {
                            let lt_s = lt.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!("left-hand side of `{op_str}` must be `Bool`, found `{lt_s}`"),
                                    left.span,
                                )
                                .with_code("T0009")
                                .with_label(format!("expected `Bool`, found `{lt_s}`")),
                            );
                        }
                        if !matches!(rt.base_ty(), Ty::Bool) && !rt.is_unresolved() {
                            let rt_s = rt.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!("right-hand side of `{op_str}` must be `Bool`, found `{rt_s}`"),
                                    right.span,
                                )
                                .with_code("T0009")
                                .with_label(format!("expected `Bool`, found `{rt_s}`")),
                            );
                        }
                        Ty::Bool
                    }
                    BinOp::Coalesce => match lt {
                        Ty::Option(inner) => {
                            if matches!(inner.as_ref(), Ty::Unknown) {
                                rt
                            } else {
                                let opt_lt = Ty::Option(inner.clone());
                                if !rt.can_coerce_to(&inner) && !rt.can_coerce_to(&opt_lt) {
                                    let inner_s = inner.display_name();
                                    let rt_s = rt.display_name();
                                    self.errors.push(
                                        Diagnostic::new(
                                            format!(
                                                "type mismatch in `??` fallback: expected `{inner_s}`, found `{rt_s}`"
                                            ),
                                            right.span,
                                        )
                                        .with_code("T0001")
                                        .with_label(format!("expected `{inner_s}`, found `{rt_s}`"))
                                        .with_help(format!("provide a fallback value of type `{inner_s}`")),
                                    );
                                }
                                *inner
                            }
                        }
                        other => {
                            if !other.is_unresolved() {
                                let other_s = other.display_name();
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "left-hand side of `??` must be an `Option[T]`, found `{other_s}`"
                                        ),
                                        left.span,
                                    )
                                    .with_code("T0008")
                                    .with_label(format!("expected `Option[T]`, found `{other_s}`"))
                                    .with_help("`??` unwraps an `Option[T]` with a default value"),
                                );
                            }
                            other
                        }
                    },
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                        self.check_arith_binop(*op, &lt, &rt, expr.span)
                    }
                    BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr => {
                        self.check_bitwise_binop(*op, &lt, &rt, expr.span)
                    }
                };
                let orig = if *op == BinOp::Coalesce {
                    Self::merge_origin(lo, ro)
                } else {
                    Origin::StaticLit
                };
                (ty, orig)
            }
            ExprKind::Range { start, end, .. } => {
                let st = start.as_ref().map(|s| (self.check_expr(s, env, ctx).0, s.span));
                let et = end.as_ref().map(|e| (self.check_expr(e, env, ctx).0, e.span));
                let valid_bound = |t: &Ty| {
                    t.is_int() || matches!(t.base_ty(), Ty::Char) || t.is_unresolved()
                };
                if let Some((ref t, sp)) = st {
                    if !valid_bound(t) {
                        let t_s = t.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!("range start must be an integer or `Char`, found `{t_s}`"),
                                sp,
                            )
                            .with_code("T0009")
                            .with_label(format!("expected integer or `Char`, found `{t_s}`")),
                        );
                    }
                }
                if let Some((ref t, sp)) = et {
                    if !valid_bound(t) {
                        let t_s = t.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!("range end must be an integer or `Char`, found `{t_s}`"),
                                sp,
                            )
                            .with_code("T0009")
                            .with_label(format!("expected integer or `Char`, found `{t_s}`")),
                        );
                    }
                }
                if let (Some((ref s_ty, _)), Some((ref e_ty, _))) = (&st, &et) {
                    if !s_ty.is_unresolved()
                        && !e_ty.is_unresolved()
                        && valid_bound(s_ty)
                        && valid_bound(e_ty)
                        && s_ty.is_int() != e_ty.is_int()
                    {
                        let s_s = s_ty.display_name();
                        let e_s = e_ty.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "range bounds must have compatible types, found `{s_s}` and `{e_s}`"
                                ),
                                expr.span,
                            )
                            .with_code("T0009")
                            .with_label(format!("incompatible range bounds `{s_s}` and `{e_s}`")),
                        );
                    }
                }
                (Ty::Unknown, Origin::StaticLit)
            }
            ExprKind::Path { base, member } => {
                if let ExprKind::Ident(bname) = &base.kind {
                    if !self.enums.contains_key(bname) {
                        if bname == "Option" && member == "None" {
                            return (Ty::Option(Box::new(Ty::Unknown)), Origin::StaticLit);
                        }
                        if matches!(member.as_str(), "MIN" | "MAX") {
                            match bname.as_str() {
                                "Int128" | "I128" => return (Ty::Int128, Origin::StaticLit),
                                "UInt128" | "U128" => return (Ty::UInt128, Origin::StaticLit),
                                "Int64" | "I64" | "Int" | "ISize" => {
                                    return (Ty::Int64, Origin::StaticLit)
                                }
                                "UInt64" | "U64" | "UInt" | "Size" | "USize" => {
                                    return (Ty::UInt64, Origin::StaticLit)
                                }
                                "Int32" | "I32" => return (Ty::Int32, Origin::StaticLit),
                                "UInt32" | "U32" => return (Ty::UInt32, Origin::StaticLit),
                                "Int16" | "I16" => return (Ty::Int16, Origin::StaticLit),
                                "UInt16" | "U16" => return (Ty::UInt16, Origin::StaticLit),
                                "Int8" | "I8" => return (Ty::Int8, Origin::StaticLit),
                                "UInt8" | "U8" | "Byte" => return (Ty::UInt8, Origin::StaticLit),
                                "Float64" | "F64" | "Float" => {
                                    return (Ty::Float64, Origin::StaticLit)
                                }
                                "Float32" | "F32" => return (Ty::Float32, Origin::StaticLit),
                                _ => {}
                            }
                        } else if matches!(
                            member.as_str(),
                            "INFINITY" | "NEG_INFINITY" | "NAN" | "EPSILON"
                        ) {
                            match bname.as_str() {
                                "Float64" | "F64" | "Float" => {
                                    return (Ty::Float64, Origin::StaticLit)
                                }
                                "Float32" | "F32" => return (Ty::Float32, Origin::StaticLit),
                                _ => {}
                            }
                        } else if member == "from_bits" {
                            match bname.as_str() {
                                "Float64" | "F64" | "Float" => {
                                    return (Ty::Float64, Origin::StaticLit)
                                }
                                "Float32" | "F32" => return (Ty::Float32, Origin::StaticLit),
                                "Float16" | "F16" => return (Ty::Float16, Origin::StaticLit),
                                "BFloat16" | "BF16" => return (Ty::BFloat16, Origin::StaticLit),
                                _ => {}
                            }
                        }
                    }
                }
                let (bty, _) = self.check_expr(base, env, ctx);
                if let Ty::Enum(ename) = &bty {
                    if let Some(variants) = self.enums.get(ename) {
                        if !variants.iter().any(|v| v == member)
                            && !self.methods.contains_key(&(ename.clone(), member.clone()))
                        {
                            let mut diag = Diagnostic::new(
                                format!("unknown variant `{member}` for enum `{ename}`"),
                                expr.span,
                            )
                            .with_code("T0006")
                            .with_label(format!("no variant `{member}` on `{ename}`"));
                            if let Some(cand) = Self::closest_match(member, variants.iter().map(String::as_str)) {
                                diag = diag.with_help(format!("did you mean `{ename}::{cand}`?"));
                            } else {
                                diag = diag.with_help(format!("available variants: {}", variants.join(", ")));
                            }
                            self.errors.push(diag);
                        }
                    }
                }
                (bty, Origin::StaticLit)
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav,
            } => {
                let (ty, orig, sig) =
                    self.check_field_access(base, field, *safe_nav, expr.span, env, ctx);
                // Module-qualified function reference used as a first-class value (e.g. `handlers.index`)
                if let Some(s) = sig {
                    if s.params.is_empty() {
                        self.check_trusted_call_requirement(&s, expr.span, ctx);
                    }
                    if !s.params.is_empty() {
                        let is_mod_ref = match &base.kind {
                            ExprKind::Ident(bname) => {
                                !env.contains_key(bname)
                                    && (self.import_aliases.contains_key(bname)
                                        || self
                                            .module_pub_fns
                                            .contains_key(&(bname.clone(), field.clone())))
                            }
                            _ => Self::extract_dotted_ident(base)
                                .is_some_and(|d| self.import_aliases.contains_key(&d)),
                        };
                        if is_mod_ref {
                            return (
                                Ty::Fn {
                                    params: s.params.iter().map(|(_, _, t)| t.clone()).collect(),
                                    ret: Box::new(s.ret.clone()),
                                },
                                Origin::StaticLit,
                            );
                        }
                    }
                }
                (ty, orig)
            }
            ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } => self.check_call_expr(callee, type_args, args, block, expr.span, env, ctx),
            ExprKind::Index { base, index } => {
                let (bty, borigin) = self.check_expr(base, env, ctx);
                let (ity, _) = self.check_expr(index, env, ctx);
                let is_range = matches!(index.kind, ExprKind::Range { .. });
                if !is_range {
                    match bty.base_ty() {
                        Ty::Array(_)
                        | Ty::FixedArray(_, _)
                        | Ty::GpuSlice(_)
                        | Ty::Bytes
                        | Ty::Str
                        | Ty::String
                        | Ty::SimdVec(_, _) => {
                            if !ity.is_int() && !ity.is_unresolved() {
                                let ity_s = ity.display_name();
                                self.errors.push(
                                    Diagnostic::new(
                                        format!("index must be an integer, found `{ity_s}`"),
                                        index.span,
                                    )
                                    .with_code("T0009")
                                    .with_label(format!("expected integer index, found `{ity_s}`")),
                                );
                            }
                        }
                        Ty::Map(k, _) if !Self::tys_comparable(&ity, k) => {
                            let k_s = k.display_name();
                            let ity_s = ity.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "map index type mismatch: expected `{k_s}`, found `{ity_s}`"
                                    ),
                                    index.span,
                                )
                                .with_code("T0001")
                                .with_label(format!("expected key type `{k_s}`, found `{ity_s}`")),
                            );
                        }
                        _ => {}
                    }
                }
                let ty = match bty.base_ty().clone() {
                    Ty::Bytes if is_range => Ty::Bytes,
                    Ty::Bytes => Ty::UInt8,
                    Ty::Str | Ty::String if is_range => Ty::Str,
                    Ty::Str | Ty::String => Ty::UInt8,
                    Ty::Array(elem)
                    | Ty::FixedArray(elem, _)
                    | Ty::GpuSlice(elem)
                    | Ty::Pool(elem)
                    | Ty::SimdVec(elem, _) => *elem,
                    Ty::Map(_, val) => Ty::Option(val),
                    Ty::Struct { .. } => {
                        if let Some(sig) = self
                            .resolve_operator_method(&bty, "index")
                            .or_else(|| self.resolve_operator_method(&bty, "get"))
                        {
                            if let Some((_, _, kty)) = sig.params.first() {
                                if !ity.can_coerce_to(kty) && !kty.is_unresolved() && !ity.is_unresolved() {
                                    let bty_s = bty.display_name();
                                    let kty_s = kty.display_name();
                                    let ity_s = ity.display_name();
                                    self.errors.push(
                                        Diagnostic::new(
                                            format!(
                                                "index type mismatch on `{bty_s}`: expected `{kty_s}`, found `{ity_s}`"
                                            ),
                                            index.span,
                                        )
                                        .with_code("T0001")
                                        .with_label(format!("expected `{kty_s}`, found `{ity_s}`")),
                                    );
                                }
                            }
                            sig.ret
                        } else {
                            Ty::Unknown
                        }
                    }
                    _ => Ty::Unknown,
                };
                let res_origin = if ty.is_copy() && !ty.is_view() {
                    Origin::StaticLit
                } else {
                    borigin
                };
                (ty, res_origin)
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let before_env = env.clone();
                let outer_keys: HashSet<String> = before_env.keys().cloned().collect();
                let mut completed_branch_envs: Vec<HashMap<String, VarInfo>> = Vec::new();
                let mut then_env;
                let mut fallthrough_env = env.clone();
                match cond.as_ref() {
                    IfCond::Expr(e) => {
                        let (cty, _) = self.check_expr(e, env, ctx);
                        self.check_bool_cond(&cty, e.span, "`if` condition");
                        then_env = env.clone();
                        for name in Self::extract_narrowings_when_true(e) {
                            Self::narrow_var_to_inner(&mut then_env, &name);
                        }
                        for name in Self::extract_narrowings_when_false(e) {
                            Self::narrow_var_to_inner(&mut fallthrough_env, &name);
                        }
                    }
                    IfCond::Binding { pattern, value } => {
                        let (vty, vorig) = self.check_expr(value, env, ctx);
                        let check_ty = if matches!(pattern, Pattern::Variant { .. }) {
                            vty.clone()
                        } else {
                            match vty {
                                Ty::Option(v) => *v,
                                Ty::Result(ok, _) => *ok,
                                other => other,
                            }
                        };
                        then_env = env.clone();
                        self.check_pattern(pattern, &check_ty, value.span, &mut then_env, ctx);
                        self.bind_pattern(pattern, &check_ty, vorig, &mut then_env, false);
                        if let Some(proot) = Self::extract_cursor_pool_root(value, env) {
                            Self::set_pattern_cursor_root(pattern, &proot, &mut then_env);
                        }
                    }
                }
                let mut res_ty = Ty::Unit;
                let mut res_orig = Origin::StaticLit;
                let mut all_diverge = else_branch.is_some();

                let then_diverges = Self::stmts_always_diverge(then_branch);
                if !then_diverges {
                    all_diverge = false;
                }
                for (idx, s) in then_branch.iter().enumerate() {
                    let last = idx + 1 == then_branch.len();
                    if last {
                        if let StmtKind::Expr(e) = &s.kind {
                            let (t, o) = self.check_expr(e, &mut then_env, ctx);
                            if !then_diverges {
                                res_ty = t;
                                res_orig = o;
                            }
                            continue;
                        }
                    }
                    self.check_stmt(s, &mut then_env, ctx, false);
                }
                if !Self::stmts_always_return(then_branch) {
                    if !then_diverges {
                        self.check_unconsumed_linears(&then_env, Some(&outer_keys), expr.span);
                        completed_branch_envs.push(then_env.clone());
                    }
                    Self::propagate_unnarrowings(env, &then_env);
                    Self::propagate_moves(env, &then_env);
                }

                for (c, b) in elsifs {
                    let mut e_env = fallthrough_env.clone();
                    match c {
                        IfCond::Expr(e) => {
                            let (cty, _) = self.check_expr(e, &mut fallthrough_env, ctx);
                            self.check_bool_cond(&cty, e.span, "`elsif` condition");
                            e_env = fallthrough_env.clone();
                            for name in Self::extract_narrowings_when_true(e) {
                                Self::narrow_var_to_inner(&mut e_env, &name);
                            }
                            for name in Self::extract_narrowings_when_false(e) {
                                Self::narrow_var_to_inner(&mut fallthrough_env, &name);
                            }
                        }
                        IfCond::Binding { pattern, value } => {
                            let (vty, vorig) = self.check_expr(value, &mut e_env, ctx);
                            let check_ty = if matches!(pattern, Pattern::Variant { .. }) {
                                vty.clone()
                            } else {
                                match vty {
                                    Ty::Option(v) => *v,
                                    Ty::Result(ok, _) => *ok,
                                    other => other,
                                }
                            };
                            self.check_pattern(pattern, &check_ty, value.span, &mut e_env, ctx);
                            self.bind_pattern(pattern, &check_ty, vorig, &mut e_env, false);
                            if let Some(proot) = Self::extract_cursor_pool_root(value, &e_env) {
                                Self::set_pattern_cursor_root(pattern, &proot, &mut e_env);
                            }
                        }
                    }
                    let b_diverges = Self::stmts_always_diverge(b);
                    if !b_diverges {
                        all_diverge = false;
                    }
                    for (idx, s) in b.iter().enumerate() {
                        let last = idx + 1 == b.len();
                        if last {
                            if let StmtKind::Expr(e) = &s.kind {
                                let (t, o) = self.check_expr(e, &mut e_env, ctx);
                                if !b_diverges {
                                    if matches!(res_ty, Ty::Unit | Ty::Unknown) {
                                        res_ty = t;
                                    } else if matches!(res_ty.base_ty(), Ty::String)
                                        && matches!(t.base_ty(), Ty::Str)
                                    {
                                        res_ty = Ty::Str;
                                    } else if !matches!(t, Ty::Unit | Ty::Unknown)
                                        && !t.can_coerce_to(&res_ty)
                                        && !res_ty.can_coerce_to(&t)
                                    {
                                        let exp_s = res_ty.display_name();
                                        let got_s = t.display_name();
                                        self.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "type mismatch between `if`/`elsif` branches: expected `{exp_s}`, found `{got_s}`"
                                                ),
                                                e.span,
                                            )
                                            .with_code("T0001")
                                            .with_label(format!("expected `{exp_s}`, found `{got_s}`"))
                                            .with_help("all `if`/`elsif`/`else` branches used as an expression must evaluate to the same type"),
                                        );
                                    }
                                    res_orig = Self::merge_origin(res_orig, o);
                                }
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut e_env, ctx, false);
                    }
                    if !Self::stmts_always_return(b) {
                        if !b_diverges {
                            self.check_unconsumed_linears(&e_env, Some(&outer_keys), expr.span);
                            completed_branch_envs.push(e_env.clone());
                        }
                        Self::propagate_unnarrowings(env, &e_env);
                        Self::propagate_moves(env, &e_env);
                    }
                }
                if let Some(eb) = else_branch {
                    let mut e_env = fallthrough_env;
                    let eb_diverges = Self::stmts_always_diverge(eb);
                    if !eb_diverges {
                        all_diverge = false;
                    }
                    for (idx, s) in eb.iter().enumerate() {
                        let last = idx + 1 == eb.len();
                        if last {
                            if let StmtKind::Expr(e) = &s.kind {
                                let (t, o) = self.check_expr(e, &mut e_env, ctx);
                                if !eb_diverges {
                                    if matches!(res_ty, Ty::Unit | Ty::Unknown) {
                                        res_ty = t;
                                    } else if matches!(res_ty.base_ty(), Ty::String)
                                        && matches!(t.base_ty(), Ty::Str)
                                    {
                                        res_ty = Ty::Str;
                                    } else if !matches!(t, Ty::Unit | Ty::Unknown)
                                        && !t.can_coerce_to(&res_ty)
                                        && !res_ty.can_coerce_to(&t)
                                    {
                                        let exp_s = res_ty.display_name();
                                        let got_s = t.display_name();
                                        self.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "type mismatch between `if` and `else` branches: expected `{exp_s}`, found `{got_s}`"
                                                ),
                                                e.span,
                                            )
                                            .with_code("T0001")
                                            .with_label(format!("expected `{exp_s}`, found `{got_s}`"))
                                            .with_help("ensure both `if` and `else` branches return compatible types"),
                                        );
                                    }
                                    res_orig = Self::merge_origin(res_orig, o);
                                }
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut e_env, ctx, false);
                    }
                    if !Self::stmts_always_return(eb) {
                        if !eb_diverges {
                            self.check_unconsumed_linears(&e_env, Some(&outer_keys), expr.span);
                            completed_branch_envs.push(e_env.clone());
                        }
                        Self::propagate_unnarrowings(env, &e_env);
                        Self::propagate_moves(env, &e_env);
                    }
                } else {
                    completed_branch_envs.push(fallthrough_env);
                }
                {
                    let refs: Vec<&HashMap<String, VarInfo>> =
                        completed_branch_envs.iter().collect();
                    self.check_linear_branch_agreement(&before_env, &refs, expr.span);
                }
                if all_diverge {
                    (Ty::Unknown, Origin::StaticLit)
                } else if else_branch.is_none() {
                    (Ty::Unit, Origin::StaticLit)
                } else {
                    (res_ty, res_orig)
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                let (sty, sorig) = self.check_expr(scrutinee, env, ctx);
                self.check_match_exhaustiveness(&sty, arms, expr.span);
                let before_env = env.clone();
                let outer_keys: HashSet<String> = before_env.keys().cloned().collect();
                let mut completed_arm_envs: Vec<HashMap<String, VarInfo>> = Vec::new();
                let mut res_ty = Ty::Unknown;
                let mut res_orig = Origin::StaticLit;
                let mut all_diverge = !arms.is_empty();
                for arm in arms {
                    let mut a_env = env.clone();
                    self.check_pattern(&arm.pattern, &sty, arm.span, &mut a_env, ctx);
                    self.bind_pattern(&arm.pattern, &sty, sorig, &mut a_env, true);
                    let arm_diverges = Self::stmts_always_diverge(&arm.body);
                    if !arm_diverges {
                        all_diverge = false;
                    }
                    for (idx, s) in arm.body.iter().enumerate() {
                        if idx + 1 == arm.body.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                let (t, o) = self.check_expr(e, &mut a_env, ctx);
                                if !arm_diverges {
                                    if matches!(res_ty, Ty::Unknown | Ty::Unit) {
                                        res_ty = t;
                                    } else if matches!(res_ty.base_ty(), Ty::String)
                                        && matches!(t.base_ty(), Ty::Str)
                                    {
                                        res_ty = Ty::Str;
                                    } else if !matches!(t, Ty::Unknown | Ty::Unit)
                                        && !t.can_coerce_to(&res_ty)
                                        && !res_ty.can_coerce_to(&t)
                                    {
                                        let exp_s = res_ty.display_name();
                                        let got_s = t.display_name();
                                        self.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "type mismatch between `match` arms: expected `{exp_s}`, found `{got_s}`"
                                                ),
                                                e.span,
                                            )
                                            .with_code("T0001")
                                            .with_label(format!("expected `{exp_s}`, found `{got_s}`"))
                                            .with_help("all `when` arms in a `match` expression must evaluate to compatible types"),
                                        );
                                    }
                                    res_orig = Self::merge_origin(res_orig, o);
                                }
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut a_env, ctx, false);
                    }
                    if !arm_diverges {
                        self.check_unconsumed_linears(&a_env, Some(&outer_keys), arm.span);
                        completed_arm_envs.push(a_env.clone());
                        Self::propagate_unnarrowings(env, &a_env);
                        Self::propagate_moves(env, &a_env);
                    }
                }
                {
                    let refs: Vec<&HashMap<String, VarInfo>> =
                        completed_arm_envs.iter().collect();
                    self.check_linear_branch_agreement(&before_env, &refs, expr.span);
                }
                if all_diverge {
                    (Ty::Unknown, Origin::StaticLit)
                } else {
                    (res_ty, res_orig)
                }
            }
            ExprKind::OrControl { expr: inner, fallback } => {
                let (ty, orig) = self.check_expr(inner, env, ctx);
                let unwrapped = match ty {
                    Ty::Option(v) => *v,
                    Ty::Result(ok, _) => *ok,
                    other => other,
                };
                let mut fallback_val_ty: Option<Ty> = None;
                let mut res_orig = orig;
                match fallback {
                    OrFallback::Return(Some(e)) => {
                        let (rty, rorig) = self.check_expr(e, env, ctx);
                        self.check_return_safety(&rty, rorig, e.span, ctx);
                    }
                    OrFallback::Expr(e) => {
                        let (ety, eorig) = self.check_expr(e, env, ctx);
                        fallback_val_ty = Some(ety);
                        res_orig = Self::merge_origin(res_orig, eorig);
                    }
                    OrFallback::Block(stmts) => {
                        let mut blk_env = env.clone();
                        let diverges = Self::stmts_always_diverge(stmts);
                        let mut blk_ty = Ty::Unit;
                        let mut blk_orig = Origin::StaticLit;
                        for (idx, s) in stmts.iter().enumerate() {
                            let last = idx + 1 == stmts.len();
                            if last {
                                if let StmtKind::Expr(e) = &s.kind {
                                    let (t, o) = self.check_expr(e, &mut blk_env, ctx);
                                    blk_ty = t;
                                    blk_orig = o;
                                    continue;
                                }
                            }
                            self.check_stmt(s, &mut blk_env, ctx, false);
                        }
                        if !diverges {
                            fallback_val_ty = Some(blk_ty);
                            res_orig = Self::merge_origin(res_orig, blk_orig);
                            Self::propagate_unnarrowings(env, &blk_env);
                            Self::propagate_moves(env, &blk_env);
                        }
                    }
                    OrFallback::Next | OrFallback::Break => {
                        if !ctx.in_loop {
                            let kw = if matches!(fallback, OrFallback::Break) {
                                "break"
                            } else {
                                "next"
                            };
                            self.errors.push(
                                Diagnostic::new(
                                    format!("cannot use `{kw}` outside of a loop"),
                                    expr.span,
                                )
                                .with_code("T0012")
                                .with_label(format!("`{kw}` is only valid inside a loop"))
                                .with_help("use `return` to exit a function early"),
                            );
                        }
                    }
                    OrFallback::Return(None) => {
                        if !matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                            let ret_s = ctx.ret_ty.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!("missing return value: expected `{ret_s}`"),
                                    expr.span,
                                )
                                .with_code("T0012")
                                .with_label(format!("expected `{ret_s}` after `return`"))
                                .with_help(format!("write `or return <expr>` returning `{ret_s}`")),
                            );
                        }
                    }
                }
                let res_ty = if matches!(unwrapped, Ty::Unknown) {
                    fallback_val_ty.unwrap_or(Ty::Unknown)
                } else {
                    unwrapped
                };
                (res_ty, res_orig)
            }
            ExprKind::Lambda {
                params,
                param_types,
                ret_ty,
                body,
                block_body,
            } => self.check_lambda(
                params,
                param_types,
                ret_ty.as_ref(),
                body,
                block_body.as_deref(),
                None,
                env,
                ctx,
            ),
            ExprKind::InlineAsm(asm) => {
                if !ctx.in_trusted {
                    self.errors.push(
                        Diagnostic::new(
                            "inline `asm(...)` requires a `trusted(reason: \"...\")` block",
                            expr.span,
                        )
                        .with_code("K0010")
                        .with_help("wrap `asm(...)` inside `trusted(reason: \"...\") do ... end` so `dm audit` can track it"),
                    );
                }
                let mut out_ty = Ty::Unit;
                let mut out_count = 0usize;
                for op in &asm.operands {
                    match op {
                        AsmOperand::In { expr: in_e, .. } => {
                            let _ = self.check_expr(in_e, env, ctx);
                        }
                        AsmOperand::Out { ty, .. } => {
                            out_count += 1;
                            out_ty = self.resolve_type(ty);
                        }
                    }
                }
                if out_count > 1 {
                    self.errors.push(
                        Diagnostic::new(
                            "`asm(...)` currently supports at most one `out(...)` operand",
                            expr.span,
                        )
                        .with_code("K0010"),
                    );
                }
                (out_ty, Origin::StaticLit)
            }
            ExprKind::TrustedBlock { body, .. } => {
                let mut inner = env.clone();
                let trusted_ctx = FnCtx {
                    in_trusted: true,
                    ..ctx.clone()
                };
                let mut res = (Ty::Unit, Origin::StaticLit);
                let diverges = Self::stmts_always_diverge(body);
                for (idx, s) in body.iter().enumerate() {
                    if idx + 1 == body.len() {
                        if let StmtKind::Expr(e) = &s.kind {
                            res = self.check_expr(e, &mut inner, &trusted_ctx);
                            continue;
                        }
                    }
                    self.check_stmt(s, &mut inner, &trusted_ctx, false);
                }
                if !diverges {
                    Self::propagate_unnarrowings(env, &inner);
                    Self::propagate_moves(env, &inner);
                }
                if diverges {
                    (Ty::Unknown, Origin::StaticLit)
                } else {
                    res
                }
            }
            ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                let mut inner = env.clone();
                let mut res = (Ty::Unit, Origin::StaticLit);
                let diverges = Self::stmts_always_diverge(body);
                for (idx, s) in body.iter().enumerate() {
                    if idx + 1 == body.len() {
                        if let StmtKind::Expr(e) = &s.kind {
                            res = self.check_expr(e, &mut inner, ctx);
                            continue;
                        }
                    }
                    self.check_stmt(s, &mut inner, ctx, false);
                }
                if !diverges {
                    Self::propagate_unnarrowings(env, &inner);
                    Self::propagate_moves(env, &inner);
                }
                if diverges {
                    (Ty::Unknown, Origin::StaticLit)
                } else {
                    res
                }
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                let mut merged_ty = Ty::Unknown;
                let mut merged_orig = Origin::StaticLit;
                for arm in arms {
                    for feat in &arm.features {
                        if cpu_feature_bit(&arm.arch, feat).is_none() {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "unknown CPU feature `{feat}` for architecture `{}` in `dispatch cpu`",
                                        arm.arch
                                    ),
                                    arm.span,
                                )
                                .with_code("T0010")
                                .with_label(format!("unsupported CPU feature `{feat}` for `{}`", arm.arch))
                                .with_help("check valid feature names (e.g. `avx2`, `avx512f`, `fma` on x86_64; `neon`, `sve`, `dotprod` on aarch64)"),
                            );
                        }
                    }
                    let mut inner = env.clone();
                    let mut arm_res = (Ty::Unit, Origin::StaticLit);
                    for (idx, s) in arm.body.iter().enumerate() {
                        if idx + 1 == arm.body.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                arm_res = self.check_expr(e, &mut inner, ctx);
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut inner, ctx, false);
                    }
                    if matches!(merged_ty, Ty::Unknown) && !matches!(arm_res.0, Ty::Unknown) {
                        merged_ty = arm_res.0;
                    }
                    merged_orig = Self::merge_origin(merged_orig, arm_res.1);
                }
                if !fallback.is_empty() {
                    let mut inner = env.clone();
                    let mut fb_res = (Ty::Unit, Origin::StaticLit);
                    for (idx, s) in fallback.iter().enumerate() {
                        if idx + 1 == fallback.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                fb_res = self.check_expr(e, &mut inner, ctx);
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut inner, ctx, false);
                    }
                    if matches!(merged_ty, Ty::Unknown) && !matches!(fb_res.0, Ty::Unknown) {
                        merged_ty = fb_res.0;
                    }
                    merged_orig = Self::merge_origin(merged_orig, fb_res.1);
                } else if matches!(merged_ty, Ty::Unknown) {
                    merged_ty = Ty::Unit;
                }
                (merged_ty, merged_orig)
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                let mut merged_ty = Ty::Unknown;
                let mut merged_orig = Origin::StaticLit;
                for arm in arms {
                    for cap in &arm.capabilities {
                        let lc = cap.trim().to_ascii_lowercase();
                        if matches!(
                            lc.as_str(),
                            "cuda" | "rocm" | "hip" | "intel" | "sycl" | "level_zero" | "nvidia" | "amd"
                        ) {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "`dispatch gpu` is strictly vendor-neutral: do not match vendor `{cap}`; dispatch on hardware capabilities such as `matrix_bf16`, `fp8`, `fp4`, `subgroup_shuffle`, or `hardware_gpu`"
                                    ),
                                    arm.span,
                                )
                                .with_code("T0010")
                                .with_label("vendor names are forbidden in `dispatch gpu`")
                                .with_help("match portable capabilities like `matrix_bf16`, `fp8`, `subgroup_shuffle`, or `hardware_gpu`"),
                            );
                        } else if gpu_capability_bit(cap).is_none() {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "unknown GPU capability `{cap}` in `dispatch gpu` (supported: f16, bf16, fp8, fp4, f64, matrix_f16, matrix_bf16, matrix_fp8, matrix_fp4, subgroup_shuffle, async_copy, graph_capture, hardware_gpu, shared_mem, atomics_f32)"
                                    ),
                                    arm.span,
                                )
                                .with_code("T0010")
                                .with_label(format!("unknown GPU capability `{cap}`")),
                            );
                        }
                    }
                    let mut inner = env.clone();
                    let mut arm_res = (Ty::Unit, Origin::StaticLit);
                    for (idx, s) in arm.body.iter().enumerate() {
                        if idx + 1 == arm.body.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                arm_res = self.check_expr(e, &mut inner, ctx);
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut inner, ctx, false);
                    }
                    if matches!(merged_ty, Ty::Unknown) && !matches!(arm_res.0, Ty::Unknown) {
                        merged_ty = arm_res.0;
                    }
                    merged_orig = Self::merge_origin(merged_orig, arm_res.1);
                }
                if !fallback.is_empty() {
                    let mut inner = env.clone();
                    let mut fb_res = (Ty::Unit, Origin::StaticLit);
                    for (idx, s) in fallback.iter().enumerate() {
                        if idx + 1 == fallback.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                fb_res = self.check_expr(e, &mut inner, ctx);
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut inner, ctx, false);
                    }
                    if matches!(merged_ty, Ty::Unknown) && !matches!(fb_res.0, Ty::Unknown) {
                        merged_ty = fb_res.0;
                    }
                    merged_orig = Self::merge_origin(merged_orig, fb_res.1);
                } else if matches!(merged_ty, Ty::Unknown) {
                    merged_ty = Ty::Unit;
                }
                (merged_ty, merged_orig)
            }
            ExprKind::Forall { var, domain, body } => {
                self.check_expr(domain, env, ctx);
                let mut inner = env.clone();
                inner.insert(var.clone(), VarInfo::new(Ty::UInt64, Origin::Param));
                self.check_expr(body, &mut inner, ctx);
                (Ty::Bool, Origin::StaticLit)
            }
            ExprKind::StructUpdate { base, updates } => {
                let (bty, borig) = self.check_expr(base, env, ctx);
                match bty.base_ty() {
                    Ty::Struct { name, is_view } => {
                        let st_opt = self.structs.get(name).cloned();
                        let mut upd_orig = borig;
                        for (fname, fexpr) in updates {
                            let (vty, vorig) = self.check_expr(fexpr, env, ctx);
                            upd_orig = Self::merge_origin(upd_orig, vorig);
                            if let Some(st) = &st_opt {
                                match st.field_map.get(fname) {
                                    None => {
                                        let mut diag = Diagnostic::new(
                                            format!(
                                                "unknown field `{fname}` in struct update for `{name}`"
                                            ),
                                            fexpr.span,
                                        )
                                        .with_code("T0003")
                                        .with_label(format!("no field `{fname}` on `{name}`"));
                                        if let Some(cand) = Self::closest_match(fname, st.field_map.keys().map(String::as_str)) {
                                            diag = diag.with_help(format!("did you mean `{cand}`?"));
                                        }
                                        self.errors.push(diag);
                                    }
                                    Some(expected_ty) => {
                                        if !vty.can_coerce_to(expected_ty) {
                                            let exp_s = expected_ty.display_name();
                                            let vty_s = vty.display_name();
                                            self.errors.push(
                                                Diagnostic::new(
                                                    format!(
                                                        "type mismatch for field `{fname}` in struct update for `{name}`: expected `{exp_s}`, found `{vty_s}`"
                                                    ),
                                                    fexpr.span,
                                                )
                                                .with_code("T0001")
                                                .with_label(format!("expected `{exp_s}`, found `{vty_s}`")),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                        let final_orig = if *is_view {
                            upd_orig
                        } else {
                            Origin::LocalOwned
                        };
                        (
                            Ty::Struct {
                                name: name.clone(),
                                is_view: *is_view,
                            },
                            final_orig,
                        )
                    }
                    Ty::Unknown | Ty::TypeParam(_) => {
                        for (_, v) in updates {
                            self.check_expr(v, env, ctx);
                        }
                        (bty, Origin::LocalOwned)
                    }
                    other => {
                        let other_s = other.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "struct update `with` requires a struct base, found `{other_s}`"
                                ),
                                base.span,
                            )
                            .with_code("T0011")
                            .with_label(format!("`{other_s}` is not a struct")),
                        );
                        for (_, v) in updates {
                            self.check_expr(v, env, ctx);
                        }
                        (bty, Origin::LocalOwned)
                    }
                }
            }
            ExprKind::MapLit(entries) => {
                if self.no_alloc {
                    self.errors.push(
                        Diagnostic::new(
                            "map literal `{ ... => ... }` allocates on the heap, which is forbidden in a `no_alloc` module",
                            expr.span,
                        )
                        .with_code("N0001")
                        .with_label("heap allocation forbidden in `no_alloc`")
                        .with_help("use a `FixedArray` lookup table or `match` expression in `no_alloc` code"),
                    );
                }
                let mut key_ty = Ty::Unknown;
                let mut val_ty = Ty::Unknown;
                for (k, v) in entries {
                    let (kt, _) = self.check_expr(k, env, ctx);
                    let (vt, _) = self.check_expr(v, env, ctx);
                    if kt.contains_view() {
                        self.errors.push(
                            Diagnostic::new(
                                "cannot store second-class view as key inside dynamic `Map` (MVS rule: views never escape into heap containers)",
                                k.span,
                            )
                            .with_code("M0005")
                            .with_label("view cannot be stored as a `Map` key")
                            .with_help("convert the key to an owned `String` (`.to_string`)"),
                        );
                    }
                    if vt.contains_view() {
                        self.errors.push(
                            Diagnostic::new(
                                "cannot store second-class view as value inside dynamic `Map` (MVS rule: views never escape into heap containers)",
                                v.span,
                            )
                            .with_code("M0005")
                            .with_label("view cannot be stored as a `Map` value")
                            .with_help("convert the value to an owned type (e.g. `.to_string`)"),
                        );
                    }
                    if matches!(key_ty, Ty::Unknown) {
                        key_ty = kt;
                    } else if !kt.can_coerce_to(&key_ty) {
                        let exp_s = key_ty.display_name();
                        let got_s = kt.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "type mismatch in map literal key: expected `{exp_s}`, found `{got_s}`"
                                ),
                                k.span,
                            )
                            .with_code("T0001")
                            .with_label(format!("expected `{exp_s}`, found `{got_s}`")),
                        );
                    }
                    if matches!(val_ty, Ty::Unknown) {
                        val_ty = vt;
                    } else if !vt.can_coerce_to(&val_ty) {
                        let exp_s = val_ty.display_name();
                        let got_s = vt.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "type mismatch in map literal value: expected `{exp_s}`, found `{got_s}`"
                                ),
                                v.span,
                            )
                            .with_code("T0001")
                            .with_label(format!("expected `{exp_s}`, found `{got_s}`")),
                        );
                    }
                }
                (
                    Ty::Map(Box::new(key_ty), Box::new(val_ty)),
                    Origin::LocalOwned,
                )
            }
            ExprKind::Yield(args) => {
                for a in args {
                    self.check_expr(a, env, ctx);
                }
                (Ty::Unknown, Origin::LocalOwned)
            }
            ExprKind::Spread(inner) => {
                let (inner_ty, _) = self.check_expr(inner, env, ctx);
                let elem = match inner_ty.base_ty() {
                    Ty::Array(t) | Ty::FixedArray(t, _) => (**t).clone(),
                    _ => Ty::Unknown,
                };
                (elem, Origin::LocalOwned)
            }
            ExprKind::MethodRef { .. } => {
                self.errors.push(
                    Diagnostic::new(
                        "`Type#method` method references can only be used as targets in `allow(...)`, `expect_call(...)`, `expect_no_call(...)`, or `spy(...)`",
                        expr.span,
                    )
                    .with_code("T0014")
                    .with_label("`Type#method` is only valid in mocking/spying DSL calls")
                    .with_help("use `allow(Type#method).to_return(...)` or call `obj.method(...)` directly"),
                );
                (Ty::Unknown, Origin::StaticLit)
            }
        }
    }
}
