mod call;
mod field_access;
mod helpers;
mod lambda;

use std::collections::HashMap;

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
                self.errors.push(Diagnostic::new(
                    format!("maximum nesting depth ({MAX_TYPECK_DEPTH}) exceeded during type checking"),
                    expr.span,
                ));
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
        // Propagate expected `Array[Fn(...)]` element type into array literal elements!
        if let (ExprKind::ArrayLit(elems), Some(Ty::Array(exp_elem))) =
            (&expr.kind, expected.map(Ty::base_ty))
        {
            if matches!(exp_elem.base_ty(), Ty::Fn { .. }) {
                if self.no_alloc {
                    self.errors.push(Diagnostic::new(
                        "dynamic array literal `[...]` allocates on the heap, which is forbidden in a `no_alloc` module; use `FixedArray`",
                        expr.span,
                    ));
                }
                for e in elems {
                    let (t, _) = self.check_expr_with_expected(e, Some(exp_elem), env, ctx);
                    if !t.can_coerce_to(exp_elem) {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "type mismatch in array literal: expected `{exp_elem:?}`, found `{t:?}`"
                            ),
                            e.span,
                        ));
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
                    self.errors.push(Diagnostic::new(
                        "string interpolation allocates dynamic memory, which is forbidden in a `no_alloc` module",
                        expr.span,
                    ));
                }
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        let (ety, _) = self.check_expr(e, env, ctx);
                        if matches!(ety.base_ty(), Ty::Struct { .. })
                            && self.resolve_operator_method(&ety, "to_s").is_none()
                        {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "cannot interpolate `{ety:?}` in string: type does not implement `Printable` (`to_s`)"
                                ),
                                e.span,
                            ));
                        }
                    }
                }
                (Ty::String, Origin::LocalOwned)
            }
            ExprKind::Ident(name) => {
                if let Some(info) = env.get(name).cloned() {
                    if info.moved {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "use of moved value `{name}` (ownership was already transferred via `take`)"
                                ),
                                expr.span,
                            )
                            .with_code("M0001")
                            .with_label(format!("`{name}` used here after move"))
                            .with_help(
                                "ownership of this value was already transferred (via `take` or `consumes`); pass by borrow or `.clone` first if you need to reuse it",
                            ),
                        );
                    }
                    (info.ty, info.origin)
                } else if let Some(cty) = self.consts.get(name) {
                    (cty.clone(), Origin::StaticLit)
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
                } else if self.enums.contains_key(name) {
                    (Ty::Enum(name.clone()), Origin::StaticLit)
                } else if let Some(sig) = ctx
                    .self_struct
                    .as_ref()
                    .and_then(|s| self.methods.get(&(s.clone(), name.clone())))
                    .cloned()
                {
                    if sig.params.is_empty() {
                        self.check_trusted_call_requirement(&sig, expr.span, ctx);
                        (sig.ret.clone(), Origin::StaticLit)
                    } else {
                        (
                            Ty::Fn {
                                params: sig.params.iter().map(|(_, _, t)| t.clone()).collect(),
                                ret: Box::new(sig.ret.clone()),
                            },
                            Origin::StaticLit,
                        )
                    }
                } else if let Some(sig) = self.functions.get(name).cloned() {
                    if sig.params.is_empty() {
                        self.check_trusted_call_requirement(&sig, expr.span, ctx);
                        (sig.ret.clone(), Origin::StaticLit)
                    } else {
                        (
                            Ty::Fn {
                                params: sig.params.iter().map(|(_, _, t)| t.clone()).collect(),
                                ret: Box::new(sig.ret.clone()),
                            },
                            Origin::StaticLit,
                        )
                    }
                } else {
                    (Ty::Unknown, Origin::StaticLit)
                }
            }
            ExprKind::FieldRef(field) => {
                self.check_field_access_uses(field, false, expr.span, ctx);
                let ty = ctx
                    .self_struct
                    .as_ref()
                    .and_then(|s| self.structs.get(s))
                    .and_then(|st| st.field_map.get(field))
                    .cloned()
                    .unwrap_or(Ty::Unknown);
                (ty, Origin::Param)
            }
            ExprKind::ArrayLit(elems) => {
                if self.no_alloc {
                    self.errors.push(Diagnostic::new(
                        "dynamic array literal `[...]` allocates on the heap, which is forbidden in a `no_alloc` module; use `FixedArray`",
                        expr.span,
                    ));
                }
                let mut elem_ty = Ty::Unknown;
                for e in elems {
                    let t = if let ExprKind::Spread(inner) = &e.kind {
                        let (inner_ty, _) = self.check_expr(inner, env, ctx);
                        match inner_ty.base_ty() {
                            Ty::Array(et) | Ty::FixedArray(et, _) => (**et).clone(),
                            Ty::Unknown | Ty::TypeParam(_) => Ty::Unknown,
                            other => {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "cannot spread non-array type `{other:?}` inside array literal"
                                    ),
                                    e.span,
                                ));
                                Ty::Unknown
                            }
                        }
                    } else {
                        self.check_expr(e, env, ctx).0
                    };
                    if t.contains_view() {
                        self.errors.push(Diagnostic::new(
                            "cannot store second-class view inside dynamic `Array` (MVS rule: views never escape into heap containers)",
                            e.span,
                        ));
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
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "type mismatch in array literal: expected `{elem_ty:?}`, found `{t:?}`"
                                ),
                                e.span,
                            ));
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
                            if let Some(v) = env.get_mut(name) {
                                if !v.ty.is_copy() {
                                    v.moved = true;
                                    v.moved_span = Some(expr.span);
                                }
                            }
                        }
                        (ty, Origin::LocalOwned)
                    }
                    UnaryOp::Mut => {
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
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "cannot pass undeclared variable `{root}` as `mut` argument"
                                        ),
                                        inner.span,
                                    ));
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
                                self.errors.push(Diagnostic::new(
                                    format!("cannot apply `!` to `{ty:?}` (expected `Bool` or SIMD bool mask)"),
                                    expr.span,
                                ));
                            }
                            (Ty::SimdVec(Box::new(Ty::Bool), *n), Origin::StaticLit)
                        } else {
                            if !matches!(tb, Ty::Bool) && !ty.is_unresolved() {
                                self.errors.push(Diagnostic::new(
                                    format!("cannot apply `!` to `{ty:?}` (expected `Bool`)"),
                                    expr.span,
                                ));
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
                            self.errors.push(Diagnostic::new(
                                format!("cannot apply unary `-` to non-numeric type `{ty:?}` (implement `Neg` trait to overload `-`)"),
                                expr.span,
                            ));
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
                let (lt, lo) = self.check_expr(left, env, ctx);
                let (rt, ro) = match op {
                    BinOp::And | BinOp::Implies => {
                        let narrows = Self::extract_narrowings_when_true(left);
                        if narrows.is_empty() {
                            self.check_expr(right, env, ctx)
                        } else {
                            let mut r_env = env.clone();
                            for name in narrows {
                                Self::narrow_var_to_inner(&mut r_env, &name);
                            }
                            let res = self.check_expr(right, &mut r_env, ctx);
                            Self::propagate_moves(env, &r_env);
                            res
                        }
                    }
                    BinOp::Or => {
                        let narrows = Self::extract_narrowings_when_false(left);
                        if narrows.is_empty() {
                            self.check_expr(right, env, ctx)
                        } else {
                            let mut r_env = env.clone();
                            for name in narrows {
                                Self::narrow_var_to_inner(&mut r_env, &name);
                            }
                            let res = self.check_expr(right, &mut r_env, ctx);
                            Self::propagate_moves(env, &r_env);
                            res
                        }
                    }
                    _ => self.check_expr(right, env, ctx),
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
                        self.errors.push(Diagnostic::new(
                            format!(
                                "right-hand side of `in` must be a Range, Tuple, Array, Map, Set, or Str; found `{rt:?}`"
                            ),
                            right.span,
                        ));
                    }
                }
                if self.no_alloc
                    && *op == BinOp::Add
                    && (matches!(lt.base_ty(), Ty::String | Ty::Str)
                        || matches!(rt.base_ty(), Ty::String | Ty::Str))
                {
                    self.errors.push(Diagnostic::new(
                        "string concatenation (`+`) allocates on the heap, which is forbidden in a `no_alloc` module",
                        expr.span,
                    ));
                }
                if *op == BinOp::Shl && matches!(lt.base_ty(), Ty::String) {
                    if self.no_alloc {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "operator `<<` on `{lt:?}` may allocate on the heap, which is forbidden in a `no_alloc` module"
                            ),
                            expr.span,
                        ));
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
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "cannot compare incompatible types `{lt:?}` and `{rt:?}` with `{op_str}`"
                                ),
                                expr.span,
                            ));
                        } else if matches!(lt.base_ty(), Ty::Struct { .. })
                            && matches!(rt.base_ty(), Ty::Struct { .. })
                        {
                            if matches!(op, BinOp::Eq | BinOp::Ne) {
                                if self.resolve_operator_method(&lt, "equals?").is_none() {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "cannot compare `{lt:?}` with `{op_str}`: type does not implement `Equatable` (add `#[derive(Equatable)]` or `impl Equatable`)"
                                        ),
                                        expr.span,
                                    ));
                                }
                            } else if self.resolve_operator_method(&lt, "compare").is_none() {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "cannot order `{lt:?}` with `{op_str}`: type does not implement `Comparable` (add `#[derive(Comparable)]` or `impl Comparable`)"
                                    ),
                                    expr.span,
                                ));
                            }
                        } else if matches!(lt.base_ty(), Ty::Enum(_))
                            && matches!(rt.base_ty(), Ty::Enum(_))
                            && matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge)
                            && self.resolve_operator_method(&lt, "compare").is_none()
                        {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "cannot order `{lt:?}` with `{op_str}`: type does not implement `Comparable` (add `#[derive(Comparable)]` or `impl Comparable`)"
                                ),
                                expr.span,
                            ));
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
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "left-hand side of `{op_str}` must be `Bool`, found `{lt:?}`"
                                ),
                                left.span,
                            ));
                        }
                        if !matches!(rt.base_ty(), Ty::Bool) && !rt.is_unresolved() {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "right-hand side of `{op_str}` must be `Bool`, found `{rt:?}`"
                                ),
                                right.span,
                            ));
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
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "type mismatch in `??` fallback: expected `{inner:?}`, found `{rt:?}`"
                                        ),
                                        right.span,
                                    ));
                                }
                                *inner
                            }
                        }
                        other => {
                            if !other.is_unresolved() {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "left-hand side of `??` must be an `Option[T]`, found `{other:?}`"
                                    ),
                                    left.span,
                                ));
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
                        self.errors.push(Diagnostic::new(
                            format!("range start must be an integer or `Char`, found `{t:?}`"),
                            sp,
                        ));
                    }
                }
                if let Some((ref t, sp)) = et {
                    if !valid_bound(t) {
                        self.errors.push(Diagnostic::new(
                            format!("range end must be an integer or `Char`, found `{t:?}`"),
                            sp,
                        ));
                    }
                }
                if let (Some((ref s_ty, _)), Some((ref e_ty, _))) = (&st, &et) {
                    if !s_ty.is_unresolved()
                        && !e_ty.is_unresolved()
                        && valid_bound(s_ty)
                        && valid_bound(e_ty)
                        && s_ty.is_int() != e_ty.is_int()
                    {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "range bounds must have compatible types, found `{s_ty:?}` and `{e_ty:?}`"
                            ),
                            expr.span,
                        ));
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
                        }
                    }
                }
                let (bty, _) = self.check_expr(base, env, ctx);
                if let Ty::Enum(ename) = &bty {
                    if let Some(variants) = self.enums.get(ename) {
                        if !variants.iter().any(|v| v == member)
                            && !self.methods.contains_key(&(ename.clone(), member.clone()))
                        {
                            self.errors.push(Diagnostic::new(
                                format!("unknown variant `{member}` for enum `{ename}`"),
                                expr.span,
                            ));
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
                                self.errors.push(Diagnostic::new(
                                    format!("index must be an integer, found `{ity:?}`"),
                                    index.span,
                                ));
                            }
                        }
                        Ty::Map(k, _) if !Self::tys_comparable(&ity, k) => {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "map index type mismatch: expected `{k:?}`, found `{ity:?}`"
                                ),
                                index.span,
                            ));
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
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "index type mismatch on `{bty:?}`: expected `{kty:?}`, found `{ity:?}`"
                                        ),
                                        index.span,
                                    ));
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
                        let bound_ty = match vty {
                            Ty::Option(v) => *v,
                            Ty::Result(ok, _) => *ok,
                            other => other,
                        };
                        then_env = env.clone();
                        self.check_pattern(pattern, &bound_ty, value.span, &mut then_env, ctx);
                        self.bind_pattern(pattern, &bound_ty, vorig, &mut then_env, false);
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
                            let bound_ty = match vty {
                                Ty::Option(v) => *v,
                                Ty::Result(ok, _) => *ok,
                                other => other,
                            };
                            self.check_pattern(pattern, &bound_ty, value.span, &mut e_env, ctx);
                            self.bind_pattern(pattern, &bound_ty, vorig, &mut e_env, false);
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
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "type mismatch between `if`/`elsif` branches: expected `{res_ty:?}`, found `{t:?}`"
                                            ),
                                            e.span,
                                        ));
                                    }
                                    res_orig = Self::merge_origin(res_orig, o);
                                }
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut e_env, ctx, false);
                    }
                    if !Self::stmts_always_return(b) {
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
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "type mismatch between `if` and `else` branches: expected `{res_ty:?}`, found `{t:?}`"
                                            ),
                                            e.span,
                                        ));
                                    }
                                    res_orig = Self::merge_origin(res_orig, o);
                                }
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut e_env, ctx, false);
                    }
                    if !Self::stmts_always_return(eb) {
                        Self::propagate_unnarrowings(env, &e_env);
                        Self::propagate_moves(env, &e_env);
                    }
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
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "type mismatch between `match` arms: expected `{res_ty:?}`, found `{t:?}`"
                                            ),
                                            e.span,
                                        ));
                                    }
                                    res_orig = Self::merge_origin(res_orig, o);
                                }
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut a_env, ctx, false);
                    }
                    if !arm_diverges {
                        Self::propagate_unnarrowings(env, &a_env);
                        Self::propagate_moves(env, &a_env);
                    }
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
                            self.errors.push(Diagnostic::new(
                                format!("cannot use `{kw}` outside of a loop"),
                                expr.span,
                            ));
                        }
                    }
                    OrFallback::Return(None) => {
                        if !matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                            self.errors.push(Diagnostic::new(
                                format!("missing return value: expected `{:?}`", ctx.ret_ty),
                                expr.span,
                            ));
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
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "unknown CPU feature `{feat}` for architecture `{}` in `dispatch cpu`",
                                    arm.arch
                                ),
                                arm.span,
                            ));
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
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "`dispatch gpu` is strictly vendor-neutral: do not match vendor `{cap}`; dispatch on hardware capabilities such as `matrix_bf16`, `fp8`, `fp4`, `subgroup_shuffle`, or `hardware_gpu`"
                                ),
                                arm.span,
                            ));
                        } else if gpu_capability_bit(cap).is_none() {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "unknown GPU capability `{cap}` in `dispatch gpu` (supported: f16, bf16, fp8, fp4, f64, matrix_f16, matrix_bf16, matrix_fp8, matrix_fp4, subgroup_shuffle, async_copy, graph_capture, hardware_gpu, shared_mem, atomics_f32)"
                                ),
                                arm.span,
                            ));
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
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "unknown field `{fname}` in struct update for `{name}`"
                                            ),
                                            fexpr.span,
                                        ));
                                    }
                                    Some(expected_ty) => {
                                        if !vty.can_coerce_to(expected_ty) {
                                            self.errors.push(Diagnostic::new(
                                                format!(
                                                    "type mismatch for field `{fname}` in struct update for `{name}`: expected `{expected_ty:?}`, found `{vty:?}`"
                                                ),
                                                fexpr.span,
                                            ));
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
                        self.errors.push(Diagnostic::new(
                            format!(
                                "struct update `with` requires a struct base, found `{other:?}`"
                            ),
                            base.span,
                        ));
                        for (_, v) in updates {
                            self.check_expr(v, env, ctx);
                        }
                        (bty, Origin::LocalOwned)
                    }
                }
            }
            ExprKind::MapLit(entries) => {
                if self.no_alloc {
                    self.errors.push(Diagnostic::new(
                        "map literal `{ ... => ... }` allocates on the heap, which is forbidden in a `no_alloc` module",
                        expr.span,
                    ));
                }
                let mut key_ty = Ty::Unknown;
                let mut val_ty = Ty::Unknown;
                for (k, v) in entries {
                    let (kt, _) = self.check_expr(k, env, ctx);
                    let (vt, _) = self.check_expr(v, env, ctx);
                    if kt.contains_view() {
                        self.errors.push(Diagnostic::new(
                            "cannot store second-class view as key inside dynamic `Map` (MVS rule: views never escape into heap containers)",
                            k.span,
                        ));
                    }
                    if vt.contains_view() {
                        self.errors.push(Diagnostic::new(
                            "cannot store second-class view as value inside dynamic `Map` (MVS rule: views never escape into heap containers)",
                            v.span,
                        ));
                    }
                    if matches!(key_ty, Ty::Unknown) {
                        key_ty = kt;
                    } else if !kt.can_coerce_to(&key_ty) {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "type mismatch in map literal key: expected `{key_ty:?}`, found `{kt:?}`"
                            ),
                            k.span,
                        ));
                    }
                    if matches!(val_ty, Ty::Unknown) {
                        val_ty = vt;
                    } else if !vt.can_coerce_to(&val_ty) {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "type mismatch in map literal value: expected `{val_ty:?}`, found `{vt:?}`"
                            ),
                            v.span,
                        ));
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
                self.errors.push(Diagnostic::new(
                    "`Type#method` method references can only be used as targets in `allow(...)`, `expect_call(...)`, `expect_no_call(...)`, or `spy(...)`",
                    expr.span,
                ));
                (Ty::Unknown, Origin::StaticLit)
            }
        }
    }
}
