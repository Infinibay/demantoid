use std::collections::{HashMap, HashSet};

use demantoid_ast::*;

use crate::{Checker, FnSig, StructInfo, TraitInfo, Ty};

impl Checker {
    pub(crate) fn collect_type_names(&mut self, items: &[Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => self.collect_type_names(&m.items),
                ItemKind::Struct(st) => {
                    self.structs.insert(
                        st.name.clone(),
                        StructInfo {
                            name: st.name.clone(),
                            is_view: st.is_view,
                            is_linear: st.is_linear,
                            is_packed: item.attrs.iter().any(|a| {
                                a.name == "repr" && a.args.iter().any(|arg| arg == "packed")
                            }),
                            fields: Vec::new(),
                            field_map: HashMap::new(),
                        },
                    );
                }
                ItemKind::Enum(en) => {
                    let variants = en.variants.iter().map(|v| v.name.clone()).collect();
                    self.enums.insert(en.name.clone(), variants);
                }
                ItemKind::Trait(tr) => {
                    let generics: Vec<String> = tr
                        .generics
                        .iter()
                        .filter_map(|g| match g {
                            GenericParam::Type { name, .. } => Some(name.clone()),
                            GenericParam::Const { .. } => None,
                        })
                        .collect();
                    let mut req = Vec::new();
                    let mut all = HashSet::new();
                    let mut default_methods = Vec::new();
                    for m in &tr.methods {
                        all.insert(m.name.clone());
                        if m.body.is_none() {
                            req.push(m.name.clone());
                        } else {
                            default_methods.push(m.clone());
                        }
                    }
                    self.traits.insert(
                        tr.name.clone(),
                        TraitInfo {
                            name: tr.name.clone(),
                            generics,
                            required_methods: req,
                            all_methods: all,
                            default_methods,
                            method_decls: tr.methods.clone(),
                            method_sigs: HashMap::new(),
                        },
                    );
                }
                _ => {}
            }
        }
    }

    pub(crate) fn collect_definitions_in(&mut self, items: &[Item], mod_name: Option<&str>, is_imported: bool) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => {
                    self.loaded_modules.insert(m.name.clone());
                    let next_mod = Some(m.name.as_str());
                    self.collect_definitions_in(&m.items, next_mod, is_imported);
                }
                ItemKind::TypeAlias(ta) => {
                    let base = self.resolve_type(&ta.target);
                    let ty = if ta.refinement.is_some() {
                        Ty::Refined {
                            name: ta.name.clone(),
                            base: Box::new(base),
                        }
                    } else {
                        base
                    };
                    self.type_aliases.insert(ta.name.clone(), ty);
                }
                ItemKind::Struct(st) => {
                    if !st.generics.is_empty() {
                        self.struct_generics
                            .insert(st.name.clone(), st.generics.clone());
                    }
                    let prev_tp = self.push_generic_params(&st.generics);
                    let mut fields = Vec::new();
                    let mut field_map = HashMap::new();
                    for f in &st.fields {
                        let ty = self.resolve_type(&f.ty);
                        fields.push((f.name.clone(), ty.clone(), f.span));
                        field_map.insert(f.name.clone(), ty);
                    }
                    self.restore_generic_params(prev_tp);
                    let is_packed = item
                        .attrs
                        .iter()
                        .any(|a| a.name == "repr" && a.args.iter().any(|arg| arg == "packed"));
                    self.structs.insert(
                        st.name.clone(),
                        StructInfo {
                            name: st.name.clone(),
                            is_view: st.is_view,
                            is_linear: st.is_linear,
                            is_packed,
                            fields,
                            field_map,
                        },
                    );
                }
                ItemKind::Enum(en) => {
                    let prev_tp = self.push_generic_params(&en.generics);
                    for v in &en.variants {
                        let ftys: Vec<Ty> = v.fields.iter().map(|t| self.resolve_type(t)).collect();
                        self.enum_variants
                            .insert((en.name.clone(), v.name.clone()), ftys);
                    }
                    self.restore_generic_params(prev_tp);
                }
                ItemKind::Const(c) => {
                    let ty = self.resolve_type(&c.ty);
                    if let Some(m) = mod_name {
                        if !is_imported || c.is_pub {
                            self.module_pub_consts
                                .insert((m.to_string(), c.name.clone()), ty.clone());
                        }
                    }
                    if !is_imported || c.is_pub {
                        self.consts.insert(c.name.clone(), ty);
                    }
                }
                ItemKind::Static(s) => {
                    let ty = self.resolve_type(&s.ty);
                    if !is_imported || s.is_pub {
                        self.statics.insert(s.name.clone(), (ty, s.is_mut));
                    }
                }
                ItemKind::Fn(f) => {
                    let prev_tp = self.push_generic_params(&f.generics);
                    let sig = self.fn_to_sig(f);
                    self.restore_generic_params(prev_tp);
                    let mut all_names = vec![f.name.clone()];
                    for attr in item.attrs.iter().chain(f.attrs.iter()) {
                        if attr.name == "alias" {
                            all_names.extend(attr.args.iter().cloned());
                        }
                    }
                    for name in all_names {
                        if let Some(m) = mod_name {
                            if !is_imported || f.modifiers.is_pub {
                                self.module_pub_fns
                                    .insert((m.to_string(), name.clone()), sig.clone());
                                if !f.generics.is_empty() {
                                    self.module_fn_generics
                                        .insert((m.to_string(), name.clone()), f.generics.clone());
                                }
                            }
                        }
                        if !is_imported || f.modifiers.is_pub {
                            self.functions.insert(name.clone(), sig.clone());
                            if !f.generics.is_empty() {
                                self.fn_generics.insert(name, f.generics.clone());
                            }
                        }
                    }
                }
                ItemKind::Impl(im) => {
                    let prev_tp = self.push_generic_params(&im.generics);
                    self.active_type_params.insert("Self".to_string());
                    let target_name = Self::canonical_builtin_type_name(&self.type_name(&im.target_ty));
                    let target_ty = self.resolve_type(&im.target_ty);
                    let mut self_subst = HashMap::new();
                    self_subst.insert("Self".to_string(), target_ty.clone());

                    let trait_info_and_args = if let Some(tr_ty) = &im.trait_ty {
                        let tr_name = self.type_name(tr_ty);
                        self.trait_impls
                            .entry(target_name.clone())
                            .or_default()
                            .insert(tr_name.clone());
                        let tr_args: Vec<Ty> = match &tr_ty.kind {
                            TypeKind::Named { args, .. } => args
                                .iter()
                                .filter_map(|a| match a {
                                    TypeArg::Type(t) => Some(self.resolve_type(t)),
                                    TypeArg::ConstExpr(_) => None,
                                })
                                .collect(),
                            _ => Vec::new(),
                        };
                        self.trait_impl_args
                            .insert((target_name.clone(), tr_name.clone()), tr_args.clone());
                        Some((tr_name, tr_args))
                    } else {
                        None
                    };

                    for m in &im.methods {
                        let m_prev = self.push_generic_params(&m.generics);
                        let mut sig = self.fn_to_sig(m);
                        self.restore_generic_params(m_prev);
                        for (_, _, pty) in &mut sig.params {
                            *pty = pty.subst(&self_subst);
                        }
                        sig.ret = sig.ret.subst(&self_subst);
                        let mut m_names = vec![m.name.clone()];
                        for attr in &m.attrs {
                            if attr.name == "alias" {
                                m_names.extend(attr.args.iter().cloned());
                            }
                        }
                        let has_mut_uses = m.params.iter().any(|p| match p {
                            Param::Uses { items, .. } => items.iter().any(|u| u.is_mut),
                            _ => false,
                        });
                        let is_mutating_self = m.name.ends_with('!')
                            || has_mut_uses
                            || m.body.as_ref().is_some_and(Self::body_mutates_self);
                        for mn in m_names {
                            self.methods
                                .insert((target_name.clone(), mn.clone()), sig.clone());
                            if is_mutating_self {
                                self.mutating_methods
                                    .insert((target_name.clone(), mn.clone()));
                            }
                            if !m.generics.is_empty() {
                                self.method_generics
                                    .insert((target_name.clone(), mn), m.generics.clone());
                            }
                        }
                    }

                    // Inherit non-overridden default methods from implemented trait
                    if im.via.is_none() {
                        if let Some((tr_name, tr_args)) = trait_info_and_args {
                            if let Some(tr_info) = self.traits.get(&tr_name).cloned() {
                                let mut subst_map = HashMap::new();
                                subst_map.insert("Self".to_string(), target_ty.clone());
                                for (gname, arg_ty) in tr_info.generics.iter().zip(tr_args.iter()) {
                                    subst_map.insert(gname.clone(), arg_ty.clone());
                                }
                                for dm in &tr_info.default_methods {
                                    if !self
                                        .methods
                                        .contains_key(&(target_name.clone(), dm.name.clone()))
                                    {
                                        let dm_prev = (
                                            self.active_type_params.clone(),
                                            self.active_type_param_bounds.clone(),
                                        );
                                        for g in &tr_info.generics {
                                            self.active_type_params.insert(g.clone());
                                        }
                                        self.active_type_params.insert("Self".to_string());
                                        let _ = self.push_generic_params(&dm.generics);
                                        let mut sig = self.fn_to_sig(dm);
                                        self.restore_generic_params(dm_prev);
                                        for (_, _, pty) in &mut sig.params {
                                            *pty = pty.subst(&subst_map);
                                        }
                                        sig.ret = sig.ret.subst(&subst_map);
                                        self.methods
                                            .insert((target_name.clone(), dm.name.clone()), sig);
                                    }
                                }
                            }
                        }
                    }

                    self.restore_generic_params(prev_tp);
                    for d in &im.delegates {
                        for mname in &d.methods {
                            self.methods.insert(
                                (target_name.clone(), mname.clone()),
                                FnSig {
                                    name: mname.clone(),
                                    params: Vec::new(),
                                    param_defaults: Vec::new(),
                                    ffi_param_ownership: Vec::new(),
                                    ret: Ty::Unknown,
                                    is_verified: false,
                                    is_total: false,
                                    is_view: false,
                                    is_async: false,
                                    is_trusted: false,
                                    requires_caller_trusted: false,
                                    is_extern: false,
                                    is_safe_extern: false,
                                    extern_sandbox: ExternSandbox::None,
                                    is_delegate_stub: true,
                                },
                            );
                        }
                    }
                }
                ItemKind::Extend(ex) => {
                    let target_name = Self::canonical_builtin_type_name(&self.type_name(&ex.target_ty));
                    for m in &ex.methods {
                        let sig = self.fn_to_sig(m);
                        self.methods
                            .insert((target_name.clone(), m.name.clone()), sig.clone());
                        for attr in &m.attrs {
                            if attr.name == "alias" {
                                for alias in &attr.args {
                                    self.methods
                                        .insert((target_name.clone(), alias.clone()), sig.clone());
                                }
                            }
                        }
                    }
                }
                ItemKind::Trait(tr) => {
                    let prev_tp = self.push_generic_params(&tr.generics);
                    let mut sigs = HashMap::new();
                    for m in &tr.methods {
                        sigs.insert(m.name.clone(), self.fn_to_sig(m));
                    }
                    self.restore_generic_params(prev_tp);
                    if let Some(tinfo) = self.traits.get_mut(&tr.name) {
                        tinfo.method_sigs = sigs;
                    }
                }
                ItemKind::ExternSpec(es) => {
                    self.extern_libs.insert(es.lib_name.clone());
                    for m in &es.methods {
                        let mut sig = self.fn_to_sig(m);
                        sig.is_extern = true;
                        sig.is_safe_extern = m.modifiers.is_safe;
                        sig.extern_sandbox = es.sandbox;
                        if m.modifiers.is_safe {
                            let has_raw_ptr = sig
                                .params
                                .iter()
                                .any(|(_, _, t)| Self::ty_contains_raw_ffi_ptr(t))
                                || Self::ty_contains_raw_ffi_ptr(&sig.ret);
                            if has_raw_ptr {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "`safe def {}` in `extern_spec(\"{}\")` cannot accept or return `RawPtr` or `CStr`",
                                            m.name, es.lib_name
                                        ),
                                        m.span,
                                    )
                                    .with_code("F0003")
                                    .with_label("pointer types are forbidden in `safe def`")
                                    .with_help(
                                        "declare this binding as `def` (requiring `trusted(...)` at call sites) or remove `RawPtr`/`CStr` from its signature",
                                    ),
                                );
                            }
                        }
                        self.methods
                            .insert((es.lib_name.clone(), m.name.clone()), sig);
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) fn push_generic_params(
        &mut self,
        generics: &[GenericParam],
    ) -> (HashSet<String>, HashMap<String, HashSet<String>>) {
        let prev = (
            self.active_type_params.clone(),
            self.active_type_param_bounds.clone(),
        );
        for g in generics {
            match g {
                GenericParam::Type { name, bounds, .. } => {
                    self.active_type_params.insert(name.clone());
                    let mut bnames = Vec::new();
                    for bound in bounds {
                        match &bound.kind {
                            TypeKind::Sum(parts) => {
                                for p in parts {
                                    let bn = self.type_name(p);
                                    if !bn.is_empty() {
                                        bnames.push(bn);
                                    }
                                }
                            }
                            _ => {
                                let bn = self.type_name(bound);
                                if !bn.is_empty() {
                                    bnames.push(bn);
                                }
                            }
                        }
                    }
                    let entry = self
                        .active_type_param_bounds
                        .entry(name.clone())
                        .or_default();
                    for bn in bnames {
                        entry.insert(bn);
                    }
                }
                GenericParam::Const { name, .. } => {
                    self.active_type_params.insert(name.clone());
                }
            }
        }
        prev
    }

    pub(crate) fn restore_generic_params(
        &mut self,
        prev: (HashSet<String>, HashMap<String, HashSet<String>>),
    ) {
        self.active_type_params = prev.0;
        self.active_type_param_bounds = prev.1;
    }

    pub(crate) fn ty_contains_raw_ffi_ptr(ty: &Ty) -> bool {
        match ty {
            Ty::RawPtr | Ty::CStr => true,
            Ty::Option(inner)
            | Ty::Array(inner)
            | Ty::FixedArray(inner, _)
            | Ty::Pool(inner)
            | Ty::PoolCursor(inner)
            | Ty::Shared(inner)
            | Ty::Box(inner)
            | Ty::Handle(inner)
            | Ty::GpuSlice(inner) => Self::ty_contains_raw_ffi_ptr(inner),
            Ty::Result(ok, err) | Ty::Map(ok, err) => {
                Self::ty_contains_raw_ffi_ptr(ok) || Self::ty_contains_raw_ffi_ptr(err)
            }
            Ty::Tuple(elems) => elems.iter().any(Self::ty_contains_raw_ffi_ptr),
            Ty::Refined { base, .. } => Self::ty_contains_raw_ffi_ptr(base),
            _ => false,
        }
    }

    pub(crate) fn body_mutates_self(body: &FnBody) -> bool {
        match body {
            FnBody::Block(stmts) => Self::stmts_mutate_self(stmts),
            FnBody::Expr(expr) => Self::expr_mutates_self(expr),
        }
    }

    fn stmts_mutate_self(stmts: &[Stmt]) -> bool {
        stmts.iter().any(Self::stmt_mutates_self)
    }

    fn stmt_mutates_self(stmt: &Stmt) -> bool {
        match &stmt.kind {
            StmtKind::Assign { target, value, .. } => {
                let target_writes_self = match target {
                    AssignTarget::Expr(lhs) => Self::extract_root_field_ref(lhs).is_some(),
                    AssignTarget::Multi(ts) => {
                        ts.iter().any(|lhs| Self::extract_root_field_ref(lhs).is_some())
                    }
                    AssignTarget::StructFields(_) | AssignTarget::Tuple(_) => false,
                };
                target_writes_self || Self::expr_mutates_self(value)
            }
            StmtKind::TypedLet { value, .. } | StmtKind::Expr(value) => {
                Self::expr_mutates_self(value)
            }
            StmtKind::Return { value, .. } => value.as_ref().is_some_and(Self::expr_mutates_self),
            StmtKind::While { cond, body, .. } => {
                Self::expr_mutates_self(cond) || Self::stmts_mutate_self(body)
            }
            StmtKind::For { iter, body, .. } => {
                Self::expr_mutates_self(iter) || Self::stmts_mutate_self(body)
            }
            StmtKind::Defer(body) => Self::stmts_mutate_self(body),
            _ => false,
        }
    }

    fn expr_mutates_self(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                let callee_mut = match &callee.kind {
                    ExprKind::FieldAccess { base, field, .. } => {
                        (field.ends_with('!') && Self::extract_root_field_ref(base).is_some())
                            || Self::expr_mutates_self(base)
                    }
                    ExprKind::Ident(name) if name.ends_with('!') => true,
                    _ => Self::expr_mutates_self(callee),
                };
                let args_mut = args.iter().any(|a| {
                    matches!(
                        &a.value.kind,
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            expr: inner
                        } if Self::extract_root_field_ref(inner).is_some()
                    ) || Self::expr_mutates_self(&a.value)
                });
                let blk_mut = block
                    .as_ref()
                    .is_some_and(|b| Self::stmts_mutate_self(&b.body));
                callee_mut || args_mut || blk_mut
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let cond_mut = match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        Self::expr_mutates_self(e)
                    }
                };
                cond_mut
                    || Self::stmts_mutate_self(then_branch)
                    || elsifs.iter().any(|(c, b)| {
                        let cm = match c {
                            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                                Self::expr_mutates_self(e)
                            }
                        };
                        cm || Self::stmts_mutate_self(b)
                    })
                    || else_branch
                        .as_ref()
                        .is_some_and(|b| Self::stmts_mutate_self(b))
            }
            ExprKind::Match { scrutinee, arms } => {
                Self::expr_mutates_self(scrutinee)
                    || arms.iter().any(|a| Self::stmts_mutate_self(&a.body))
            }
            ExprKind::Binary { left, right, .. } => {
                Self::expr_mutates_self(left) || Self::expr_mutates_self(right)
            }
            ExprKind::Unary { expr: inner, .. } => Self::expr_mutates_self(inner),
            ExprKind::FieldAccess { base, field, .. } => {
                (field.ends_with('!') && Self::extract_root_field_ref(base).is_some())
                    || Self::expr_mutates_self(base)
            }
            _ => false,
        }
    }

    pub(crate) fn fn_to_sig(&self, f: &FnDecl) -> FnSig {
        let mut params = Vec::new();
        let mut param_defaults = Vec::new();
        let mut ffi_param_ownership = Vec::new();
        for p in &f.params {
            if let Param::Regular {
                mode,
                ffi_ownership,
                name,
                ty,
                default,
                ..
            } = p
            {
                params.push((*mode, name.clone(), self.resolve_type(ty)));
                param_defaults.push(default.clone());
                ffi_param_ownership.push(ffi_ownership.clone());
            }
        }
        let ret = f
            .ret
            .as_ref()
            .map(|r| self.resolve_type(&r.ty))
            .unwrap_or(Ty::Unit);
        FnSig {
            name: f.name.clone(),
            params,
            param_defaults,
            ffi_param_ownership,
            ret,
            is_verified: f.modifiers.is_verified,
            is_total: f.modifiers.is_total,
            is_view: f.modifiers.is_view,
            is_async: f.modifiers.is_async,
            is_trusted: f.modifiers.trusted_reason.is_some(),
            requires_caller_trusted: f.modifiers.trusted_reason.as_deref() == Some(""),
            is_extern: false,
            is_safe_extern: false,
            extern_sandbox: ExternSandbox::None,
            is_delegate_stub: false,
        }
    }

    pub(crate) fn canonical_builtin_type_name(name: &str) -> String {
        match name {
            "StrView" => "Str".to_string(),
            other => other.to_string(),
        }
    }

    pub(crate) fn type_name(&self, ty: &TypeExpr) -> String {
        match &ty.kind {
            TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
            TypeKind::Any(inner)
            | TypeKind::Mut(inner)
            | TypeKind::Optional(inner)
            | TypeKind::Indirect(inner) => self.type_name(inner),
            _ => String::new(),
        }
    }

    pub fn resolve_type(&self, ty: &TypeExpr) -> Ty {
        match &ty.kind {
            TypeKind::Named { path, args } => {
                let name = path.last().map(|s| s.as_str()).unwrap_or("");
                match name {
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
                    "GpuSlice" | "DeviceSlice" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Float32);
                        Ty::GpuSlice(Box::new(inner))
                    }
                    "u8x16" => Ty::SimdVec(Box::new(Ty::UInt8), 16),
                    "u8x32" => Ty::SimdVec(Box::new(Ty::UInt8), 32),
                    "i8x16" => Ty::SimdVec(Box::new(Ty::Int8), 16),
                    "i8x32" => Ty::SimdVec(Box::new(Ty::Int8), 32),
                    "i32x4" => Ty::SimdVec(Box::new(Ty::Int32), 4),
                    "i32x8" => Ty::SimdVec(Box::new(Ty::Int32), 8),
                    "u32x4" => Ty::SimdVec(Box::new(Ty::UInt32), 4),
                    "u32x8" => Ty::SimdVec(Box::new(Ty::UInt32), 8),
                    "i64x2" => Ty::SimdVec(Box::new(Ty::Int64), 2),
                    "i64x4" => Ty::SimdVec(Box::new(Ty::Int64), 4),
                    "u64x2" => Ty::SimdVec(Box::new(Ty::UInt64), 2),
                    "u64x4" => Ty::SimdVec(Box::new(Ty::UInt64), 4),
                    "f16x8" => Ty::SimdVec(Box::new(Ty::Float16), 8),
                    "bf16x8" => Ty::SimdVec(Box::new(Ty::BFloat16), 8),
                    "f32x4" => Ty::SimdVec(Box::new(Ty::Float32), 4),
                    "f32x8" => Ty::SimdVec(Box::new(Ty::Float32), 8),
                    "f64x2" => Ty::SimdVec(Box::new(Ty::Float64), 2),
                    "f64x4" => Ty::SimdVec(Box::new(Ty::Float64), 4),
                    "Vec" if !self.structs.contains_key("Vec") && args.len() == 2 => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::UInt8);
                        let len = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::ConstExpr(Expr {
                                    kind: ExprKind::IntLit(s),
                                    ..
                                }) => Self::parse_usize_lit(s),
                                _ => None,
                            })
                            .unwrap_or(16);
                        Ty::SimdVec(Box::new(inner), len)
                    }
                    "Bool" => Ty::Bool,
                    "Char" => Ty::Char,
                    "Unit" | "Void" => Ty::Unit,
                    "Never" => Ty::Never,
                    "String" => Ty::String,
                    "StrView" => Ty::Str,
                    "Bytes" => Ty::Bytes,
                    "Path" => Ty::Path,
                    "CStr" => Ty::CStr,
                    "RawPtr" | "Ptr" => Ty::RawPtr,
                    "Region" | "Arena" => Ty::Region,
                    "Slice" => Ty::Bytes,
                    "Array" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Array(Box::new(inner))
                    }
                    "FixedArray" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        let len = args.get(1).and_then(|a| match a {
                            TypeArg::ConstExpr(Expr {
                                kind: ExprKind::IntLit(s),
                                ..
                            }) => Self::parse_usize_lit(s),
                            _ => None,
                        });
                        Ty::FixedArray(Box::new(inner), len)
                    }
                    "Map" => {
                        let k = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        let v = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Map(Box::new(k), Box::new(v))
                    }
                    "Pool" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Pool(Box::new(inner))
                    }
                    "PoolCursor" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::PoolCursor(Box::new(inner))
                    }
                    "Shared" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Shared(Box::new(inner))
                    }
                    "Box" if !self.structs.contains_key("Box") => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Box(Box::new(inner))
                    }
                    "Handle" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Handle(Box::new(inner))
                    }
                    "Option" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Option(Box::new(inner))
                    }
                    "Result" => {
                        let ok = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        let err = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Result(Box::new(ok), Box::new(err))
                    }
                    _ => {
                        if self.active_type_params.contains(name) {
                            Ty::TypeParam(name.to_string())
                        } else if let Some(alias) = self.type_aliases.get(name) {
                            alias.clone()
                        } else if let Some(st) = self.structs.get(name) {
                            Ty::Struct {
                                name: st.name.clone(),
                                is_view: st.is_view,
                            }
                        } else if self.enums.contains_key(name) {
                            Ty::Enum(name.to_string())
                        } else if self.traits.contains_key(name) {
                            Ty::Trait(name.to_string())
                        } else if name.len() == 1
                            && name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                        {
                            Ty::TypeParam(name.to_string())
                        } else {
                            Ty::Unknown
                        }
                    }
                }
            }
            TypeKind::Tuple(elems) => {
                Ty::Tuple(elems.iter().map(|t| self.resolve_type(t)).collect())
            }
            TypeKind::Optional(inner) => Ty::Option(Box::new(self.resolve_type(inner))),
            TypeKind::Indirect(inner) => Ty::Box(Box::new(self.resolve_type(inner))),
            TypeKind::Any(inner) => Ty::AnyTrait(self.type_name(inner)),
            TypeKind::Mut(inner) => self.resolve_type(inner),
            TypeKind::Sum(parts) => Ty::Trait(
                parts
                    .iter()
                    .map(|p| self.type_name(p))
                    .collect::<Vec<_>>()
                    .join("+"),
            ),
            TypeKind::Fn { params, ret } => Ty::Fn {
                params: params.iter().map(|t| self.resolve_type(t)).collect(),
                ret: Box::new(self.resolve_type(ret)),
            },
        }
    }
}
