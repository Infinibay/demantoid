use super::*;

impl<'a> VirLowerer<'a> {
    pub(super) fn has_refined_params(&self, f: &FnDecl) -> bool {
        f.params.iter().any(|p| match p {
            Param::Regular { ty, .. } => {
                let name = self.resolve_type_name(ty);
                self.refinements.contains_key(&name)
            }
            _ => false,
        })
    }

    pub(super) fn fresh_tmp(&self, prefix: &str) -> String {
        let id = self.tmp_counter.get();
        self.tmp_counter.set(id + 1);
        format!("__{prefix}_{id}")
    }

    pub(super) fn opaque_bool(&self, prefix: &str) -> VirExpr {
        VirExpr::eq(VirExpr::Opaque(self.fresh_tmp(prefix)), VirExpr::int(1))
    }

    pub(super) fn resolve_type_name(&self, ty: &TypeExpr) -> String {
        match &ty.kind {
            TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
            TypeKind::Mut(inner) | TypeKind::Indirect(inner) => self.resolve_type_name(inner),
            _ => String::new(),
        }
    }

    pub(super) fn resolve_type_expr_to_ty(&self, ty: &TypeExpr) -> Option<Ty> {
        match &ty.kind {
            TypeKind::Mut(inner) | TypeKind::Indirect(inner) => {
                self.resolve_type_expr_to_ty(inner)
            }
            TypeKind::Optional(inner) => {
                let inner_ty = self.resolve_type_expr_to_ty(inner).unwrap_or(Ty::Unknown);
                Some(Ty::Option(Box::new(inner_ty)))
            }
            TypeKind::Named { path, args } => {
                let name = path.last().cloned().unwrap_or_default();
                if name.is_empty() {
                    return None;
                }
                match name.as_str() {
                    "Int128" | "I128" => Some(Ty::Int128),
                    "Int" | "Int64" | "ISize" => Some(Ty::Int64),
                    "Int32" => Some(Ty::Int32),
                    "Int16" => Some(Ty::Int16),
                    "Int8" => Some(Ty::Int8),
                    "UInt128" | "U128" => Some(Ty::UInt128),
                    "UInt" | "UInt64" | "Size" | "USize" => Some(Ty::UInt64),
                    "UInt32" => Some(Ty::UInt32),
                    "UInt16" => Some(Ty::UInt16),
                    "UInt8" => Some(Ty::UInt8),
                    "Bool" => Some(Ty::Bool),
                    "Unit" => Some(Ty::Unit),
                    "Float64" => Some(Ty::Float64),
                    "Float32" => Some(Ty::Float32),
                    "Float16" | "F16" => Some(Ty::Float16),
                    "BFloat16" | "BF16" => Some(Ty::BFloat16),
                    "Float8E4M3" | "F8E4M3" | "FP8" => Some(Ty::Float8E4M3),
                    "Float8E5M2" | "F8E5M2" => Some(Ty::Float8E5M2),
                    "Float4E2M1" | "F4E2M1" | "FP4" => Some(Ty::Float4E2M1),
                    "Float4x2" | "FP4x2" => Some(Ty::Float4x2),
                    "GpuSlice" | "DeviceSlice" => {
                        let elem = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Some(Ty::GpuSlice(Box::new(elem)))
                    }
                    "Bytes" => Some(Ty::Bytes),
                    "StrView" => Some(Ty::Str),
                    "String" => Some(Ty::String),
                    "Array" => {
                        let elem = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Some(Ty::Array(Box::new(elem)))
                    }
                    "FixedArray" => {
                        let elem = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Some(Ty::FixedArray(Box::new(elem), None))
                    }
                    "Option" => {
                        let elem = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Some(Ty::Option(Box::new(elem)))
                    }
                    "Box" if !self.structs.contains_key("Box") => {
                        args.first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                    }
                    "Result" => {
                        let ok = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        let err = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::Type(t) => self.resolve_type_expr_to_ty(t),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Some(Ty::Result(Box::new(ok), Box::new(err)))
                    }
                    _ if self.structs.contains_key(&name) => {
                        Some(Ty::Struct {
                            name,
                            is_view: false,
                        })
                    }
                    _ if self.enums.contains_key(&name) => {
                        Some(Ty::Enum(name))
                    }
                    _ => {
                        if let Some(aliased) = self.checked.type_aliases.get(&name) {
                            return Some(aliased.clone());
                        }
                        if name
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_uppercase())
                        {
                            return Some(Ty::TypeParam(name));
                        }
                        None
                    }
                }
            }
            _ => None,
        }
    }

    pub(super) fn vir_type(&self, ty: &TypeExpr) -> VirType {
        let name = self.resolve_type_name(ty);
        match name.as_str() {
            "Bool" => VirType::Bool,
            "Unit" => VirType::Unit,
            _ if self.structs.contains_key(&name) => VirType::Struct(name),
            _ => {
                if let Some(aliased) = self.checked.type_aliases.get(&name) {
                    match aliased.base_ty() {
                        Ty::Bool => VirType::Bool,
                        Ty::Unit => VirType::Unit,
                        Ty::Struct { name: sn, .. } => VirType::Struct(sn.clone()),
                        _ => VirType::Int,
                    }
                } else {
                    VirType::Int
                }
            }
        }
    }

    pub(super) fn int_range_for_ty(ty: &Ty) -> Option<(BigInt, BigInt)> {
        match ty.base_ty() {
            Ty::UInt128 => Some((BigInt::zero(), BigInt::from_u128(u128::MAX))),
            Ty::Int128 => Some((BigInt::from_i128(i128::MIN), BigInt::from_i128(i128::MAX))),
            Ty::UInt64 => Some((BigInt::zero(), u64_max())),
            Ty::Int64 => Some((i64_min(), i64_max())),
            Ty::UInt32 => Some((BigInt::zero(), BigInt::from_u64(u32::MAX as u64))),
            Ty::Int32 => Some((
                BigInt::from_i64(i32::MIN as i64),
                BigInt::from_i64(i32::MAX as i64),
            )),
            Ty::UInt16 => Some((BigInt::zero(), BigInt::from_i64(u16::MAX as i64))),
            Ty::Int16 => Some((
                BigInt::from_i64(i16::MIN as i64),
                BigInt::from_i64(i16::MAX as i64),
            )),
            Ty::UInt8 => Some((BigInt::zero(), BigInt::from_i64(255))),
            Ty::Int8 => Some((BigInt::from_i64(-128), BigInt::from_i64(127))),
            _ => None,
        }
    }

    pub(super) fn int_bounds_for_ty(ty: &Ty, var_expr: &VirExpr) -> Option<VirExpr> {
        let (lo, hi) = Self::int_range_for_ty(ty)?;
        Some(VirExpr::and(
            VirExpr::le(VirExpr::Int(lo), var_expr.clone()),
            VirExpr::le(var_expr.clone(), VirExpr::Int(hi)),
        ))
    }

    pub(super) fn signed_min_for_ty(ty: &Ty) -> Option<BigInt> {
        match ty.base_ty() {
            Ty::Int8 => Some(BigInt::from_i64(i8::MIN as i64)),
            Ty::Int16 => Some(BigInt::from_i64(i16::MIN as i64)),
            Ty::Int32 => Some(BigInt::from_i64(i32::MIN as i64)),
            Ty::Int64 => Some(i64_min()),
            Ty::Int128 => Some(BigInt::from_i128(i128::MIN)),
            Ty::UInt8 | Ty::UInt16 | Ty::UInt32 | Ty::UInt64 | Ty::UInt128 => None,
            _ => Some(i64_min()),
        }
    }

    pub(super) fn is_unsigned_ty(ty: &Ty) -> bool {
        matches!(
            ty.base_ty(),
            Ty::UInt8 | Ty::UInt16 | Ty::UInt32 | Ty::UInt64 | Ty::UInt128
        )
    }

    pub(super) fn collect_refinement_preds(
        &self,
        raw_name: &str,
        var_expr: &VirExpr,
        out: &mut Vec<VirExpr>,
        visited: &mut HashSet<String>,
    ) {
        if !visited.insert(raw_name.to_string()) {
            return;
        }
        if let Some(Ty::Refined { base, .. }) = self.checked.type_aliases.get(raw_name) {
            if let Ty::Refined {
                name: inner_name, ..
            } = base.as_ref()
            {
                self.collect_refinement_preds(inner_name, var_expr, out, visited);
            }
        }
        if let Some(pred) = self.refinements.get(raw_name) {
            let pred_vir = self.lower_expr_internal(pred, Some(var_expr), &HashMap::new(), &HashMap::new());
            out.push(pred_vir);
        }
    }

    pub(super) fn type_bounds_for(
        &self,
        var_expr: &VirExpr,
        ty: &TypeExpr,
        outer_env: &HashMap<String, VirExpr>,
        outer_types: &HashMap<String, Ty>,
    ) -> Vec<VirExpr> {
        let mut out = Vec::new();
        let mut visited_structs = HashSet::new();
        self.type_bounds_for_rec(
            var_expr,
            ty,
            outer_env,
            outer_types,
            &mut out,
            &mut visited_structs,
        );
        out
    }

    pub(super) fn const_generic_subst_for_type(
        &self,
        st: &StructDecl,
        ty: &TypeExpr,
        outer_const_env: &HashMap<String, VirExpr>,
        outer_types: &HashMap<String, Ty>,
    ) -> HashMap<String, VirExpr> {
        let mut map = HashMap::new();
        let type_args = match &ty.kind {
            TypeKind::Named { args, .. } => args.as_slice(),
            TypeKind::Mut(inner) => match &inner.kind {
                TypeKind::Named { args, .. } => args.as_slice(),
                _ => &[],
            },
            _ => &[],
        };
        for (idx, gparam) in st.generics.iter().enumerate() {
            if let GenericParam::Const { name, .. } = gparam {
                if let Some(arg) = type_args.get(idx) {
                    if let Some(val) =
                        self.lower_const_type_arg_strict(arg, outer_const_env, outer_types)
                    {
                        map.insert(name.clone(), val);
                    }
                } else if let Some(val) = outer_const_env.get(name) {
                    map.insert(name.clone(), val.clone());
                }
            }
        }
        map
    }

    /// Lower a const generic type argument strictly against `const_env` and module `consts`,
    /// returning `None` if it references any unbound/unknown identifier (preventing caller-var capture).
    pub(super) fn lower_const_type_arg_strict(
        &self,
        arg: &TypeArg,
        const_env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> Option<VirExpr> {
        match arg {
            TypeArg::ConstExpr(e) => {
                if !self.expr_idents_bound_in(e, const_env) {
                    return None;
                }
                Some(self.lower_expr_internal(e, None, const_env, var_types))
            }
            TypeArg::Type(TypeExpr {
                kind: TypeKind::Named { path, args },
                ..
            }) if args.is_empty() && path.len() == 1 => {
                let ident = &path[0];
                if let Some(v) = const_env.get(ident) {
                    Some(v.clone())
                } else if let Some((_, const_expr)) = self.consts.get(ident) {
                    Some(self.lower_expr_internal(
                        const_expr,
                        None,
                        &HashMap::new(),
                        &HashMap::new(),
                    ))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub(super) fn extract_dotted_mod_path(expr: &Expr) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.clone()),
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => Some(format!("{}.{field}", Self::extract_dotted_mod_path(base)?)),
            _ => None,
        }
    }

    pub(super) fn resolve_module_const<'b>(
        &'b self,
        base: &Expr,
        field: &str,
        env: Option<&HashMap<String, VirExpr>>,
        var_types: Option<&HashMap<String, Ty>>,
    ) -> Option<(String, String, &'b (TypeExpr, Expr))> {
        let dotted = Self::extract_dotted_mod_path(base)?;
        let root = dotted.split('.').next().unwrap_or("");
        if env.is_some_and(|e| e.contains_key(root))
            || var_types.is_some_and(|vt| vt.contains_key(root))
        {
            return None;
        }
        let target_mod = self.resolve_module_alias(&dotted)?;
        self.module_consts
            .get(&(target_mod.clone(), field.to_string()))
            .map(|c| {
                let key = format!("{target_mod}.{field}");
                (target_mod, key, c)
            })
    }

    pub(super) fn expr_idents_bound_in(&self, expr: &Expr, env: &HashMap<String, VirExpr>) -> bool {
        match &expr.kind {
            ExprKind::IntLit(_) | ExprKind::BoolLit(_) | ExprKind::Nil => true,
            ExprKind::Ident(name) => {
                env.contains_key(name) || self.lookup_unqualified_const(name).is_some()
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => self.resolve_module_const(base, field, Some(env), None).is_some(),
            ExprKind::Unary { expr: inner, .. } => self.expr_idents_bound_in(inner, env),
            ExprKind::Binary { left, right, .. } => {
                self.expr_idents_bound_in(left, env) && self.expr_idents_bound_in(right, env)
            }
            _ => false,
        }
    }

    pub(super) fn struct_invariants_for(
        &self,
        var_expr: &VirExpr,
        ty: &TypeExpr,
        outer_const_env: &HashMap<String, VirExpr>,
        outer_types: &HashMap<String, Ty>,
    ) -> Vec<(String, Span, VirExpr)> {
        let raw_name = self.resolve_type_name(ty);
        let Some(st) = self.structs.get(&raw_name) else {
            return Vec::new();
        };
        if st.invariants.is_empty() {
            return Vec::new();
        }
        let mut inv_env = self.const_generic_subst_for_type(st, ty, outer_const_env, outer_types);
        inv_env.insert("self".to_string(), var_expr.clone());
        let mut inv_types = outer_types.clone();
        inv_types.insert(
            "self".to_string(),
            Ty::Struct {
                name: raw_name.clone(),
                is_view: st.is_view,
            },
        );
        for g in &st.generics {
            if let GenericParam::Const {
                name, ty: gty, ..
            } = g
            {
                if let Some(t) = self.resolve_type_expr_to_ty(gty) {
                    inv_types.insert(name.clone(), t);
                }
            }
        }
        // Temporarily scope `self`'s TypeExpr and const env so `@arr.view.count(...)` inside
        // the invariant resolves const generics from `ty`, never from caller variables.
        let prev_vte = self.current_var_type_exprs.borrow().clone();
        let prev_cenv = self.current_const_env.borrow().clone();
        {
            let mut vte = self.current_var_type_exprs.borrow_mut();
            vte.insert("self".to_string(), ty.clone());
        }
        *self.current_const_env.borrow_mut() = outer_const_env.clone();

        let res = st
            .invariants
            .iter()
            .map(|inv| {
                (
                    raw_name.clone(),
                    inv.span,
                    self.lower_expr_internal(inv, Some(var_expr), &inv_env, &inv_types),
                )
            })
            .collect();

        *self.current_var_type_exprs.borrow_mut() = prev_vte;
        *self.current_const_env.borrow_mut() = prev_cenv;
        res
    }

    /// Recursively collect all direct and nested struct invariants for `var_expr: ty`.
    pub(super) fn collect_all_struct_invariants_for(
        &self,
        var_expr: &VirExpr,
        ty: &TypeExpr,
        outer_const_env: &HashMap<String, VirExpr>,
        outer_types: &HashMap<String, Ty>,
        out: &mut Vec<(String, Span, VirExpr)>,
        visited_structs: &mut HashSet<String>,
    ) {
        if let TypeKind::Mut(inner) = &ty.kind {
            self.collect_all_struct_invariants_for(
                var_expr,
                inner,
                outer_const_env,
                outer_types,
                out,
                visited_structs,
            );
            return;
        }
        let raw_name = self.resolve_type_name(ty);
        let Some(st) = self.structs.get(&raw_name) else {
            return;
        };
        if !visited_structs.insert(raw_name.clone()) {
            return;
        }
        out.extend(self.struct_invariants_for(var_expr, ty, outer_const_env, outer_types));
        let st_const_env = self.const_generic_subst_for_type(st, ty, outer_const_env, outer_types);
        for field in &st.fields {
            let fexpr = VirExpr::Field {
                base: Box::new(var_expr.clone()),
                field: field.name.clone(),
            };
            self.collect_all_struct_invariants_for(
                &fexpr,
                &field.ty,
                &st_const_env,
                outer_types,
                out,
                visited_structs,
            );
        }
        visited_structs.remove(&raw_name);
    }

    /// Collect all direct and nested `StructInvTarget`s for exit-invariant checking of a struct value.
    pub(super) fn collect_struct_inv_targets<'b>(
        &'b self,
        ty: &TypeExpr,
        outer_const_env: &HashMap<String, VirExpr>,
        outer_types: &HashMap<String, Ty>,
        field_path: &mut Vec<String>,
        visited_structs: &mut HashSet<String>,
        out: &mut Vec<StructInvTarget<'b>>,
    ) {
        if let TypeKind::Mut(inner) = &ty.kind {
            self.collect_struct_inv_targets(
                inner,
                outer_const_env,
                outer_types,
                field_path,
                visited_structs,
                out,
            );
            return;
        }
        let raw_name = self.resolve_type_name(ty);
        let Some(st) = self.structs.get(&raw_name) else {
            return;
        };
        if !visited_structs.insert(raw_name.clone()) {
            return;
        }
        let st_const_env = self.const_generic_subst_for_type(st, ty, outer_const_env, outer_types);
        let mut st_const_types = HashMap::new();
        for g in &st.generics {
            if let GenericParam::Const {
                name, ty: gty, ..
            } = g
            {
                if let Some(t) = self.resolve_type_expr_to_ty(gty) {
                    st_const_types.insert(name.clone(), t);
                }
            }
        }
        for inv_expr in &st.invariants {
            out.push(StructInvTarget {
                field_path: field_path.clone(),
                struct_name: raw_name.clone(),
                struct_ty: ty.clone(),
                outer_const_env: outer_const_env.clone(),
                const_env: st_const_env.clone(),
                const_types: st_const_types.clone(),
                inv_expr,
                is_view: st.is_view,
            });
        }
        for field in &st.fields {
            field_path.push(field.name.clone());
            self.collect_struct_inv_targets(
                &field.ty,
                &st_const_env,
                outer_types,
                field_path,
                visited_structs,
                out,
            );
            field_path.pop();
        }
        visited_structs.remove(&raw_name);
    }

    pub(super) fn type_has_any_struct_invariants(
        &self,
        ty: &TypeExpr,
        visited: &mut HashSet<String>,
    ) -> bool {
        if let TypeKind::Mut(inner) = &ty.kind {
            return self.type_has_any_struct_invariants(inner, visited);
        }
        let raw_name = self.resolve_type_name(ty);
        let Some(st) = self.structs.get(&raw_name) else {
            return false;
        };
        if !visited.insert(raw_name.clone()) {
            return false;
        }
        let has = !st.invariants.is_empty()
            || st
                .fields
                .iter()
                .any(|f| self.type_has_any_struct_invariants(&f.ty, visited));
        visited.remove(&raw_name);
        has
    }

    pub(super) fn type_bounds_for_rec(
        &self,
        var_expr: &VirExpr,
        ty: &TypeExpr,
        outer_env: &HashMap<String, VirExpr>,
        outer_types: &HashMap<String, Ty>,
        out: &mut Vec<VirExpr>,
        visited_structs: &mut HashSet<String>,
    ) {
        // Optional `T?` domain axiom: value is either `Some(_)` or `None`
        if matches!(ty.kind, TypeKind::Optional(_)) {
            out.push(VirExpr::or(
                VirExpr::is_variant(var_expr.clone(), "Some"),
                VirExpr::is_variant(var_expr.clone(), "None"),
            ));
            return;
        }
        if let TypeKind::Mut(inner) = &ty.kind {
            self.type_bounds_for_rec(var_expr, inner, outer_env, outer_types, out, visited_structs);
            return;
        }
        let raw_name = self.resolve_type_name(ty);
        if raw_name.is_empty() {
            return;
        }
        match raw_name.as_str() {
            "Option" => {
                out.push(VirExpr::or(
                    VirExpr::is_variant(var_expr.clone(), "Some"),
                    VirExpr::is_variant(var_expr.clone(), "None"),
                ));
                return;
            }
            "Result" => {
                out.push(VirExpr::or(
                    VirExpr::is_variant(var_expr.clone(), "Ok"),
                    VirExpr::is_variant(var_expr.clone(), "Err"),
                ));
                return;
            }
            "Array" | "GpuSlice" | "DeviceSlice" | "Bytes" | "StrView" | "String" => {
                let sz = VirExpr::Field {
                    base: Box::new(var_expr.clone()),
                    field: "size".to_string(),
                };
                if let Some(b) = Self::int_bounds_for_ty(&Ty::UInt64, &sz) {
                    out.push(b);
                }
                return;
            }
            _ => {}
        }
        if let Some(en) = self.enums.get(&raw_name) {
            if !en.variants.is_empty() {
                let mut iter = en.variants.iter().map(|v| {
                    VirExpr::is_variant(var_expr.clone(), format!("{raw_name}::{}", v.name))
                });
                if let Some(first) = iter.next() {
                    out.push(iter.fold(first, VirExpr::or));
                }
            }
            return;
        }
        if let Some(resolved) = self.resolve_type_expr_to_ty(ty) {
            if let Some(b) = Self::int_bounds_for_ty(resolved.base_ty(), var_expr) {
                out.push(b);
            }
        }
        // Emit refinement predicate chain if refined
        if self.refinements.contains_key(&raw_name) {
            self.collect_refinement_preds(&raw_name, var_expr, out, &mut HashSet::new());
        }
        // Emit field bounds and struct invariants for struct parameters (with cycle guard)
        if let Some(st) = self.structs.get(&raw_name) {
            if visited_structs.insert(raw_name.clone()) {
                let st_env = self.const_generic_subst_for_type(st, ty, outer_env, outer_types);
                for field in &st.fields {
                    let fexpr = VirExpr::Field {
                        base: Box::new(var_expr.clone()),
                        field: field.name.clone(),
                    };
                    self.type_bounds_for_rec(
                        &fexpr,
                        &field.ty,
                        &st_env,
                        outer_types,
                        out,
                        visited_structs,
                    );
                }
                for (_, _, inv_vir) in self.struct_invariants_for(var_expr, ty, outer_env, outer_types)
                {
                    out.push(inv_vir);
                }
                visited_structs.remove(&raw_name);
            }
        }
    }

    pub(super) fn resolve_expr_type_and_const_env(
        &self,
        expr: &Expr,
        var_types: &HashMap<String, Ty>,
    ) -> Option<(TypeExpr, HashMap<String, VirExpr>)> {
        match &expr.kind {
            ExprKind::Ident(name) => {
                let ty = self.current_var_type_exprs.borrow().get(name)?.clone();
                let cenv = self.current_const_env.borrow().clone();
                Some((ty, cenv))
            }
            ExprKind::FieldRef(field) => {
                let self_ty = self.current_var_type_exprs.borrow().get("self")?.clone();
                let outer_cenv = self.current_const_env.borrow().clone();
                let sname = self.resolve_type_name(&self_ty);
                let st = self.structs.get(&sname)?;
                let st_cenv =
                    self.const_generic_subst_for_type(st, &self_ty, &outer_cenv, var_types);
                let fdecl = st.fields.iter().find(|f| f.name == *field)?;
                Some((fdecl.ty.clone(), st_cenv))
            }
            ExprKind::FieldAccess { base, field, .. } => {
                let (base_ty, base_cenv) = self.resolve_expr_type_and_const_env(base, var_types)?;
                let sname = self.resolve_type_name(&base_ty);
                let st = self.structs.get(&sname)?;
                let st_cenv =
                    self.const_generic_subst_for_type(st, &base_ty, &base_cenv, var_types);
                let fdecl = st.fields.iter().find(|f| f.name == *field)?;
                Some((fdecl.ty.clone(), st_cenv))
            }
            _ => None,
        }
    }

    pub(super) fn array_len_expr(
        &self,
        arr_ast: &Expr,
        arr_vir: &VirExpr,
        _env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> VirExpr {
        // Resolve `FixedArray[T, CAP]` strictly from the receiver's `TypeExpr` and its
        // substituted const-generic environment (never capturing arbitrary caller variables!).
        if let Some((ty_expr, st_const_env)) =
            self.resolve_expr_type_and_const_env(arr_ast, var_types)
        {
            let inner_ty = match &ty_expr.kind {
                TypeKind::Mut(inner) => inner.as_ref(),
                _ => &ty_expr,
            };
            if let TypeKind::Named { path, args } = &inner_ty.kind {
                if path.last().map(String::as_str) == Some("FixedArray") {
                    if let Some(len_arg) = args.get(1) {
                        if let Some(len_vir) = self.lower_const_type_arg_strict(
                            len_arg,
                            &st_const_env,
                            var_types,
                        ) {
                            return len_vir;
                        }
                    }
                }
            }
        }
        VirExpr::Field {
            base: Box::new(arr_vir.clone()),
            field: "size".to_string(),
        }
    }

    pub(super) fn maybe_wrap_optional(
        &self,
        val: VirExpr,
        ast_opt: Option<&Expr>,
        var_types: &HashMap<String, Ty>,
    ) -> VirExpr {
        if matches!(val, VirExpr::Ctor { ref tag, .. } if tag == "Some" || tag == "None") {
            return val;
        }
        if let Some(e) = ast_opt {
            if matches!(e.kind, ExprKind::Nil) {
                return val;
            }
            if matches!(e.kind, ExprKind::Ident(ref s) if s == "None") {
                return val;
            }
            if let Some(ty) = self.infer_expr_ty(e, var_types) {
                if matches!(ty.base_ty(), Ty::Option(_)) {
                    return val;
                }
                if !matches!(ty.base_ty(), Ty::Unknown) {
                    return VirExpr::ctor("Some", vec![val]);
                }
            }
        }
        if matches!(
            val,
            VirExpr::StructLit { .. }
                | VirExpr::StructUpdate { .. }
                | VirExpr::Int(_)
                | VirExpr::Bool(_)
                | VirExpr::Unit
                | VirExpr::Add(_, _)
                | VirExpr::Sub(_, _)
                | VirExpr::Mul(_, _)
                | VirExpr::TDiv(_, _)
                | VirExpr::TMod(_, _)
        ) {
            return VirExpr::ctor("Some", vec![val]);
        }
        val
    }

    pub(super) fn infer_expr_ty(&self, expr: &Expr, var_types: &HashMap<String, Ty>) -> Option<Ty> {
        match &expr.kind {
            ExprKind::IntLit(raw) => {
                let s = raw.trim();
                if s.ends_with("_i8") {
                    Some(Ty::Int8)
                } else if s.ends_with("_i16") {
                    Some(Ty::Int16)
                } else if s.ends_with("_i32") {
                    Some(Ty::Int32)
                } else if s.ends_with("_i128") {
                    Some(Ty::Int128)
                } else if s.ends_with("_u128") {
                    Some(Ty::UInt128)
                } else if s.ends_with("_i64") || s.ends_with("_isize") {
                    Some(Ty::Int64)
                } else if s.ends_with("_u8") {
                    Some(Ty::UInt8)
                } else if s.ends_with("_u16") {
                    Some(Ty::UInt16)
                } else if s.ends_with("_u32") {
                    Some(Ty::UInt32)
                } else if s.ends_with("_u64") || s.ends_with("_usize") || s.ends_with("_size") {
                    Some(Ty::UInt64)
                } else {
                    None
                }
            }
            ExprKind::BoolLit(_) => Some(Ty::Bool),
            ExprKind::Nil => Some(Ty::Option(Box::new(Ty::Unknown))),
            ExprKind::Ident(name) => {
                if let Some(t) = var_types.get(name) {
                    return Some(t.clone());
                }
                if name == "None" {
                    return Some(Ty::Option(Box::new(Ty::Unknown)));
                }
                if name == "Unit" {
                    return Some(Ty::Unit);
                }
                if let Some((cty, _)) = self.consts.get(name) {
                    return self.resolve_type_expr_to_ty(cty);
                }
                None
            }
            ExprKind::FieldRef(field) => {
                if let Some(Ty::Struct { name, .. }) = var_types.get("self").map(|t| t.base_ty()) {
                    if let Some(st) = self.structs.get(name) {
                        if let Some(fd) = st.fields.iter().find(|f| f.name == *field) {
                            return self.resolve_type_expr_to_ty(&fd.ty);
                        }
                    }
                }
                None
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if matches!(&base.kind, ExprKind::Ident(b) if b == "gpu")
                    && !var_types.contains_key("gpu")
                    && matches!(
                        field.as_str(),
                        "id" | "global_id"
                            | "global_id_x"
                            | "global_id_y"
                            | "global_id_z"
                            | "block_id"
                            | "block_id_x"
                            | "block_id_y"
                            | "block_id_z"
                            | "thread_id"
                            | "thread_id_x"
                            | "thread_id_y"
                            | "thread_id_z"
                            | "block_dim"
                            | "block_dim_x"
                            | "block_dim_y"
                            | "block_dim_z"
                            | "grid_dim"
                            | "grid_dim_x"
                            | "grid_dim_y"
                            | "grid_dim_z"
                            | "subgroup_size"
                            | "lane_id"
                    )
                {
                    return Some(Ty::Int64);
                }
                if let Some((_, _, (cty, _))) =
                    self.resolve_module_const(base, field, None, Some(var_types))
                {
                    return self.resolve_type_expr_to_ty(cty);
                }
                if field == "from_bits" {
                    if let ExprKind::Ident(b) = &base.kind {
                        match b.as_str() {
                            "Float32" | "F32" => return Some(Ty::Float32),
                            "Float64" | "F64" | "Float" => return Some(Ty::Float64),
                            "Float16" | "F16" => return Some(Ty::Float16),
                            "BFloat16" | "BF16" => return Some(Ty::BFloat16),
                            _ => {}
                        }
                    }
                }
                if field == "to_bits" {
                    if let Some(bty) = self.infer_expr_ty(base, var_types) {
                        match bty.base_ty() {
                            Ty::Float32 => return Some(Ty::UInt32),
                            Ty::Float64 => return Some(Ty::UInt64),
                            Ty::Float16 | Ty::BFloat16 => return Some(Ty::UInt16),
                            Ty::Float8E4M3 | Ty::Float8E5M2 | Ty::Float4E2M1 => {
                                return Some(Ty::UInt8);
                            }
                            _ => {}
                        }
                    }
                }
                match field.as_str() {
                    "to_u128" => return Some(Ty::UInt128),
                    "to_i128" => return Some(Ty::Int128),
                    "to_u64" | "to_u64_exact" | "to_usize" | "to_size" | "size" | "len" => {
                        return Some(Ty::UInt64);
                    }
                    "to_u32" => return Some(Ty::UInt32),
                    "to_u16" => return Some(Ty::UInt16),
                    "to_u8" => return Some(Ty::UInt8),
                    "to_i64" | "to_i64_exact" | "to_int" => return Some(Ty::Int64),
                    "to_i32" => return Some(Ty::Int32),
                    "to_i16" => return Some(Ty::Int16),
                    "to_i8" => return Some(Ty::Int8),
                    "view" => return self.infer_expr_ty(base, var_types),
                    _ => {}
                }
                if let Some(bty) = self.infer_expr_ty(base, var_types) {
                    if let Ty::Struct { name, .. } = bty.base_ty() {
                        if let Some(st) = self.structs.get(name) {
                            if let Some(fd) = st.fields.iter().find(|f| f.name == *field) {
                                return self.resolve_type_expr_to_ty(&fd.ty);
                            }
                        }
                    }
                    if let Some(owner) = ty_owner_name(&bty) {
                        if let Some(sig) = self
                            .checked
                            .methods
                            .get(&(owner, field.clone()))
                        {
                            return Some(sig.ret.clone());
                        }
                    }
                }
                None
            }
            ExprKind::Unary {
                op: UnaryOp::Neg | UnaryOp::Take | UnaryOp::Mut,
                expr: inner,
            } => self.infer_expr_ty(inner, var_types),
            ExprKind::Unary { op: UnaryOp::Not, .. } => Some(Ty::Bool),
            ExprKind::Binary { op, left, right } => match op {
                BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::Div
                | BinOp::Rem
                | BinOp::BitAnd
                | BinOp::BitOr
                | BinOp::BitXor
                | BinOp::Shl
                | BinOp::Shr => self
                    .infer_expr_ty(left, var_types)
                    .or_else(|| self.infer_expr_ty(right, var_types)),
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or
                | BinOp::Implies
                | BinOp::In => Some(Ty::Bool),
                BinOp::Coalesce => self.infer_expr_ty(right, var_types),
            },
            ExprKind::Index { base, .. } => {
                if let Some(bty) = self.infer_expr_ty(base, var_types) {
                    match bty.base_ty() {
                        Ty::Array(elem) | Ty::FixedArray(elem, _) | Ty::GpuSlice(elem) => {
                            return Some((**elem).clone())
                        }
                        Ty::Bytes | Ty::Str | Ty::String => return Some(Ty::UInt8),
                        _ => {}
                    }
                }
                None
            }
            ExprKind::Path { base, member } => {
                if let ExprKind::Ident(en) = &base.kind {
                    if !self.enums.contains_key(en) {
                        if matches!(member.as_str(), "MIN" | "MAX") {
                            match en.as_str() {
                                "Int128" | "I128" => return Some(Ty::Int128),
                                "UInt128" | "U128" => return Some(Ty::UInt128),
                                "Int64" | "I64" | "Int" | "ISize" => return Some(Ty::Int64),
                                "UInt64" | "U64" | "UInt" | "Size" | "USize" => {
                                    return Some(Ty::UInt64)
                                }
                                "Int32" | "I32" => return Some(Ty::Int32),
                                "UInt32" | "U32" => return Some(Ty::UInt32),
                                "Int16" | "I16" => return Some(Ty::Int16),
                                "UInt16" | "U16" => return Some(Ty::UInt16),
                                "Int8" | "I8" => return Some(Ty::Int8),
                                "UInt8" | "U8" | "Byte" => return Some(Ty::UInt8),
                                "Float64" | "F64" | "Float" => return Some(Ty::Float64),
                                "Float32" | "F32" => return Some(Ty::Float32),
                                _ => {}
                            }
                        } else if matches!(
                            member.as_str(),
                            "INFINITY" | "NEG_INFINITY" | "NAN" | "EPSILON"
                        ) {
                            match en.as_str() {
                                "Float64" | "F64" | "Float" => return Some(Ty::Float64),
                                "Float32" | "F32" => return Some(Ty::Float32),
                                _ => {}
                            }
                        }
                    }
                    if self.enums.contains_key(en) {
                        return Some(Ty::Enum(en.clone()));
                    }
                }
                None
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::Ident(name) = &callee.kind {
                    if name == "Some" {
                        let inner = args
                            .first()
                            .and_then(|a| self.infer_expr_ty(&a.value, var_types))
                            .unwrap_or(Ty::Unknown);
                        return Some(Ty::Option(Box::new(inner)));
                    }
                    if name == "Ok" || name == "Err" {
                        return Some(Ty::Result(Box::new(Ty::Unknown), Box::new(Ty::Unknown)));
                    }
                    if self.structs.contains_key(name) {
                        return Some(Ty::Struct {
                            name: name.clone(),
                            is_view: false,
                        });
                    }
                }
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "new" {
                        if let ExprKind::Ident(st) = &base.kind {
                            if self.structs.contains_key(st) {
                                return Some(Ty::Struct {
                                    name: st.clone(),
                                    is_view: false,
                                });
                            }
                        }
                    }
                    if let Some(owner) = self
                        .infer_expr_ty(base, var_types)
                        .and_then(|t| ty_owner_name(&t))
                    {
                        if let Some(sig) = self
                            .checked
                            .methods
                            .get(&(owner, field.clone()))
                        {
                            return Some(sig.ret.clone());
                        }
                    }
                }
                if let Some((cname, _)) =
                    self.resolve_verified_callee(callee, None, &HashMap::new(), var_types)
                {
                    if let Some(sig) = self.checked.functions.get(&cname) {
                        return Some(sig.ret.clone());
                    }
                    if let Some((st, meth)) = cname.split_once('.') {
                        if let Some(sig) = self
                            .checked
                            .methods
                            .get(&(st.to_string(), meth.to_string()))
                        {
                            return Some(sig.ret.clone());
                        }
                    }
                }
                if let ExprKind::Ident(name) = &callee.kind {
                    if let Some(sig) = self.checked.functions.get(name) {
                        return Some(sig.ret.clone());
                    }
                }
                None
            }
            ExprKind::StructUpdate { base, .. } => self.infer_expr_ty(base, var_types),
            ExprKind::OrControl { expr, fallback } => {
                if let Some(t) = self.infer_expr_ty(expr, var_types) {
                    match t.base_ty() {
                        Ty::Option(inner) => return Some((**inner).clone()),
                        Ty::Result(ok, _) => return Some((**ok).clone()),
                        _ => {}
                    }
                }
                match fallback {
                    OrFallback::Expr(e) => self.infer_expr_ty(e, var_types),
                    OrFallback::Block(stmts) => self.infer_block_ty(stmts, var_types),
                    _ => None,
                }
            }
            ExprKind::If {
                then_branch,
                else_branch,
                ..
            } => self
                .infer_block_ty(then_branch, var_types)
                .or_else(|| else_branch.as_deref().and_then(|eb| self.infer_block_ty(eb, var_types))),
            ExprKind::Match { arms, .. } => arms
                .iter()
                .find_map(|arm| self.infer_block_ty(&arm.body, var_types)),
            _ => None,
        }
    }

    pub(super) fn infer_block_ty(&self, stmts: &[Stmt], var_types: &HashMap<String, Ty>) -> Option<Ty> {
        match stmts.last()?.kind {
            StmtKind::Expr(ref e) => self.infer_expr_ty(e, var_types),
            StmtKind::Return {
                value: Some(ref e), ..
            } => self.infer_expr_ty(e, var_types),
            _ => None,
        }
    }
}
