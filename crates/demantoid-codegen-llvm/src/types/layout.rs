use std::collections::{HashMap, HashSet};

use demantoid_ast::*;

use crate::*;

impl LlvmCodegen {
    pub(crate) fn register_nested_result_types(&mut self, ty: &CgTy) {
        match ty {
            CgTy::Result(ok, err) => {
                let key = format!("{}__{}", ok.mangle(), err.mangle());
                self.result_types
                    .entry(key)
                    .or_insert_with(|| (ok.as_ref().clone(), err.as_ref().clone()));
                self.register_nested_result_types(ok);
                self.register_nested_result_types(err);
            }
            CgTy::Option(inner)
            | CgTy::DmArray(inner)
            | CgTy::DmPool(inner)
            | CgTy::PoolCursor(inner)
            | CgTy::DmShared(inner)
            | CgTy::Box(inner)
            | CgTy::DmHandle(inner)
            | CgTy::FixedArray(inner, _)
            | CgTy::GpuSlice(inner)
            | CgTy::TaskHandle(inner)
            | CgTy::Expectation(inner) => self.register_nested_result_types(inner),
            CgTy::Tuple(elems) => {
                for e in elems {
                    self.register_nested_result_types(e);
                }
            }
            CgTy::Fn { params, ret } => {
                for p in params {
                    self.register_nested_result_types(p);
                }
                self.register_nested_result_types(ret);
            }
            _ => {}
        }
    }

    pub(crate) fn compute_struct_layout(
        &self,
        fields: Vec<(String, CgTy)>,
        explicit_align: Option<usize>,
        repr_c: bool,
        packed: bool,
    ) -> StructLayout {
        let spec = self.opts.target_spec();
        let mut order: Vec<usize> = (0..fields.len()).collect();
        if !repr_c && !packed {
            order.sort_by_key(|&idx| {
                let t = &fields[idx].1;
                let a = t
                    .align_of(spec, &self.structs, &self.payload_enums)
                    .max(1);
                let s = t.slot_size(spec, &self.structs, &self.payload_enums);
                (std::cmp::Reverse(a), std::cmp::Reverse(s), idx)
            });
        }
        let mut offset = 0usize;
        let mut max_align = if packed { 1 } else { explicit_align.unwrap_or(1).max(1) };
        let mut llvm_fields = Vec::new();
        let mut llvm_field_indices = vec![0usize; fields.len()];
        let mut field_offsets = vec![0usize; fields.len()];
        let mut llvm_offset = 0usize;
        let mut max_llvm_align = 1usize;
        for &orig_idx in &order {
            let (_, t) = &fields[orig_idx];
            let s = t.slot_size(spec, &self.structs, &self.payload_enums);
            if packed {
                field_offsets[orig_idx] = offset;
                llvm_field_indices[orig_idx] = llvm_fields.len();
                llvm_fields.push(t.llvm_slot_name(self.opts.target));
                llvm_offset += s;
                offset += s;
            } else {
                let a = t
                    .align_of(spec, &self.structs, &self.payload_enums)
                    .max(1);
                let la = t
                    .llvm_align_of(spec, &self.structs, &self.payload_enums)
                    .max(1);
                offset = (offset + a - 1) & !(a - 1);
                field_offsets[orig_idx] = offset;
                let natural_off = (llvm_offset + la - 1) & !(la - 1);
                if natural_off < offset {
                    let pad = offset - llvm_offset;
                    llvm_fields.push(format!("[{pad} x i8]"));
                    llvm_offset += pad;
                } else {
                    llvm_offset = natural_off;
                }
                llvm_field_indices[orig_idx] = llvm_fields.len();
                llvm_fields.push(t.llvm_slot_name(self.opts.target));
                llvm_offset += s;
                offset += s;
                max_align = max_align.max(a);
                max_llvm_align = max_llvm_align.max(la);
            }
        }
        let size = if packed {
            offset.max(1)
        } else if offset == 0 {
            explicit_align.unwrap_or(1)
        } else {
            (offset + max_align - 1) & !(max_align - 1)
        };
        if llvm_fields.is_empty() {
            if size > 1 {
                llvm_fields.push(format!("[{size} x i8]"));
            } else {
                llvm_fields.push("i8".to_string());
            }
        } else if !packed {
            let natural_total = (llvm_offset + max_llvm_align - 1) & !(max_llvm_align - 1);
            if natural_total < size {
                let tail_pad = size - llvm_offset;
                llvm_fields.push(format!("[{tail_pad} x i8]"));
            }
        }
        StructLayout {
            fields,
            field_offsets,
            llvm_fields,
            llvm_field_indices,
            llvm_align: max_llvm_align,
            size,
            align: max_align,
            repr_c,
            packed,
            explicit_align,
        }
    }

