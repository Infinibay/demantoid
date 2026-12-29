use std::collections::{HashMap, HashSet};

use demantoid_ast::*;

use crate::{Checker, FnCtx, Ty, VarInfo};

impl Checker {
    pub(crate) fn resolve_constructor_type(&self, base: &Expr, field: &str) -> Option<Ty> {
        if !matches!(field, "new" | "with_capacity" | "filled") {
            return None;
        }
        let (root, type_args): (&str, &[TypeArg]) = match &base.kind {
            ExprKind::Ident(name) => (name.as_str(), &[]),
            ExprKind::FieldAccess { field: name, .. } => (name.as_str(), &[]),
            ExprKind::Path { member: name, .. } => (name.as_str(), &[]),
            ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } if !type_args.is_empty() && args.is_empty() && block.is_none() => {
                (Self::extract_type_expr_ident(callee)?, type_args.as_slice())
            }
            _ => return None,
        };
        let first_ty = type_args
            .first()
            .and_then(|a| match a {
                TypeArg::Type(t) => Some(self.resolve_type(t)),
                _ => None,
            })
            .unwrap_or(Ty::Unknown);
        match root {
            "String" => Some(Ty::String),
            "Array" => Some(Ty::Array(Box::new(first_ty))),
            "Map" => {
                let second_ty = type_args
                    .get(1)
                    .and_then(|a| match a {
                        TypeArg::Type(t) => Some(self.resolve_type(t)),
                        _ => None,
                    })
                    .unwrap_or(Ty::Unknown);
                Some(Ty::Map(Box::new(first_ty), Box::new(second_ty)))
            }
            "Pool" => Some(Ty::Pool(Box::new(first_ty))),
            "Shared" => Some(Ty::Shared(Box::new(first_ty))),
            "Box" if !self.structs.contains_key("Box") => Some(Ty::Box(Box::new(first_ty))),
            "FixedArray" => {
                let len = type_args.get(1).and_then(|a| match a {
                    TypeArg::ConstExpr(Expr {
                        kind: ExprKind::IntLit(s),
                        ..
                    }) => Self::parse_usize_lit(s),
                    _ => None,
                });
                Some(Ty::FixedArray(Box::new(first_ty), len))
            }
            "Vec" => {
                let len = type_args
                    .get(1)
                    .and_then(|a| match a {
                        TypeArg::ConstExpr(Expr {
                            kind: ExprKind::IntLit(s),
                            ..
                        }) => Self::parse_usize_lit(s),
                        _ => None,
                    })
                    .unwrap_or(16);
                Some(Ty::SimdVec(Box::new(first_ty), len))
            }
            _ => self.structs.get(root).map(|st| Ty::Struct {
                name: st.name.clone(),
                is_view: st.is_view,
            }),
        }
    }

    pub(crate) fn is_ty_linear(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Struct { name, .. } => {
                let base = name.split('[').next().unwrap_or(name);
                self.structs.get(name).is_some_and(|s| s.is_linear)
                    || self.structs.get(base).is_some_and(|s| s.is_linear)
            }
            Ty::Option(inner) | Ty::Refined { base: inner, .. } => self.is_ty_linear(inner),
            Ty::Result(ok, err) => self.is_ty_linear(ok) || self.is_ty_linear(err),
            Ty::Tuple(elems) => elems.iter().any(|e| self.is_ty_linear(e)),
            _ => false,
        }
    }

    pub(crate) fn is_ty_copy(&self, ty: &Ty) -> bool {
        if self.is_ty_linear(ty) {
            return false;
        }
        let mut visiting = HashSet::new();
        self.is_ty_copy_inner(ty, &mut visiting)
    }

    fn is_ty_copy_inner(&self, ty: &Ty, visiting: &mut HashSet<String>) -> bool {
        if self.is_ty_linear(ty) {
            return false;
        }
        match ty {
            Ty::Enum(ename) => {
                if !visiting.insert(ename.clone()) {
                    return true;
                }
                let Some(variants) = self.enums.get(ename) else {
                    return true;
                };
                for vname in variants {
                    if let Some(fields) = self.enum_variants.get(&(ename.clone(), vname.clone())) {
                        if !fields.iter().all(|f| self.is_ty_copy_inner(f, visiting)) {
                            return false;
                        }
                    }
                }
                true
            }
            Ty::Refined { base, .. } | Ty::Option(base) => self.is_ty_copy_inner(base, visiting),
            Ty::Tuple(elems) => elems.iter().all(|t| self.is_ty_copy_inner(t, visiting)),
            other => other.is_copy(),
        }
    }

    pub(crate) fn is_unsuffixed_int_lit(expr: &Expr) -> bool {
        matches!(
            &expr.kind,
            ExprKind::IntLit(raw)
                if !raw.contains("_i") && !raw.contains("_u")
        )
    }

    pub(crate) fn is_unsuffixed_float_lit(expr: &Expr) -> bool {
        matches!(
            &expr.kind,
            ExprKind::FloatLit(raw)
                if !raw.ends_with("_f32")
                    && !raw.ends_with("_f64")
                    && !raw.ends_with("_f16")
                    && !raw.ends_with("_bf16")
        )
    }

    pub(crate) fn contains_custom_drop(&self, ty: &Ty) -> bool {
        let mut visiting = HashSet::new();
        self.contains_custom_drop_inner(ty, &mut visiting)
    }

    pub(crate) fn contains_custom_drop_inner(&self, ty: &Ty, visiting: &mut HashSet<String>) -> bool {
        match ty.base_ty() {
            Ty::Struct { name, .. } => {
                if self
                    .trait_impls
                    .get(name)
                    .is_some_and(|ts| ts.contains("Drop"))
                {
                    return true;
                }
                if !visiting.insert(name.clone()) {
                    return false;
                }
                let res = self
                    .structs
                    .get(name)
                    .map(|st| {
                        st.fields
                            .iter()
                            .any(|(_, ft, _)| self.contains_custom_drop_inner(ft, visiting))
                    })
                    .unwrap_or(false);
                visiting.remove(name);
                res
            }
            Ty::Option(inner)
            | Ty::Array(inner)
            | Ty::FixedArray(inner, _)
            | Ty::Pool(inner)
            | Ty::Shared(inner)
            | Ty::Box(inner) => {
                self.contains_custom_drop_inner(inner, visiting)
            }
            Ty::Enum(ename) => {
                let key = format!("enum:{ename}");
                if !visiting.insert(key.clone()) {
                    return false;
                }
                let res = self.enums.get(ename).is_some_and(|variants| {
                    variants.iter().any(|v| {
                        self.enum_variants
                            .get(&(ename.clone(), v.clone()))
                            .is_some_and(|ftys| {
                                ftys.iter()
                                    .any(|ft| self.contains_custom_drop_inner(ft, visiting))
                            })
                    })
                });
                visiting.remove(&key);
                res
            }
            Ty::Result(ok, err) => {
                self.contains_custom_drop_inner(ok, visiting)
                    || self.contains_custom_drop_inner(err, visiting)
            }
            Ty::Tuple(elems) => elems
                .iter()
                .any(|e| self.contains_custom_drop_inner(e, visiting)),
            _ => false,
        }
    }

    pub(crate) fn check_bool_cond(&mut self, ty: &Ty, span: Span, context: &str) {
        if !matches!(ty.base_ty(), Ty::Bool) && !ty.is_unresolved() {
            let got = ty.display_name();
            self.errors.push(
                Diagnostic::new(format!("{context} must be `Bool`, found `{got}`"), span)
                    .with_code("T0001")
                    .with_label(format!("expected `Bool`, found `{got}`"))
                    .with_help("use a boolean comparison (e.g. `x != 0`, `opt.some?`, `!s.empty?`)"),
            );
        }
    }

    pub(crate) fn tys_comparable(lt: &Ty, rt: &Ty) -> bool {
        let lb = lt.base_ty();
        let rb = rt.base_ty();
        if lb.is_unresolved() || rb.is_unresolved() {
            return true;
        }
        if (lb.is_int() && rb.is_float()) || (lb.is_float() && rb.is_int()) {
            return false;
        }
        if let (Ty::SimdVec(e1, n1), Ty::SimdVec(e2, n2)) = (lb, rb) {
            return n1 == n2
                && (e1.base_ty() == e2.base_ty() || e1.is_unresolved() || e2.is_unresolved());
        }
        if let Ty::SimdVec(elem, _) = lb {
            let eb = elem.base_ty();
            return (eb.is_int() && rb.is_int()) || (eb.is_float() && rb.is_float());
        }
        if let Ty::SimdVec(elem, _) = rb {
            let eb = elem.base_ty();
            return (eb.is_int() && lb.is_int()) || (eb.is_float() && lb.is_float());
        }
        lb.can_coerce_to(rb) || rb.can_coerce_to(lb) || (lb.is_str_like() && rb.is_str_like())
    }

    pub(crate) fn resolve_operator_method(
        &self,
        ty: &Ty,
        method_name: &str,
    ) -> Option<crate::FnSig> {
        let type_name = match ty.base_ty() {
            Ty::Struct { name, .. } => name.as_str(),
            Ty::Enum(name) => name.as_str(),
            _ => return None,
        };
        let mut sig = self
            .methods
            .get(&(type_name.to_string(), method_name.to_string()))
            .cloned()?;
        let mut subst = HashMap::new();
        subst.insert("Self".to_string(), ty.base_ty().clone());
        for (_, _, pty) in &mut sig.params {
            *pty = pty.subst(&subst);
        }
        sig.ret = sig.ret.subst(&subst);
        Some(sig)
    }

    pub(crate) fn check_arith_binop(&mut self, op: BinOp, lt: &Ty, rt: &Ty, span: Span) -> Ty {
        let lb = lt.base_ty();
        let rb = rt.base_ty();
        if lb.is_unresolved() || rb.is_unresolved() {
            return if lb.is_unresolved() {
                rt.clone()
            } else {
                lt.clone()
            };
        }
        if op == BinOp::Add
            && matches!(lb, Ty::String | Ty::Str)
            && matches!(rb, Ty::String | Ty::Str)
        {
            return Ty::String;
        }
        if lb.is_int() && rb.is_int() {
            return lt.clone();
        }
        if lb.is_float() && rb.is_float() {
            return lt.clone();
        }
        if let (Ty::SimdVec(e1, n1), Ty::SimdVec(e2, n2)) = (lb, rb) {
            if n1 == n2
                && (e1.base_ty() == e2.base_ty() || e1.is_unresolved() || e2.is_unresolved())
            {
                return lt.clone();
            }
        } else if let Ty::SimdVec(elem, _) = lb {
            if (elem.is_int() && rb.is_int()) || (elem.is_float() && rb.is_float()) {
                return lt.clone();
            }
        } else if let Ty::SimdVec(elem, _) = rb {
            if (elem.is_int() && lb.is_int()) || (elem.is_float() && lb.is_float()) {
                return rt.clone();
            }
        }
        if matches!(lb, Ty::TypeParam(_)) {
            return lt.clone();
        }
        let mname = match op {
            BinOp::Add => "add",
            BinOp::Sub => "sub",
            BinOp::Mul => "mul",
            BinOp::Div => "div",
            BinOp::Rem => "rem",
            _ => "",
        };
        if !mname.is_empty() {
            if let Some(sig) = self.resolve_operator_method(lt, mname) {
                if let Some((_, _, pty)) = sig.params.first() {
                    if !rt.can_coerce_to(pty) && !pty.is_unresolved() && !rt.is_unresolved() {
                        let op_str = match op {
                            BinOp::Add => "+",
                            BinOp::Sub => "-",
                            BinOp::Mul => "*",
                            BinOp::Div => "/",
                            BinOp::Rem => "%",
                            _ => "+",
                        };
                        let lt_s = lt.display_name();
                        let pty_s = pty.display_name();
                        let rt_s = rt.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "operator `{op_str}` on `{lt_s}` expects `{pty_s}`, found `{rt_s}`"
                                ),
                                span,
                            )
                            .with_code("T0009")
                            .with_label(format!("expected `{pty_s}`, found `{rt_s}`"))
                            .with_help(format!(
                                "convert the right-hand operand to `{pty_s}` before applying `{op_str}`"
                            )),
                        );
                    }
                }
                return sig.ret;
            }
        }
        let op_str = match op {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            _ => "+",
        };
        let lt_s = lt.display_name();
        let rt_s = rt.display_name();
        self.errors.push(
            Diagnostic::new(
                format!("cannot apply `{op_str}` to incompatible types `{lt_s}` and `{rt_s}`"),
                span,
            )
            .with_code("T0009")
            .with_label(format!("invalid operands `{lt_s}` {op_str} `{rt_s}`"))
            .with_help("convert both operands to the same numeric type (e.g. `.to_i64`, `.to_f64`) or implement the operator trait"),
        );
        lt.clone()
    }

    pub(crate) fn extract_mut_target_ident(expr: &Expr) -> Option<&str> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.as_str()),
            ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => {
                Self::extract_mut_target_ident(base)
            }
            ExprKind::Binary {
                op: BinOp::Shl,
                left,
                ..
            } => Self::extract_mut_target_ident(left),
            _ => None,
        }
    }

    pub(crate) fn check_string_receiver_mutable(
        &mut self,
        receiver: &Expr,
        op_desc: &str,
        span: Span,
        env: &HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) {
        if let Some(root_field) = Self::extract_root_field_ref(receiver) {
            self.check_field_access_uses(root_field, true, span, ctx);
        }
        if let Some(root) = Self::extract_mut_target_ident(receiver) {
            if let Some(info) = env.get(root) {
                if matches!(info.ty.base_ty(), Ty::Shared(_)) {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "cannot mutate through immutable `Shared` binding `{root}` via {op_desc} (acyclic ARC is strictly read-only)"
                            ),
                            span,
                        )
                        .with_code("M0002")
                        .with_label(format!("`{root}` is an immutable `Shared[T]`"))
                        .with_help("extract an owned copy via `.get`, or use `Locked[T]` (`std.sync.mutex`) for shared mutable state"),
                    );
                } else if info.is_immutable_param {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "cannot mutate immutable parameter `{root}` via {op_desc} (MVS rule: declare parameter as `mut {root}: String` or `take {root}: String`)"
                            ),
                            span,
                        )
                        .with_code("M0002")
                        .with_label(format!("`{root}` is an immutable parameter"))
                        .with_help(format!(
                            "declare the parameter as `mut {root}: String` (or `take {root}: String`)"
                        )),
                    );
                }
            }
        }
    }

    pub(crate) fn check_array_receiver_mutable(
        &mut self,
        receiver: &Expr,
        op_desc: &str,
        span: Span,
        env: &HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) {
        if let Some(root_field) = Self::extract_root_field_ref(receiver) {
            self.check_field_access_uses(root_field, true, span, ctx);
        }
        if let Some(root) = Self::extract_mut_target_ident(receiver) {
            if let Some(info) = env.get(root) {
                if matches!(info.ty.base_ty(), Ty::Shared(_)) {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "cannot mutate through immutable `Shared` binding `{root}` via {op_desc} (acyclic ARC is strictly read-only)"
                            ),
                            span,
                        )
                        .with_code("M0002")
                        .with_label(format!("`{root}` is an immutable `Shared[T]`"))
                        .with_help("extract an owned copy via `.get`, or use `Locked[T]` (`std.sync.mutex`) for shared mutable state"),
                    );
                } else if info.is_immutable_param {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "cannot mutate immutable parameter `{root}` via {op_desc} (MVS rule: declare parameter as `mut {root}: Array[...]` or `take {root}: Array[...]`)"
                            ),
                            span,
                        )
                        .with_code("M0002")
                        .with_label(format!("`{root}` is an immutable parameter"))
                        .with_help(format!(
                            "declare the parameter as `mut {root}: Array[...]` (or `take {root}: Array[...]`)"
                        )),
                    );
                }
            }
        }
    }

    pub(crate) fn is_droppable_ty(&self, ty: &Ty) -> bool {
        let mut visiting = HashSet::new();
        self.is_droppable_ty_inner(ty, &mut visiting)
    }

    pub(crate) fn is_droppable_ty_inner(&self, ty: &Ty, visiting: &mut HashSet<String>) -> bool {
        if self.contains_custom_drop(ty) {
            return true;
        }
        match ty.base_ty() {
            Ty::String | Ty::Array(_) | Ty::Map(_, _) | Ty::Pool(_) | Ty::Shared(_) | Ty::Box(_) => {
                true
            }
            Ty::Enum(ename) => {
                let key = format!("enum:{ename}");
                if !visiting.insert(key) {
                    return false;
                }
                self.enums.get(ename).is_some_and(|variants| {
                    variants.iter().any(|v| {
                        self.enum_variants
                            .get(&(ename.clone(), v.clone()))
                            .is_some_and(|ftys| {
                                ftys.iter()
                                    .any(|ft| self.is_droppable_ty_inner(ft, visiting))
                            })
                    })
                })
            }
            Ty::Option(inner) => self.is_droppable_ty_inner(inner, visiting),
            Ty::Result(ok, err) => {
                self.is_droppable_ty_inner(ok, visiting)
                    || self.is_droppable_ty_inner(err, visiting)
            }
            Ty::Tuple(elems) => elems.iter().any(|e| self.is_droppable_ty_inner(e, visiting)),
            Ty::FixedArray(inner, _) => self.is_droppable_ty_inner(inner, visiting),
            Ty::Struct { name, .. } => {
                if !visiting.insert(name.clone()) {
                    return false;
                }
                self.structs.get(name).is_some_and(|st| {
                    st.fields
                        .iter()
                        .any(|(_, ft, _)| self.is_droppable_ty_inner(ft, visiting))
                })
            }
            _ => false,
        }
    }

    pub(crate) fn check_bitwise_binop(&mut self, op: BinOp, lt: &Ty, rt: &Ty, span: Span) -> Ty {
        let lb = lt.base_ty();
        let rb = rt.base_ty();
        if op == BinOp::Shl && matches!(lb, Ty::String) {
            return lb.clone();
        }
        if lb.is_unresolved() || rb.is_unresolved() {
            return if lb.is_unresolved() {
                rt.clone()
            } else {
                lt.clone()
            };
        }
        if lb.is_int() && rb.is_int() {
            return lt.clone();
        }
        let allow_bool_mask = matches!(op, BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor);
        let vec_elem_ok = |e: &Ty| {
            e.is_int() || e.is_unresolved() || (allow_bool_mask && matches!(e.base_ty(), Ty::Bool))
        };
        if let (Ty::SimdVec(e1, n1), Ty::SimdVec(e2, n2)) = (lb, rb) {
            if n1 == n2
                && vec_elem_ok(e1)
                && vec_elem_ok(e2)
                && (e1.base_ty() == e2.base_ty() || e1.is_unresolved() || e2.is_unresolved())
            {
                return lt.clone();
            }
        } else if let Ty::SimdVec(elem, _) = lb {
            if elem.is_int() && rb.is_int() {
                return lt.clone();
            }
        } else if let Ty::SimdVec(elem, _) = rb {
            if elem.is_int() && lb.is_int() {
                return rt.clone();
            }
        }
        if matches!(lb, Ty::TypeParam(_)) {
            return lt.clone();
        }
        let mname = match op {
            BinOp::BitAnd => "bit_and",
            BinOp::BitOr => "bit_or",
            BinOp::BitXor => "bit_xor",
            BinOp::Shl => "shl",
            BinOp::Shr => "shr",
            _ => "",
        };
        if !mname.is_empty() {
            if let Some(sig) = self.resolve_operator_method(lt, mname) {
                if let Some((_, _, pty)) = sig.params.first() {
                    if !rt.can_coerce_to(pty) && !pty.is_unresolved() && !rt.is_unresolved() {
                        let op_str = match op {
                            BinOp::BitAnd => "&",
                            BinOp::BitOr => "|",
                            BinOp::BitXor => "^",
                            BinOp::Shl => "<<",
                            BinOp::Shr => ">>",
                            _ => "&",
                        };
                        let lt_s = lt.display_name();
                        let pty_s = pty.display_name();
                        let rt_s = rt.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "operator `{op_str}` on `{lt_s}` expects `{pty_s}`, found `{rt_s}`"
                                ),
                                span,
                            )
                            .with_code("T0009")
                            .with_label(format!("expected `{pty_s}`, found `{rt_s}`"))
                            .with_help(format!(
                                "convert the right-hand operand to `{pty_s}` before applying `{op_str}`"
                            )),
                        );
                    }
                }
                return sig.ret;
            }
        }
        let op_str = match op {
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
            _ => "&",
        };
        let lt_s = lt.display_name();
        let rt_s = rt.display_name();
        self.errors.push(
            Diagnostic::new(
                format!(
                    "bitwise/shift operator `{op_str}` requires integer operands, found `{lt_s}` and `{rt_s}`"
                ),
                span,
            )
            .with_code("T0009")
            .with_label(format!("non-integer operands `{lt_s}` {op_str} `{rt_s}`"))
            .with_help("convert operands to an integer type (e.g. `Int64`, `UInt64`, `UInt32`)"),
        );
        lt.clone()
    }

    pub(crate) fn check_compound_assign_op(&mut self, op: AssignOp, lhs_ty: &Ty, val_ty: &Ty, span: Span) {
        if lhs_ty.is_unresolved() || val_ty.is_unresolved() {
            return;
        }
        let bin_op = match op {
            AssignOp::AddAssign => BinOp::Add,
            AssignOp::SubAssign => BinOp::Sub,
            AssignOp::MulAssign => BinOp::Mul,
            AssignOp::DivAssign => BinOp::Div,
            _ => return,
        };
        let prev_errs = self.errors.len();
        let res_ty = self.check_arith_binop(bin_op, lhs_ty, val_ty, span);
        if self.errors.len() > prev_errs {
            if let Some(last) = self.errors.last_mut() {
                last.message = format!("type mismatch in compound assignment: {}", last.message);
            }
        } else if !res_ty.can_coerce_to(lhs_ty) {
            let lhs_s = lhs_ty.display_name();
            let res_s = res_ty.display_name();
            self.errors.push(
                Diagnostic::new(
                    format!(
                        "type mismatch in compound assignment: left side has `{lhs_s}`, result has `{res_s}`"
                    ),
                    span,
                )
                .with_code("T0001")
                .with_label(format!("expected `{lhs_s}`, found `{res_s}`"))
                .with_help(format!("convert the right-hand side to `{lhs_s}`")),
            );
        }
    }

    pub(crate) fn edit_distance(a: &str, b: &str) -> usize {
        let a_chars: Vec<char> = a.chars().collect();
        let b_chars: Vec<char> = b.chars().collect();
        let m = a_chars.len();
        let n = b_chars.len();
        let mut prev: Vec<usize> = (0..=n).collect();
        let mut curr = vec![0usize; n + 1];
        for i in 1..=m {
            curr[0] = i;
            for j in 1..=n {
                let cost = usize::from(a_chars[i - 1] != b_chars[j - 1]);
                curr[j] = (prev[j] + 1)
                    .min(curr[j - 1] + 1)
                    .min(prev[j - 1] + cost);
            }
            std::mem::swap(&mut prev, &mut curr);
        }
        prev[n]
    }

    pub(crate) fn closest_match<'a>(
        needle: &str,
        candidates: impl IntoIterator<Item = &'a str>,
    ) -> Option<&'a str> {
        let max_dist = if needle.len() <= 2 { 1 } else { 2 };
        let mut best: Option<(&'a str, usize)> = None;
        for cand in candidates {
            if cand == needle || cand.is_empty() {
                continue;
            }
            let d = Self::edit_distance(needle, cand);
            if d <= max_dist && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((cand, d));
            }
        }
        best.map(|(s, _)| s)
    }

    pub(crate) fn type_mismatch_diag(
        msg: impl Into<String>,
        expected: &Ty,
        found: &Ty,
        span: Span,
    ) -> Diagnostic {
        let exp_s = expected.display_name();
        let fnd_s = found.display_name();
        let mut diag = Diagnostic::new(msg, span)
            .with_code("T0001")
            .with_label(format!("expected `{exp_s}`, found `{fnd_s}`"));

        let help = match (expected.base_ty(), found.base_ty()) {
            (Ty::UInt64, Ty::Int64 | Ty::Int32 | Ty::UInt32 | Ty::UInt16 | Ty::UInt8) => {
                Some("use a `UInt64` literal suffix (e.g. `0_u64`) or convert with `.to_u64`".to_string())
            }
            (Ty::UInt32, Ty::Int64 | Ty::Int32 | Ty::UInt64) => {
                Some("use a `UInt32` literal suffix (e.g. `0_u32`) or convert with `.to_u32`".to_string())
            }
            (Ty::UInt16, Ty::Int64 | Ty::Int32 | Ty::UInt64 | Ty::UInt32) => {
                Some("use a `UInt16` literal suffix (e.g. `0_u16`) or convert with `.to_u16`".to_string())
            }
            (Ty::UInt8, Ty::Int64 | Ty::Int32 | Ty::UInt64 | Ty::UInt32) => {
                Some("use a `UInt8` literal suffix (e.g. `0_u8`) or convert with `.to_u8`".to_string())
            }
            (Ty::Int32, Ty::Int64 | Ty::UInt64 | Ty::UInt32) => {
                Some("use an `Int32` literal suffix (e.g. `0_i32`) or convert with `.to_i32`".to_string())
            }
            (Ty::Int64, Ty::UInt64 | Ty::Int32 | Ty::UInt32 | Ty::UInt16 | Ty::UInt8) => {
                Some("convert to `Int64` explicitly with `.to_i64`".to_string())
            }
            (Ty::Float64, Ty::Int64 | Ty::UInt64 | Ty::Float32) => {
                Some("use a float literal (e.g. `0.0`) or convert with `.to_f64`".to_string())
            }
            (Ty::String, Ty::Str) => {
                Some("convert the borrowed `StrView` to an owned `String` with `.to_string`".to_string())
            }
            (Ty::Str, Ty::String) => {
                Some("borrow the `String` as a `StrView` with `.as_str`".to_string())
            }
            (Ty::CStr, Ty::String) => {
                Some("obtain a NUL-terminated `CStr` with `.as_cstr` (or `CString.try_new`)".to_string())
            }
            (Ty::CStr, Ty::Str) => {
                Some("materialize a NUL-terminated string first: `.to_string.as_cstr` (or `CString.try_new`)".to_string())
            }
            (Ty::Option(inner), f) if f.can_coerce_to(inner) => {
                Some("wrap the value in `Some(...)`".to_string())
            }
            (e, Ty::Option(inner)) if inner.can_coerce_to(e) => {
                Some("unwrap the `Option` with `match`, `if x`, or `.unwrap_or(default)`".to_string())
            }
            (Ty::Result(ok, _), f) if f.can_coerce_to(ok) => {
                Some("wrap the value in `Ok(...)`".to_string())
            }
            (e, Ty::Result(ok, _)) if ok.can_coerce_to(e) => {
                Some("propagate the error with `try` or handle both cases with `match`".to_string())
            }
            _ => None,
        };
        if let Some(h) = help {
            diag = diag.with_help(h);
        }
        diag
    }

    pub(crate) fn extract_type_expr_ident(expr: &Expr) -> Option<&str> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.as_str()),
            ExprKind::FieldAccess { field, .. } => Some(field.as_str()),
            ExprKind::Path { member, .. } => Some(member.as_str()),
            ExprKind::Call { callee, .. } => Self::extract_type_expr_ident(callee),
            _ => None,
        }
    }

    pub(crate) fn extract_root_ident(expr: &Expr) -> Option<&str> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.as_str()),
            ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => {
                Self::extract_root_ident(base)
            }
            ExprKind::Call { callee, .. } => Self::extract_root_ident(callee),
            _ => None,
        }
    }

    pub(crate) fn extract_root_field_ref(expr: &Expr) -> Option<&str> {
        match &expr.kind {
            ExprKind::FieldRef(f) => Some(f.as_str()),
            ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => {
                Self::extract_root_field_ref(base)
            }
            ExprKind::Call { callee, .. } => Self::extract_root_field_ref(callee),
            _ => None,
        }
    }

    pub(crate) fn extract_root_key(expr: &Expr) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.clone()),
            ExprKind::FieldRef(f) => Some(format!("@{f}")),
            ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => {
                Self::extract_root_key(base)
            }
            ExprKind::Call { callee, .. } => Self::extract_root_key(callee),
            _ => None,
        }
    }

    pub(crate) fn ty_has_pool_cursor(ty: &Ty) -> bool {
        match ty.base_ty() {
            Ty::PoolCursor(_) => true,
            Ty::Option(inner) => Self::ty_has_pool_cursor(inner),
            Ty::Result(ok, err) => Self::ty_has_pool_cursor(ok) || Self::ty_has_pool_cursor(err),
            Ty::Tuple(es) => es.iter().any(Self::ty_has_pool_cursor),
            _ => false,
        }
    }

    pub(crate) fn extract_cursor_pool_root(
        expr: &Expr,
        env: &HashMap<String, VarInfo>,
    ) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(n) => env.get(n).and_then(|v| v.cursor_pool_root.clone()),
            ExprKind::Call { callee, .. } => {
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "at" {
                        return Self::extract_root_key(base);
                    }
                    if field == "go" {
                        return Self::extract_cursor_pool_root(base, env);
                    }
                }
                Self::extract_cursor_pool_root(callee, env)
            }
            ExprKind::FieldAccess { base, .. } => Self::extract_cursor_pool_root(base, env),
            ExprKind::OrControl { expr: inner, .. }
            | ExprKind::Unary { expr: inner, .. } => Self::extract_cursor_pool_root(inner, env),
            ExprKind::Binary {
                op: BinOp::Coalesce,
                left,
                ..
            } => Self::extract_cursor_pool_root(left, env),
            _ => None,
        }
    }

    pub(crate) fn invalidate_pool_cursors(
        pool_root: &str,
        mut_span: Span,
        env: &mut HashMap<String, VarInfo>,
    ) {
        for info in env.values_mut() {
            if info.cursor_pool_root.as_deref() == Some(pool_root) && info.invalidated_span.is_none()
            {
                info.invalidated_span = Some(mut_span);
            }
        }
    }

    pub(crate) fn set_pattern_cursor_root(
        pat: &Pattern,
        pool_root: &str,
        env: &mut HashMap<String, VarInfo>,
    ) {
        match pat {
            Pattern::Ident(name) => {
                if let Some(info) = env.get_mut(name) {
                    if Self::ty_has_pool_cursor(&info.ty) {
                        info.cursor_pool_root = Some(pool_root.to_string());
                    }
                }
            }
            Pattern::Tuple(ps) | Pattern::Or(ps) => {
                for p in ps {
                    Self::set_pattern_cursor_root(p, pool_root, env);
                }
            }
            Pattern::Variant { args, .. } => {
                for p in args {
                    Self::set_pattern_cursor_root(p, pool_root, env);
                }
            }
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
        }
    }

    pub(crate) fn parse_int_lit_ty(raw: &str) -> Ty {
        if raw.ends_with("_u128") {
            Ty::UInt128
        } else if raw.ends_with("_i128") {
            Ty::Int128
        } else if raw.ends_with("_bf16") {
            Ty::BFloat16
        } else if raw.ends_with("_f8e5m2") {
            Ty::Float8E5M2
        } else if raw.ends_with("_f8e4m3") || raw.ends_with("_f8") {
            Ty::Float8E4M3
        } else if raw.ends_with("_f4e2m1") || raw.ends_with("_f4") {
            Ty::Float4E2M1
        } else if raw.ends_with("_f16") {
            Ty::Float16
        } else if raw.ends_with("_f32") {
            Ty::Float32
        } else if raw.ends_with("_f64") {
            Ty::Float64
        } else if raw.ends_with("_u8") {
            Ty::UInt8
        } else if raw.ends_with("_u16") {
            Ty::UInt16
        } else if raw.ends_with("_u32") {
            Ty::UInt32
        } else if raw.ends_with("_u64") || raw.ends_with("_usize") || raw.ends_with("_size") {
            Ty::UInt64
        } else if raw.ends_with("_i8") {
            Ty::Int8
        } else if raw.ends_with("_i16") {
            Ty::Int16
        } else if raw.ends_with("_i32") {
            Ty::Int32
        } else {
            Ty::Int64
        }
    }

    pub(crate) fn parse_float_lit_ty(raw: &str) -> Ty {
        if raw.ends_with("_bf16") {
            Ty::BFloat16
        } else if raw.ends_with("_f8e5m2") {
            Ty::Float8E5M2
        } else if raw.ends_with("_f8e4m3") || raw.ends_with("_f8") {
            Ty::Float8E4M3
        } else if raw.ends_with("_f4e2m1") || raw.ends_with("_f4") {
            Ty::Float4E2M1
        } else if raw.ends_with("_f16") {
            Ty::Float16
        } else if raw.ends_with("_f32") {
            Ty::Float32
        } else {
            Ty::Float64
        }
    }

    pub(crate) fn parse_usize_lit(raw: &str) -> Option<usize> {
        let mut s = raw;
        for suf in [
            "_u8", "_u16", "_u32", "_u64", "_i8", "_i16", "_i32", "_i64", "_usize", "_size",
        ] {
            if let Some(stripped) = s.strip_suffix(suf) {
                s = stripped;
                break;
            }
        }
        let clean = s.replace('_', "");
        if let Some(hex) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X")) {
            usize::from_str_radix(hex, 16).ok()
        } else if let Some(bin) = clean.strip_prefix("0b").or_else(|| clean.strip_prefix("0B")) {
            usize::from_str_radix(bin, 2).ok()
        } else if let Some(oct) = clean.strip_prefix("0o").or_else(|| clean.strip_prefix("0O")) {
            usize::from_str_radix(oct, 8).ok()
        } else {
            clean.parse::<usize>().ok()
        }
    }
}