    pub(crate) fn compute_enum_layout(
        &self,
        variant_defs: &[(String, i32, Vec<CgTy>)],
    ) -> EnumLayout {
        let num_variants = variant_defs.len();
        let tag_bytes = if num_variants <= 255 {
            1usize
        } else if num_variants <= 65535 {
            2usize
        } else {
            4usize
        };
        let mut variants = HashMap::with_capacity(num_variants);
        let mut max_end = tag_bytes;
        let mut max_align = tag_bytes;
        for (vname, tag, ftys) in variant_defs {
            if ftys.is_empty() {
                variants.insert(
                    vname.clone(),
                    EnumVariantLayout {
                        tag: *tag,
                        field_tys: Vec::new(),
                        payload_offset: tag_bytes,
                        field_offsets: Vec::new(),
                        end_offset: tag_bytes,
                    },
                );
                continue;
            }
            let spec = self.opts.target_spec();
            let mut variant_align = 1usize;
            for fty in ftys {
                let fa = fty
                    .align_of(spec, &self.structs, &self.payload_enums)
                    .max(1);
                variant_align = variant_align.max(fa);
            }
            let payload_offset = (tag_bytes + variant_align - 1) & !(variant_align - 1);
            let mut off = payload_offset;
            let mut field_offsets = Vec::with_capacity(ftys.len());
            for fty in ftys {
                let fa = fty
                    .align_of(spec, &self.structs, &self.payload_enums)
                    .max(1);
                let fs = fty.slot_size(spec, &self.structs, &self.payload_enums);
                off = (off + fa - 1) & !(fa - 1);
                field_offsets.push(off);
                off += fs;
            }
            let end_offset = off;
            max_end = max_end.max(end_offset);
            max_align = max_align.max(variant_align);
            variants.insert(
                vname.clone(),
                EnumVariantLayout {
                    tag: *tag,
                    field_tys: ftys.clone(),
                    payload_offset,
                    field_offsets,
                    end_offset,
                },
            );
        }
        let total_align = max_align.max(1);
        let total_size = ((max_end + total_align - 1) & !(total_align - 1)).max(total_align);
        let (unit_ty, unit_bytes, llvm_align) = if total_align >= 16 {
            ("i128", 16usize, 16usize)
        } else if total_align >= 8 && self.opts.target_spec().i64_align() >= 8 {
            ("i64", 8usize, 8usize)
        } else if total_align >= 4 {
            ("i32", 4usize, 4usize)
        } else if total_align >= 2 {
            ("i16", 2usize, 2usize)
        } else {
            ("i8", 1usize, 1usize)
        };
        let unit_count = (total_size / unit_bytes).max(1);
        EnumLayout {
            variants,
            tag_bytes,
            unit_ty,
            unit_bytes,
            unit_count,
            llvm_align,
            total_size,
            total_align,
        }
    }

    pub(crate) fn instantiate_struct(&mut self, base_name: &str, type_args: &[CgTy]) -> String {
        let suffix: Vec<String> = type_args.iter().map(|t| t.mangle()).collect();
        let mangled = format!("{base_name}__{}", suffix.join("_"));
        if self.structs.contains_key(&mangled) {
            return mangled;
        }
        let Some(st_decl) = self.generic_structs.get(base_name).cloned() else {
            return base_name.to_string();
        };
        let mut subst = HashMap::new();
        for (i, gp) in st_decl.generics.iter().enumerate() {
            if let GenericParam::Type { name, .. } = gp {
                if let Some(cty) = type_args.get(i) {
                    subst.insert(name.clone(), cty.clone());
                }
            }
        }
        // Insert placeholder first to avoid infinite recursion on self-referential types
        self.structs.insert(
            mangled.clone(),
            StructLayout {
                fields: Vec::new(),
                field_offsets: Vec::new(),
                llvm_fields: vec!["i8".to_string()],
                llvm_field_indices: Vec::new(),
                llvm_align: 1,
                size: 1,
                align: 1,
                repr_c: false,
                packed: false,
                explicit_align: None,
            },
        );
        self.struct_generics_origin
            .insert(mangled.clone(), (base_name.to_string(), subst.clone()));
        if self.generic_drop_impls.contains(base_name) {
            self.drop_impls.insert(mangled.clone());
        }
        let fields: Vec<(String, CgTy)> = st_decl
            .fields
            .iter()
            .map(|f| (f.name.clone(), self.lower_type(&f.ty, &subst)))
            .collect();
        let repr_c = self.generic_struct_repr_c.contains(base_name);
        let layout = self.compute_struct_layout(fields, None, repr_c, false);
        self.structs.insert(mangled.clone(), layout);
        mangled
    }

    pub(crate) fn instantiate_struct_from_type_args(
        &mut self,
        base_name: &str,
        type_args: &[TypeArg],
        subst: &HashMap<String, CgTy>,
    ) -> String {
        let concrete: Vec<CgTy> = type_args
            .iter()
            .filter_map(|a| match a {
                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                _ => None,
            })
            .collect();
        self.instantiate_struct(base_name, &concrete)
    }

    pub(crate) fn compute_trait_subst(
        &mut self,
        tr_decl: &TraitDecl,
        tr_ty: &TypeExpr,
        outer_subst: &HashMap<String, CgTy>,
    ) -> HashMap<String, CgTy> {
        let mut merged = outer_subst.clone();
        if let TypeKind::Named { args, .. } = &tr_ty.kind {
            for (gp, arg) in tr_decl.generics.iter().zip(args.iter()) {
                if let (GenericParam::Type { name, .. }, TypeArg::Type(t)) = (gp, arg) {
                    let cty = self.lower_type(t, outer_subst);
                    merged.insert(name.clone(), cty);
                }
            }
        }
        merged
    }

    pub(crate) fn canonical_builtin_target(name: &str) -> &str {
        match name {
            "Int" | "Int64" | "I64" => "Int64",
            "Int32" | "I32" => "Int32",
            "Int16" | "I16" => "Int16",
            "Int8" | "I8" => "Int8",
            "UInt" | "UInt64" | "U64" | "Size" | "USize" => "UInt64",
            "UInt32" | "U32" => "UInt32",
            "UInt16" | "U16" => "UInt16",
            "UInt8" | "U8" | "Byte" => "UInt8",
            "Float" | "Float64" | "F64" => "Float64",
            "Float32" | "F32" => "Float32",
            "Str" | "StrView" => "StrView",
            _ => name,
        }
    }

    pub(crate) fn fn_has_yield(f: &FnDecl) -> bool {
        match &f.body {
            Some(FnBody::Expr(e)) => Self::expr_has_yield(e),
            Some(FnBody::Block(stmts)) => stmts.iter().any(Self::stmt_has_yield),
            None => false,
        }
    }

    pub(crate) fn stmt_has_yield(stmt: &Stmt) -> bool {
        match &stmt.kind {
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => Self::expr_has_yield(e),
            StmtKind::Assign { value, .. } => Self::expr_has_yield(value),
            StmtKind::Return { value, guard } => {
                value.as_ref().is_some_and(Self::expr_has_yield)
                    || matches!(guard, Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) if Self::expr_has_yield(c))
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                matches!(guard, Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) if Self::expr_has_yield(c))
            }
            StmtKind::While { cond, body, .. } => {
                Self::expr_has_yield(cond) || body.iter().any(Self::stmt_has_yield)
            }
            StmtKind::For { iter, body, .. } => {
                Self::expr_has_yield(iter) || body.iter().any(Self::stmt_has_yield)
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => body.iter().any(Self::stmt_has_yield),
        }
    }

    pub(crate) fn expr_has_yield(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Yield(_) => true,
            ExprKind::InterpolatedString(parts) => parts
                .iter()
                .any(|p| matches!(p, StringPart::Expr(e) if Self::expr_has_yield(e))),
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => es.iter().any(Self::expr_has_yield),
            ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
                Self::expr_has_yield(inner)
            }
            ExprKind::Binary { left, right, .. } => {
                Self::expr_has_yield(left) || Self::expr_has_yield(right)
            }
            ExprKind::Range { start, end, .. } => {
                start.as_deref().is_some_and(Self::expr_has_yield)
                    || end.as_deref().is_some_and(Self::expr_has_yield)
            }
            ExprKind::Path { base, .. } | ExprKind::FieldAccess { base, .. } => {
                Self::expr_has_yield(base)
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                Self::expr_has_yield(callee)
                    || args.iter().any(|a| Self::expr_has_yield(&a.value))
                    || block
                        .as_ref()
                        .is_some_and(|b| b.body.iter().any(Self::stmt_has_yield))
            }
            ExprKind::Index { base, index } => {
                Self::expr_has_yield(base) || Self::expr_has_yield(index)
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let c_hit = match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => Self::expr_has_yield(e),
                };
                c_hit
                    || then_branch.iter().any(Self::stmt_has_yield)
                    || elsifs.iter().any(|(c, b)| {
                        (match c {
                            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                                Self::expr_has_yield(e)
                            }
                        }) || b.iter().any(Self::stmt_has_yield)
                    })
                    || else_branch
                        .as_deref()
                        .is_some_and(|b| b.iter().any(Self::stmt_has_yield))
            }
            ExprKind::Match { scrutinee, arms } => {
                Self::expr_has_yield(scrutinee)
                    || arms
                        .iter()
                        .any(|a| a.body.iter().any(Self::stmt_has_yield))
            }
            ExprKind::OrControl { expr: inner, fallback } => {
                Self::expr_has_yield(inner)
                    || match fallback {
                        OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                            Self::expr_has_yield(e)
                        }
                        OrFallback::Block(stmts) => stmts.iter().any(Self::stmt_has_yield),
                        _ => false,
                    }
            }
            ExprKind::Lambda {
                body, block_body, ..
            } => {
                Self::expr_has_yield(body)
                    || block_body
                        .as_ref()
                        .is_some_and(|stmts| stmts.iter().any(Self::stmt_has_yield))
            }
            ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
                body.iter().any(Self::stmt_has_yield)
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                arms.iter().any(|a| a.body.iter().any(Self::stmt_has_yield))
                    || fallback.iter().any(Self::stmt_has_yield)
            }
            ExprKind::Forall { domain, body, .. } => {
                Self::expr_has_yield(domain) || Self::expr_has_yield(body)
            }
            ExprKind::StructUpdate { base, updates } => {
                Self::expr_has_yield(base) || updates.iter().any(|(_, e)| Self::expr_has_yield(e))
            }
            ExprKind::MapLit(entries) => entries
                .iter()
                .any(|(k, v)| Self::expr_has_yield(k) || Self::expr_has_yield(v)),
            _ => false,
        }
    }

    pub(crate) fn find_block_method(
        &mut self,
        owner: &str,
        method_name: &str,
    ) -> Option<(String, FnDecl, HashMap<String, CgTy>)> {
        // 1. Explicit non-generic yielding method
        if let Some((mmod, mdecl)) = self
            .block_methods
            .get(&(owner.to_string(), method_name.to_string()))
            .cloned()
        {
            return Some((mmod, mdecl, HashMap::new()));
        }
        // 2. Generic struct: explicit impl methods first, then trait default methods
        if let Some((base_name, base_subst)) = self.struct_generics_origin.get(owner).cloned() {
            if let Some(impls) = self.generic_impls.get(&base_name).cloned() {
                for (im_mod, im) in &impls {
                    if let Some(m) = im.methods.iter().find(|m| {
                        m.name == method_name
                            || m.attrs
                                .iter()
                                .any(|a| a.name == "alias" && a.args.iter().any(|al| al == method_name))
                    }) {
                        if Self::fn_has_yield(m) {
                            return Some((im_mod.clone(), m.clone(), base_subst));
                        } else {
                            // Overridden by a non-yielding explicit method -> let normal dispatch handle it
                            return None;
                        }
                    }
                }
                for (_, im) in &impls {
                    if let Some(ref tr_ty) = im.trait_ty {
                        if im.via.is_none() {
                            let tr_name = self.type_ident(tr_ty);
                            if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                                if let Some(dm) = tr_decl
                                    .methods
                                    .iter()
                                    .find(|m| m.name == method_name && m.body.is_some())
                                {
                                    if Self::fn_has_yield(dm) {
                                        let merged =
                                            self.compute_trait_subst(&tr_decl, tr_ty, &base_subst);
                                        let tr_mod = self
                                            .trait_modules
                                            .get(&tr_name)
                                            .cloned()
                                            .unwrap_or_else(|| self.current_module.clone());
                                        return Some((tr_mod, dm.clone(), merged));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            return None;
        }
        // 3. Non-generic struct/builtin: if overridden in method_metas, don't shadow with trait default
        if self
            .method_metas
            .contains_key(&(owner.to_string(), method_name.to_string()))
        {
            return None;
        }
        if let Some(tr_impls) = self.struct_trait_impls.get(owner).cloned() {
            for (tr_name, tr_ty, _) in tr_impls {
                if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                    if let Some(dm) = tr_decl
                        .methods
                        .iter()
                        .find(|m| m.name == method_name && m.body.is_some())
                    {
                        if Self::fn_has_yield(dm) {
                            let tr_subst =
                                self.compute_trait_subst(&tr_decl, &tr_ty, &HashMap::new());
                            let tr_mod = self
                                .trait_modules
                                .get(&tr_name)
                                .cloned()
                                .unwrap_or_else(|| self.current_module.clone());
                            return Some((tr_mod, dm.clone(), tr_subst));
                        }
                    }
                }
            }
        }
        None
    }

    pub(crate) fn ensure_generic_method(&mut self, mangled_struct: &str, method_name: &str) -> Option<FnMeta> {
        if let Some(meta) = self
            .method_metas
            .get(&(mangled_struct.to_string(), method_name.to_string()))
            .cloned()
        {
            return Some(meta);
        }
        let (base_name, subst) = self.struct_generics_origin.get(mangled_struct)?.clone();
        let impls = self.generic_impls.get(&base_name)?.clone();
        // Pass 1: explicit impl methods (overrides win!)
        for (im_mod, im) in &impls {
            if let Some(m) = im.methods.iter().find(|m| {
                m.name == method_name
                    || m.attrs
                        .iter()
                        .any(|a| a.name == "alias" && a.args.iter().any(|al| al == method_name))
            }) {
                if Self::fn_has_yield(m) {
                    return None;
                }
                let mono_fn = format!("dm_{mangled_struct}__{}", sanitize_sym(&m.name));
                let meta = self.build_fn_meta(m, Some(mangled_struct), Some(&mono_fn), &subst);
                self.method_metas
                    .insert((mangled_struct.to_string(), m.name.clone()), meta.clone());
                if method_name != m.name {
                    self.method_metas
                        .insert((mangled_struct.to_string(), method_name.to_string()), meta.clone());
                }
                if m.body.is_some() && self.monomorphized.insert(mono_fn.clone()) {
                    self.pending_monos.push((
                        mono_fn,
                        m.clone(),
                        Some(mangled_struct.to_string()),
                        subst,
                        im_mod.clone(),
                    ));
                }
                return Some(meta);
            }
        }
        // Pass 2: non-yielding default trait methods
        for (_, im) in &impls {
            if let Some(ref tr_ty) = im.trait_ty {
                if im.via.is_none() {
                    let tr_name = self.type_ident(tr_ty);
                    if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                        if let Some(dm) = tr_decl
                            .methods
                            .iter()
                            .find(|m| m.name == method_name && m.body.is_some())
                        {
                            if Self::fn_has_yield(dm) {
                                return None;
                            }
                            let merged_subst = self.compute_trait_subst(&tr_decl, tr_ty, &subst);
                            let mono_fn = format!("dm_{mangled_struct}__{}", sanitize_sym(&dm.name));
                            let meta = self.build_fn_meta(
                                dm,
                                Some(mangled_struct),
                                Some(&mono_fn),
                                &merged_subst,
                            );
                            self.method_metas
                                .insert((mangled_struct.to_string(), dm.name.clone()), meta.clone());
                            if self.monomorphized.insert(mono_fn.clone()) {
                                let tr_mod = self
                                    .trait_modules
                                    .get(&tr_name)
                                    .cloned()
                                    .unwrap_or_else(|| self.current_module.clone());
                                self.pending_monos.push((
                                    mono_fn,
                                    dm.clone(),
                                    Some(mangled_struct.to_string()),
                                    merged_subst,
                                    tr_mod,
                                ));
                            }
                            return Some(meta);
                        }
                    }
                }
            }
        }
        None
    }

    pub(crate) fn unify_type_expr(
        &self,
        param_ty: &TypeExpr,
        arg_ty: &CgTy,
        generic_names: &HashSet<String>,
        subst: &mut HashMap<String, CgTy>,
    ) {
        match (&param_ty.kind, arg_ty) {
            (TypeKind::Named { path, args }, _) if args.is_empty() => {
                if let Some(name) = path.last() {
                    if generic_names.contains(name) || self.traits.contains_key(name) {
                        subst.entry(name.clone()).or_insert_with(|| arg_ty.clone());
                    }
                }
            }
            (TypeKind::Optional(inner), CgTy::Option(a_inner)) => {
                self.unify_type_expr(inner, a_inner, generic_names, subst);
            }
            (TypeKind::Mut(inner) | TypeKind::Any(inner), _) => {
                self.unify_type_expr(inner, arg_ty, generic_names, subst);
            }
            (TypeKind::Named { path, args }, CgTy::DmArray(a_inner))
                if path.last().map(|s| s.as_str()) == Some("Array") =>
            {
                if let Some(TypeArg::Type(t)) = args.first() {
                    self.unify_type_expr(t, a_inner, generic_names, subst);
                }
            }
            (TypeKind::Named { path, args }, CgTy::Option(a_inner))
                if path.last().map(|s| s.as_str()) == Some("Option") =>
            {
                if let Some(TypeArg::Type(t)) = args.first() {
                    self.unify_type_expr(t, a_inner, generic_names, subst);
                }
            }
            (TypeKind::Named { path, args }, CgTy::Result(a_ok, a_err))
                if path.last().map(|s| s.as_str()) == Some("Result") =>
            {
                if let Some(TypeArg::Type(t)) = args.first() {
                    self.unify_type_expr(t, a_ok, generic_names, subst);
                }
                if let Some(TypeArg::Type(t)) = args.get(1) {
                    self.unify_type_expr(t, a_err, generic_names, subst);
                }
            }
            (TypeKind::Named { path, args }, CgTy::Struct(mangled)) => {
                if let Some(sname) = path.last() {
                    if let Some((base, struct_subst)) = self.struct_generics_origin.get(mangled) {
                        if base == sname {
                            if let Some(st_decl) = self.generic_structs.get(base) {
                                for (gp, targ) in st_decl.generics.iter().zip(args.iter()) {
                                    if let (
                                        GenericParam::Type { name: gp_name, .. },
                                        TypeArg::Type(targ_ty),
                                    ) = (gp, targ)
                                    {
                                        if let Some(concrete) = struct_subst.get(gp_name) {
                                            self.unify_type_expr(
                                                targ_ty,
                                                concrete,
                                                generic_names,
                                                subst,
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            (TypeKind::Tuple(ps), CgTy::Tuple(ts)) => {
                for (p, t) in ps.iter().zip(ts.iter()) {
                    self.unify_type_expr(p, t, generic_names, subst);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn fn_has_trait_param(&self, f: &FnDecl) -> bool {
        f.params.iter().any(|p| match p {
            Param::Regular { ty, .. } => {
                let n = self.type_ident(ty);
                self.traits.contains_key(&n)
            }
            _ => false,
        })
    }

    pub(crate) fn is_builtin_impl_target(name: &str) -> bool {
        matches!(
            name,
            "Int" | "Int64" | "I64" | "Int32" | "I32" | "Int16" | "I16" | "Int8" | "I8"
            | "UInt" | "UInt64" | "U64" | "Size" | "USize" | "UInt32" | "U32"
            | "UInt16" | "U16" | "UInt8" | "U8" | "Byte"
            | "Float" | "Float64" | "F64" | "Float32" | "F32"
            | "Bool" | "Char" | "String" | "StrView" | "Bytes"
        )
    }

    pub(crate) fn owner_cgty(&self, owner: &str) -> CgTy {
        match owner {
            "Int" | "Int64" | "I64" => CgTy::I64,
            "Int32" | "I32" => CgTy::I32,
            "Char" => CgTy::Char,
            "Int16" | "I16" => CgTy::I16,
            "Int8" | "I8" => CgTy::I8,
            "UInt" | "UInt64" | "U64" | "Size" | "USize" => CgTy::U64,
            "UInt32" | "U32" => CgTy::U32,
            "UInt16" | "U16" => CgTy::U16,
            "UInt8" | "U8" | "Byte" => CgTy::U8,
            "Float" | "Float64" | "F64" => CgTy::F64,
            "Float32" | "F32" => CgTy::F32,
            "Bool" => CgTy::I1,
            "String" => CgTy::DmString,
            "StrView" | "Str" => CgTy::DmStr,
            "Bytes" => CgTy::DmBytes,
            "Region" | "Arena" => CgTy::DmRegion,
            "RawPtr" | "Ptr" => CgTy::RawPtr,
            _ => {
                if self.enums.contains_key(owner) {
                    CgTy::Enum(owner.to_string())
                } else if self.payload_enums.contains_key(owner) {
                    CgTy::PayloadEnum(owner.to_string())
                } else {
                    CgTy::Struct(owner.to_string())
                }
            }
        }
    }

    pub(crate) fn cgty_builtin_name(ty: &CgTy) -> Option<&'static str> {
        match ty {
            CgTy::I64 => Some("Int64"),
            CgTy::I32 => Some("Int32"),
            CgTy::I16 => Some("Int16"),
            CgTy::I8 => Some("Int8"),
            CgTy::U64 => Some("UInt64"),
            CgTy::U32 => Some("UInt32"),
            CgTy::U16 => Some("UInt16"),
            CgTy::U8 => Some("UInt8"),
            CgTy::Char => Some("Char"),
            CgTy::F64 => Some("Float64"),
            CgTy::F32 => Some("Float32"),
            CgTy::I1 => Some("Bool"),
            CgTy::DmString => Some("String"),
            CgTy::DmStr => Some("StrView"),
            CgTy::DmBytes => Some("Bytes"),
            _ => None,
        }
    }

    pub(crate) fn build_fn_meta(
        &mut self,
        f: &FnDecl,
        owner: Option<&str>,
        override_name: Option<&str>,
        subst: &HashMap<String, CgTy>,
    ) -> FnMeta {
        let mut eff_subst = subst.clone();
        if let Some(o) = owner {
            eff_subst
                .entry("Self".to_string())
                .or_insert_with(|| self.owner_cgty(o));
        }
        let mut params: Vec<(ParamMode, String, CgTy)> = Vec::new();
        let mut param_defaults: Vec<Option<Expr>> = Vec::new();
        for p in &f.params {
            if let Param::Regular {
                mode,
                name,
                ty,
                default,
                ..
            } = p
            {
                params.push((*mode, name.clone(), self.lower_type(ty, &eff_subst)));
                param_defaults.push(default.clone());
            }
        }
        let ret = f
            .ret
            .as_ref()
            .map(|r| self.lower_type(&r.ty, &eff_subst))
            .unwrap_or(CgTy::Void);
        let llvm_name = if let Some(ov) = override_name {
            ov.to_string()
        } else if let Some(o) = owner {
            format!("dm_{o}__{}", sanitize_sym(&f.name))
        } else {
            format!("dm_fn_{}", sanitize_sym(&f.name))
        };
        let analysis_key = owner
            .map(|o| format!("{o}::{}", f.name))
            .unwrap_or_else(|| f.name.clone());
        let calling_conv = attr_calling_conv(&f.attrs).unwrap_or(CallingConv::C);
        let is_c_abi = f
            .attrs
            .iter()
            .any(|a| matches!(a.name.as_str(), "export" | "extern_c"));
        FnMeta {
            llvm_name,
            analysis_key,
            params,
            param_defaults,
            ret,
            is_method_of: owner.map(|s| s.to_string()),
            is_async: f.modifiers.is_async,
            calling_conv,
            is_c_abi,
        }
    }

    pub(crate) fn eval_const_i64(&self, expr: &Expr) -> Option<i64> {
        self.eval_const_i64_in_mod(expr, Some(&self.current_module))
    }

    pub(crate) fn eval_const_i64_in_mod(&self, expr: &Expr, mod_ctx: Option<&str>) -> Option<i64> {
        match &expr.kind {
            ExprKind::IntLit(raw) => parse_int_literal(raw),
            ExprKind::Ident(n) => {
                if let Some(m) = mod_ctx {
                    if let Some(&v) = self.module_consts.get(&(m.to_string(), n.clone())) {
                        return Some(v);
                    }
                }
                self.consts.get(n).copied()
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => {
                let target_mod = self.resolve_module_expr(base, None)?;
                self.module_consts.get(&(target_mod, field.clone())).copied()
            }
            ExprKind::Unary {
                op: UnaryOp::Neg,
                expr: inner,
            } => self.eval_const_i64_in_mod(inner, mod_ctx)?.checked_neg(),
            ExprKind::Binary { op, left, right } => {
                let l = self.eval_const_i64_in_mod(left, mod_ctx)?;
                let r = self.eval_const_i64_in_mod(right, mod_ctx)?;
                match op {
                    BinOp::Add => Some(l.wrapping_add(r)),
                    BinOp::Sub => Some(l.wrapping_sub(r)),
                    BinOp::Mul => Some(l.wrapping_mul(r)),
                    BinOp::Div => l.checked_div(r),
                    BinOp::Rem => l.checked_rem(r),
                    BinOp::BitAnd => Some(l & r),
                    BinOp::BitOr => Some(l | r),
                    BinOp::BitXor => Some(l ^ r),
                    BinOp::Shl if (0..64).contains(&r) => Some(l.wrapping_shl(r as u32)),
                    BinOp::Shr if (0..64).contains(&r) => Some(l.wrapping_shr(r as u32)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub(crate) fn type_ident(&self, ty: &TypeExpr) -> String {
        match &ty.kind {
            TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
            TypeKind::Optional(inner)
            | TypeKind::Mut(inner)
            | TypeKind::Any(inner)
            | TypeKind::Indirect(inner) => {
                self.type_ident(inner)
            }
            _ => String::new(),
        }
    }

    pub(crate) fn lower_type(&mut self, ty: &TypeExpr, subst: &HashMap<String, CgTy>) -> CgTy {
        match &ty.kind {
            TypeKind::Named { path, args } => {
                let name = path.last().map(|s| s.as_str()).unwrap_or("");
                if let Some(sub) = subst.get(name) {
                    return sub.clone();
                }
                match name {
                    "Int128" => CgTy::I128,
                    "I128" if !self.structs.contains_key("I128") => CgTy::I128,
                    "Int" | "Int64" | "I64" => CgTy::I64,
                    "Int32" | "I32" => CgTy::I32,
                    "Char" => CgTy::Char,
                    "Int16" | "I16" => CgTy::I16,
                    "Int8" | "I8" => CgTy::I8,
                    "UInt128" => CgTy::U128,
                    "U128" if !self.structs.contains_key("U128") => CgTy::U128,
                    "UInt" | "UInt64" | "U64" | "Size" | "USize" => CgTy::U64,
                    "UInt32" | "U32" => CgTy::U32,
                    "UInt16" | "U16" => CgTy::U16,
                    "UInt8" | "U8" | "Byte" => CgTy::U8,
                    "Float" | "Float64" | "F64" => CgTy::F64,
                    "Float32" | "F32" => CgTy::F32,
                    "Float16" | "F16" => CgTy::F16,
                    "BFloat16" | "BF16" => CgTy::BF16,
                    "Float8E4M3" | "F8E4M3" | "FP8" => CgTy::F8E4M3,
                    "Float8E5M2" | "F8E5M2" => CgTy::F8E5M2,
                    "Float4E2M1" | "F4E2M1" | "FP4" => CgTy::F4E2M1,
                    "Float4x2" | "FP4x2" => CgTy::F4x2,
                    "GpuSlice" | "DeviceSlice" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::F32);
                        CgTy::GpuSlice(Box::new(inner))
                    }
                    "u8x16" => CgTy::SimdVec(Box::new(CgTy::U8), 16),
                    "u8x32" => CgTy::SimdVec(Box::new(CgTy::U8), 32),
                    "i8x16" => CgTy::SimdVec(Box::new(CgTy::I8), 16),
                    "i8x32" => CgTy::SimdVec(Box::new(CgTy::I8), 32),
                    "i32x4" => CgTy::SimdVec(Box::new(CgTy::I32), 4),
                    "i32x8" => CgTy::SimdVec(Box::new(CgTy::I32), 8),
                    "u32x4" => CgTy::SimdVec(Box::new(CgTy::U32), 4),
                    "u32x8" => CgTy::SimdVec(Box::new(CgTy::U32), 8),
                    "i64x2" => CgTy::SimdVec(Box::new(CgTy::I64), 2),
                    "i64x4" => CgTy::SimdVec(Box::new(CgTy::I64), 4),
                    "u64x2" => CgTy::SimdVec(Box::new(CgTy::U64), 2),
                    "u64x4" => CgTy::SimdVec(Box::new(CgTy::U64), 4),
                    "f16x8" => CgTy::SimdVec(Box::new(CgTy::F16), 8),
                    "bf16x8" => CgTy::SimdVec(Box::new(CgTy::BF16), 8),
                    "f32x4" => CgTy::SimdVec(Box::new(CgTy::F32), 4),
                    "f32x8" => CgTy::SimdVec(Box::new(CgTy::F32), 8),
                    "f64x2" => CgTy::SimdVec(Box::new(CgTy::F64), 2),
                    "f64x4" => CgTy::SimdVec(Box::new(CgTy::F64), 4),
                    "Vec" if !self.structs.contains_key("Vec") && args.len() == 2 => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::U8);
                        let len = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::ConstExpr(e) => self.eval_const_i64(e).map(|v| v as usize),
                                _ => None,
                            })
                            .unwrap_or(16);
                        CgTy::SimdVec(Box::new(inner), len)
                    }
                    "Bool" => CgTy::I1,
                    "Unit" | "Void" | "Never" => CgTy::Void,
                    "String" | "Path" => CgTy::DmString,
                    "StrView" => CgTy::DmStr,
                    "CStr" | "RawPtr" | "Ptr" => CgTy::RawPtr,
                    "Bytes" | "Slice" => CgTy::DmBytes,
                    "Region" | "Arena" => CgTy::DmRegion,
                    "TaskScope" => CgTy::TaskScope,
                    "TaskHandle" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::Void);
                        CgTy::TaskHandle(Box::new(inner))
                    }
                    "Array" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        CgTy::DmArray(Box::new(inner))
                    }
                    "FixedArray" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::U8);
                        let len = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::ConstExpr(e) => self.eval_const_i64(e).map(|v| v as usize),
                                _ => None,
                            })
                            .unwrap_or(1);
                        CgTy::FixedArray(Box::new(inner), len)
                    }
                    "Pool" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        CgTy::DmPool(Box::new(inner))
                    }
                    "PoolCursor" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        CgTy::PoolCursor(Box::new(inner))
                    }
                    "Shared" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        CgTy::DmShared(Box::new(inner))
                    }
                    "Box"
                        if !self.structs.contains_key("Box")
                            && !self.generic_structs.contains_key("Box") =>
                    {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        CgTy::Box(Box::new(inner))
                    }
                    "Handle" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        CgTy::DmHandle(Box::new(inner))
                    }
                    "Option" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        CgTy::Option(Box::new(inner))
                    }
                    "Result" => {
                        let ok = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        let err = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        let rty = CgTy::Result(Box::new(ok), Box::new(err));
                        self.register_nested_result_types(&rty);
                        rty
                    }
                    _ => {
                        if let Some(alias) = self.type_aliases.get(name) {
                            alias.clone()
                        } else if self.generic_structs.contains_key(name) {
                            let mangled =
                                self.instantiate_struct_from_type_args(name, args, subst);
                            CgTy::Struct(mangled)
                        } else if self.structs.contains_key(name) {
                            CgTy::Struct(name.to_string())
                        } else if self.payload_enums.contains_key(name) {
                            CgTy::PayloadEnum(name.to_string())
                        } else if self.enums.contains_key(name) {
                            CgTy::Enum(name.to_string())
                        } else {
                            CgTy::I64
                        }
                    }
                }
            }
            TypeKind::Optional(inner) => CgTy::Option(Box::new(self.lower_type(inner, subst))),
            TypeKind::Indirect(inner) => CgTy::Box(Box::new(self.lower_type(inner, subst))),
            TypeKind::Tuple(elems) => {
                CgTy::Tuple(elems.iter().map(|t| self.lower_type(t, subst)).collect())
            }
            TypeKind::Mut(inner) | TypeKind::Any(inner) => self.lower_type(inner, subst),
            TypeKind::Sum(_) => CgTy::I64,
            TypeKind::Fn { params, ret } => CgTy::Fn {
                params: params.iter().map(|t| self.lower_type(t, subst)).collect(),
                ret: Box::new(self.lower_type(ret, subst)),
            },
        }
    }

}
