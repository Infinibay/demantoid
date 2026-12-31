use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use demantoid_ast::*;
use demantoid_opt::OptLevel;

use crate::*;

impl LlvmCodegen {
    pub(crate) fn collect_metadata(&mut self) {
        let items = self.all_items.clone();
        // Pass 1: constants, enums, traits, type aliases, struct names
        let modules_p1 = self.all_modules.clone();
        for (mod_name, _, mod_items) in &modules_p1 {
            for item in mod_items {
                if let ItemKind::Trait(tr) = &item.kind {
                    self.trait_modules.insert(tr.name.clone(), mod_name.clone());
                }
            }
        }
        for item in &items {
            match &item.kind {
                ItemKind::Const(_) => {}
                ItemKind::Enum(en) => {
                    let has_payload = en.variants.iter().any(|v| !v.fields.is_empty());
                    if has_payload {
                        self.payload_enums.insert(
                            en.name.clone(),
                            EnumLayout {
                                variants: HashMap::new(),
                                tag_bytes: 1,
                                unit_ty: "i8",
                                unit_bytes: 1,
                                unit_count: 1,
                                llvm_align: 1,
                                total_size: 1,
                                total_align: 1,
                            },
                        );
                    } else {
                        let mut map = HashMap::new();
                        for (idx, v) in en.variants.iter().enumerate() {
                            map.insert(v.name.clone(), idx as i32);
                        }
                        self.enums.insert(en.name.clone(), map);
                    }
                }
                ItemKind::Trait(tr) => {
                    self.traits.insert(tr.name.clone(), tr.clone());
                }
                ItemKind::Struct(st) => {
                    let is_repr_c = item
                        .attrs
                        .iter()
                        .any(|a| a.name == "repr" && a.args.iter().any(|arg| arg == "C"));
                    let is_packed = item
                        .attrs
                        .iter()
                        .any(|a| a.name == "repr" && a.args.iter().any(|arg| arg == "packed"));
                    if !st.generics.is_empty() {
                        if is_repr_c {
                            self.generic_struct_repr_c.insert(st.name.clone());
                        }
                        self.generic_structs.insert(st.name.clone(), st.clone());
                    } else {
                        self.structs.insert(
                            st.name.clone(),
                            StructLayout {
                                fields: Vec::new(),
                                field_offsets: Vec::new(),
                                llvm_fields: vec!["i8".to_string()],
                                llvm_field_indices: Vec::new(),
                                llvm_align: 1,
                                size: 1,
                                align: if is_packed {
                                    1
                                } else {
                                    attr_explicit_align(&item.attrs).unwrap_or(1)
                                },
                                repr_c: is_repr_c,
                                packed: is_packed,
                                explicit_align: attr_explicit_align(&item.attrs),
                            },
                        );
                    }
                }
                _ => {}
            }
        }
        // Resolve const chains across both module-scoped and global constants
        // (e.g. `const B = A + 1` or `const C = sys.POLLIN | sys.POLLOUT`).
        let mod_const_entries: Vec<(String, String, Expr)> = self
            .module_const_decls
            .iter()
            .map(|((m, n), (_, e))| (m.clone(), n.clone(), e.clone()))
            .collect();
        let global_const_entries: Vec<(String, Expr)> = self
            .const_decls
            .iter()
            .map(|(n, (_, e))| (n.clone(), e.clone()))
            .collect();
        let max_const_rounds = (mod_const_entries.len() + global_const_entries.len()).max(1);
        for _ in 0..max_const_rounds {
            let mut changed = false;
            for (m, n, val_expr) in &mod_const_entries {
                let key = (m.clone(), n.clone());
                if !self.module_consts.contains_key(&key) {
                    if let Some(v) = self.eval_const_i64_in_mod(val_expr, Some(m.as_str())) {
                        self.module_consts.insert(key, v);
                        changed = true;
                    }
                }
            }
            for (n, val_expr) in &global_const_entries {
                if !self.consts.contains_key(n) {
                    if let Some(v) = self.eval_const_i64_in_mod(val_expr, None) {
                        self.consts.insert(n.clone(), v);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        // Pre-populate `generic_drop_impls` and `drop_impls` BEFORE Pass 2 calls
        // `instantiate_struct` for concrete struct fields of generic types (e.g. `Box[T]`).
        for item in &items {
            if let ItemKind::Impl(im) = &item.kind {
                let is_drop = im
                    .trait_ty
                    .as_ref()
                    .is_some_and(|tr| self.type_ident(tr) == "Drop");
                if is_drop {
                    let raw_target = self.type_ident(&im.target_ty);
                    let target = Self::canonical_builtin_target(&raw_target).to_string();
                    if !im.generics.is_empty() || self.generic_structs.contains_key(&target) {
                        self.generic_drop_impls.insert(target);
                    } else {
                        self.drop_impls.insert(target);
                    }
                }
            }
        }
        // Resolve type aliases to a fixed point (handles chained / forward-referenced aliases).
        let alias_items: Vec<&TypeAliasDecl> = items
            .iter()
            .filter_map(|item| match &item.kind {
                ItemKind::TypeAlias(ta) => Some(ta),
                _ => None,
            })
            .collect();
        for _ in 0..alias_items.len().max(1) {
            let mut changed = false;
            for ta in &alias_items {
                let t = self.lower_type(&ta.target, &HashMap::new());
                if self.type_aliases.get(&ta.name) != Some(&t) {
                    self.type_aliases.insert(ta.name.clone(), t);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        // Pass 2: lower concrete struct fields & payload enum variant fields
        for item in &items {
            if let ItemKind::Struct(st) = &item.kind {
                if !st.generics.is_empty() {
                    continue;
                }
                let mut fields: Vec<(String, CgTy)> = st
                    .fields
                    .iter()
                    .map(|f| (f.name.clone(), self.lower_type(&f.ty, &HashMap::new())))
                    .collect();
                let repr_c = item
                    .attrs
                    .iter()
                    .any(|a| a.name == "repr" && a.args.iter().any(|arg| arg == "C"));
                let packed = item
                    .attrs
                    .iter()
                    .any(|a| a.name == "repr" && a.args.iter().any(|arg| arg == "packed"));
                // Inject hidden `__dm_mock_id: UInt64` ONLY under `#[cfg(test)]` on non-`#[repr(C)]`,
                // non-view structs that have instance-level mocks (`allow(inst.method)`).
                if self.is_test
                    && !repr_c
                    && !packed
                    && !st.is_view
                    && self.instance_mocked_structs.contains(&st.name)
                {
                    fields.push(("__dm_mock_id".to_string(), CgTy::U64));
                }
                let explicit_align = attr_explicit_align(&item.attrs);
                let layout = self.compute_struct_layout(fields, explicit_align, repr_c, packed);
                self.structs.insert(st.name.clone(), layout);
            }
        }
        for item in &items {
            if let ItemKind::Enum(en) = &item.kind {
                let has_payload = en.variants.iter().any(|v| !v.fields.is_empty());
                if !has_payload {
                    continue;
                }
                let mut variant_defs = Vec::with_capacity(en.variants.len());
                for (idx, v) in en.variants.iter().enumerate() {
                    let ftys: Vec<CgTy> = v
                        .fields
                        .iter()
                        .map(|t| self.lower_type(t, &HashMap::new()))
                        .collect();
                    variant_defs.push((v.name.clone(), idx as i32, ftys));
                }
                let layout = self.compute_enum_layout(&variant_defs);
                self.payload_enums.insert(en.name.clone(), layout);
            }
        }
        // Pass 2c: fixed-point layout recomputation across all structs (including instantiated
        // generic structs) and payload enums so forward-referenced nested structs and structs
        // containing payload enums always get exact C ABI sizes & alignments.
        let max_layout_rounds = self.structs.len() + self.payload_enums.len() + 2;
        for _ in 0..max_layout_rounds {
            let mut changed = false;
            let struct_names: Vec<String> = self.structs.keys().cloned().collect();
            for sname in struct_names {
                let old = self.structs[&sname].clone();
                let recomputed = self.compute_struct_layout(
                    old.fields.clone(),
                    old.explicit_align,
                    old.repr_c,
                    old.packed,
                );
                if recomputed.size != old.size
                    || recomputed.align != old.align
                    || recomputed.llvm_align != old.llvm_align
                    || recomputed.llvm_fields != old.llvm_fields
                    || recomputed.llvm_field_indices != old.llvm_field_indices
                {
                    self.structs.insert(sname, recomputed);
                    changed = true;
                }
            }
            let enum_names: Vec<String> = self.payload_enums.keys().cloned().collect();
            for ename in enum_names {
                let old = self.payload_enums[&ename].clone();
                let variant_defs: Vec<(String, i32, Vec<CgTy>)> = old
                    .variants
                    .iter()
                    .map(|(vname, vl)| (vname.clone(), vl.tag, vl.field_tys.clone()))
                    .collect();
                let recomputed = self.compute_enum_layout(&variant_defs);
                if recomputed != old {
                    self.payload_enums.insert(ename, recomputed);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        // Pass 2b: static & static mut globals + global_asm (after struct/enum layouts are finalized)
        for item in &items {
            if let ItemKind::GlobalAsm(ga) = &item.kind {
                let escaped = ga
                    .template
                    .replace('\\', "\\5C")
                    .replace('"', "\\22")
                    .replace('\n', "\\0A");
                let _ = writeln!(self.globals, "module asm \"{escaped}\"");
            }
            if let ItemKind::Static(s) = &item.kind {
                let cty = self.lower_type(&s.ty, &HashMap::new());
                let sym = item
                    .attrs
                    .iter()
                    .find(|a| a.name == "export")
                    .and_then(|a| a.args.first())
                    .cloned()
                    .unwrap_or_else(|| format!("dm_static_{}", sanitize_sym(&s.name)));
                let section = item
                    .attrs
                    .iter()
                    .find(|a| a.name == "section")
                    .and_then(|a| a.args.first())
                    .map(|sec| format!(", section \"{sec}\""))
                    .unwrap_or_default();
                let align = attr_explicit_align(&item.attrs).unwrap_or_else(|| {
                    cty.align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
                        .max(1)
                });
                let lt = cty.llvm_name(self.opts.target);
                let init = match &s.value {
                    None => "zeroinitializer".to_string(),
                    Some(expr) => {
                        if cty.is_int() {
                            self.eval_const_i64_in_mod(expr, None)
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| "0".to_string())
                        } else if matches!(cty, CgTy::I1) {
                            match &expr.kind {
                                ExprKind::BoolLit(true) => "true".to_string(),
                                _ => "false".to_string(),
                            }
                        } else {
                            "zeroinitializer".to_string()
                        }
                    }
                };
                let kw = if s.is_mut { "global" } else { "constant" };
                let _ = writeln!(
                    self.globals,
                    "@{sym} = {kw} {lt} {init}{section}, align {align}"
                );
                self.statics.insert(s.name.clone(), (sym, cty, s.is_mut));
            }
        }
        // Pass 3: function and method signatures (module-scoped to guarantee zero symbol collisions!)
        let modules = self.all_modules.clone();
        for (mod_name, is_imported, mod_items) in &modules {
            for item in mod_items {
                match &item.kind {
                    ItemKind::Fn(f) => {
                        if f.modifiers.is_spec {
                            self.spec_fn_names.insert(f.name.clone());
                            continue;
                        }
                        let mut all_names = vec![f.name.clone()];
                        for attr in item.attrs.iter().chain(f.attrs.iter()) {
                            if attr.name == "alias" {
                                all_names.extend(attr.args.iter().cloned());
                            }
                        }
                        if Self::fn_has_yield(f) {
                            for name in all_names {
                                self.module_block_fns
                                    .insert((mod_name.clone(), name.clone()), f.clone());
                                if !is_imported || f.modifiers.is_pub {
                                    self.block_fns
                                        .insert(name, (mod_name.clone(), f.clone()));
                                }
                            }
                        } else if !f.generics.is_empty() || self.fn_has_trait_param(f) {
                            for name in all_names {
                                self.module_generic_fns
                                    .insert((mod_name.clone(), name.clone()), f.clone());
                                if !is_imported || f.modifiers.is_pub {
                                    self.generic_fns
                                        .insert(name, (mod_name.clone(), f.clone()));
                                }
                            }
                        } else {
                            let combined_attrs: Vec<Attribute> = item
                                .attrs
                                .iter()
                                .chain(f.attrs.iter())
                                .cloned()
                                .collect();
                            let export_name = combined_attrs
                                .iter()
                                .find(|a| a.name == "export")
                                .and_then(|a| a.args.iter().find(|arg| !arg.contains(':')))
                                .cloned();
                            let export_dm_attr =
                                crate::dm_meta_emit::attr_export_dm_sym(&combined_attrs);
                            let dm_sym_attr = crate::dm_meta_emit::attr_dm_sym(&combined_attrs);
                            let is_dm_export = f.body.is_some()
                                && (export_dm_attr.is_some()
                                    || (!*is_imported
                                        && self.opts.dm_abi
                                        && f.modifiers.is_pub
                                        && f.name != "main"));
                            let entry_attr = combined_attrs.iter().find(|a| a.name == "entry");
                            let is_c_abi = is_dm_export
                                || dm_sym_attr.is_some()
                                || combined_attrs
                                    .iter()
                                    .any(|a| matches!(a.name.as_str(), "export" | "extern_c"));
                            let calling_conv =
                                attr_calling_conv(&combined_attrs).unwrap_or(CallingConv::C);
                            let is_kernel_hook = is_dm_export
                                || combined_attrs.iter().any(|a| {
                                    matches!(
                                        a.name.as_str(),
                                        "entry"
                                            | "export"
                                            | "interrupt"
                                            | "naked"
                                            | "panic_handler"
                                            | "alloc"
                                            | "free"
                                            | "realloc"
                                            | "oom_handler"
                                    )
                                });
                            let ov_name = if let Some(dsym) = dm_sym_attr {
                                Some(dsym)
                            } else if let Some(exp) = export_name {
                                Some(exp)
                            } else if let Some(Some(exp_dm)) = export_dm_attr {
                                Some(exp_dm)
                            } else if is_dm_export {
                                Some(crate::dm_meta_emit::canonical_dm_fn_sym(mod_name, &f.name))
                            } else if let Some(ea) = entry_attr {
                                Some(
                                    ea.args
                                        .first()
                                        .cloned()
                                        .unwrap_or_else(|| "_start".to_string()),
                                )
                            } else if *is_imported && f.name != "main" {
                                Some(format!(
                                    "dm_mod_{}__{}",
                                    sanitize_sym(mod_name),
                                    sanitize_sym(&f.name)
                                ))
                            } else {
                                None
                            };
                            let mut meta =
                                self.build_fn_meta(f, None, ov_name.as_deref(), &HashMap::new());
                            meta.is_c_abi = is_c_abi;
                            meta.calling_conv = calling_conv;
                            if is_dm_export {
                                self.dm_exported_syms.insert(meta.llvm_name.clone());
                            }
                            if item.attrs.iter().any(|a| a.name == "multiversion") {
                                self.no_direct_reg_fns.insert(meta.llvm_name.clone());
                            }
                            if is_c_abi {
                                self.c_abi_fn_syms.insert(meta.llvm_name.clone());
                                self.no_direct_reg_fns.insert(meta.llvm_name.clone());
                            }
                            if is_kernel_hook {
                                self.exported_fn_syms.insert(meta.llvm_name.clone());
                                self.no_direct_reg_fns.insert(meta.llvm_name.clone());
                                if entry_attr.is_some() {
                                    self.entry_sym = Some(meta.llvm_name.clone());
                                }
                                if combined_attrs.iter().any(|a| a.name == "panic_handler") {
                                    self.panic_handler_sym = Some(meta.llvm_name.clone());
                                }
                                if combined_attrs.iter().any(|a| a.name == "alloc") {
                                    self.alloc_handler_sym = Some(meta.llvm_name.clone());
                                }
                                if combined_attrs.iter().any(|a| a.name == "free") {
                                    self.free_handler_sym = Some(meta.llvm_name.clone());
                                }
                                if combined_attrs.iter().any(|a| a.name == "realloc") {
                                    self.realloc_handler_sym = Some(meta.llvm_name.clone());
                                }
                                if combined_attrs.iter().any(|a| a.name == "oom_handler") {
                                    self.oom_handler_sym = Some(meta.llvm_name.clone());
                                }
                            }
                            for name in all_names {
                                self.module_fn_metas
                                    .insert((mod_name.clone(), name.clone()), meta.clone());
                                if !is_imported || f.modifiers.is_pub {
                                    self.fn_metas.insert(name, meta.clone());
                                }
                            }
                        }
                    }
                    ItemKind::Impl(im) => {
                        for m in &im.methods {
                            if m.modifiers.is_spec {
                                self.spec_fn_names.insert(m.name.clone());
                            }
                        }
                        let raw_target = self.type_ident(&im.target_ty);
                        let target = Self::canonical_builtin_target(&raw_target).to_string();
                        let is_drop = im
                            .trait_ty
                            .as_ref()
                            .is_some_and(|tr| self.type_ident(tr) == "Drop");
                        if let Some(ref tr_ty) = im.trait_ty {
                            if im.via.is_none() {
                                let tr_name = self.type_ident(tr_ty);
                                self.struct_trait_impls
                                    .entry(target.clone())
                                    .or_default()
                                    .push((tr_name, tr_ty.clone(), mod_name.clone()));
                            }
                        }
                        if !im.generics.is_empty() || self.generic_structs.contains_key(&target) {
                            self.generic_impls
                                .entry(target.clone())
                                .or_default()
                                .push((mod_name.clone(), im.clone()));
                            if is_drop {
                                self.generic_drop_impls.insert(target);
                            }
                            continue;
                        }
                        if is_drop {
                            self.drop_impls.insert(target.clone());
                        }
                        for m in &im.methods {
                            let mut m_names = vec![m.name.clone()];
                            for attr in &m.attrs {
                                if attr.name == "alias" {
                                    m_names.extend(attr.args.iter().cloned());
                                }
                            }
                            if Self::fn_has_yield(m) {
                                for mn in m_names {
                                    self.block_methods.insert(
                                        (target.clone(), mn),
                                        (mod_name.clone(), m.clone()),
                                    );
                                }
                            } else {
                                let export_dm_attr =
                                    crate::dm_meta_emit::attr_export_dm_sym(&m.attrs);
                                let dm_sym_attr = crate::dm_meta_emit::attr_dm_sym(&m.attrs);
                                let is_dm_export = m.body.is_some()
                                    && im.trait_ty.is_none()
                                    && (export_dm_attr.is_some()
                                        || (!*is_imported && self.opts.dm_abi && m.modifiers.is_pub));
                                let ov_name = if let Some(dsym) = dm_sym_attr.clone() {
                                    Some(dsym)
                                } else if let Some(Some(exp_dm)) = export_dm_attr {
                                    Some(exp_dm)
                                } else if is_dm_export {
                                    Some(crate::dm_meta_emit::canonical_dm_method_sym(
                                        mod_name, &target, &m.name,
                                    ))
                                } else {
                                    None
                                };
                                let mut meta = self.build_fn_meta(
                                    m,
                                    Some(&target),
                                    ov_name.as_deref(),
                                    &HashMap::new(),
                                );
                                if is_dm_export || dm_sym_attr.is_some() {
                                    meta.is_c_abi = true;
                                    self.c_abi_fn_syms.insert(meta.llvm_name.clone());
                                    self.no_direct_reg_fns.insert(meta.llvm_name.clone());
                                }
                                if is_dm_export {
                                    self.exported_fn_syms.insert(meta.llvm_name.clone());
                                    self.dm_exported_syms.insert(meta.llvm_name.clone());
                                }
                                for mn in m_names {
                                    self.method_metas
                                        .insert((target.clone(), mn), meta.clone());
                                }
                            }
                        }
                        // Inherit non-overridden default trait methods for non-generic impls
                        if let Some(ref tr_ty) = im.trait_ty {
                            if im.via.is_none() {
                                let tr_name = self.type_ident(tr_ty);
                                if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                                    let tr_subst =
                                        self.compute_trait_subst(&tr_decl, tr_ty, &HashMap::new());
                                    for dm in &tr_decl.methods {
                                        if dm.body.is_none() {
                                            continue;
                                        }
                                        if im.methods.iter().any(|m| m.name == dm.name) {
                                            continue;
                                        }
                                        let key = (target.clone(), dm.name.clone());
                                        if Self::fn_has_yield(dm) {
                                            // Yielding default trait methods are resolved via find_block_method
                                            continue;
                                        }
                                        if !self.method_metas.contains_key(&key)
                                            && !self.block_methods.contains_key(&key)
                                        {
                                            let meta = self.build_fn_meta(
                                                dm,
                                                Some(&target),
                                                None,
                                                &tr_subst,
                                            );
                                            self.method_metas.insert(key, meta);
                                        }
                                    }
                                }
                            }
                        }
                        // Register delegated methods (`via @field` and `delegate :m to: @field`)
                        if let (Some(tr_ty), Some(ImplVia::Field(field_name))) =
                            (&im.trait_ty, &im.via)
                        {
                            let tr_name = self.type_ident(tr_ty);
                            if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                                for tm in &tr_decl.methods {
                                    let meta = self.build_fn_meta(
                                        tm,
                                        Some(&target),
                                        None,
                                        &HashMap::new(),
                                    );
                                    self.no_direct_reg_fns.insert(meta.llvm_name.clone());
                                    if let Some(layout) = self.structs.get(&target) {
                                        if let Some((_, CgTy::Struct(ft))) =
                                            layout.fields.iter().find(|(n, _)| n == field_name)
                                        {
                                            self.no_direct_reg_fns.insert(format!(
                                                "dm_{ft}__{}",
                                                sanitize_sym(&tm.name)
                                            ));
                                        }
                                    }
                                    self.method_metas
                                        .insert((target.clone(), tm.name.clone()), meta);
                                }
                            }
                            let _ = field_name;
                        }
                        for d in &im.delegates {
                            if let Some(layout) = self.structs.get(&target).cloned() {
                                if let Some((_, CgTy::Struct(ft))) =
                                    layout.fields.iter().find(|(n, _)| n == &d.target_field)
                                {
                                    for mname in &d.methods {
                                        if let Some(orig) = self
                                            .method_metas
                                            .get(&(ft.clone(), mname.clone()))
                                            .cloned()
                                        {
                                            self.no_direct_reg_fns.insert(orig.llvm_name.clone());
                                            let mut forwarded = orig;
                                            forwarded.llvm_name =
                                                format!("dm_{target}__{}", sanitize_sym(mname));
                                            forwarded.is_method_of = Some(target.clone());
                                            self.no_direct_reg_fns
                                                .insert(forwarded.llvm_name.clone());
                                            self.method_metas
                                                .insert((target.clone(), mname.clone()), forwarded);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    ItemKind::Extend(ex) => {
                        for m in &ex.methods {
                            if m.modifiers.is_spec {
                                self.spec_fn_names.insert(m.name.clone());
                            }
                        }
                        let raw_target = self.type_ident(&ex.target_ty);
                        let target = Self::canonical_builtin_target(&raw_target).to_string();
                        if self.generic_structs.contains_key(&target) {
                            self.generic_impls.entry(target.clone()).or_default().push((
                                mod_name.clone(),
                                ImplDecl {
                                    generics: Vec::new(),
                                    trait_ty: None,
                                    target_ty: ex.target_ty.clone(),
                                    via: None,
                                    delegates: Vec::new(),
                                    methods: ex.methods.clone(),
                                },
                            ));
                        } else {
                            for m in &ex.methods {
                                let mut m_names = vec![m.name.clone()];
                                for attr in &m.attrs {
                                    if attr.name == "alias" {
                                        m_names.extend(attr.args.iter().cloned());
                                    }
                                }
                                if Self::fn_has_yield(m) {
                                    for mn in m_names {
                                        self.block_methods.insert(
                                            (target.clone(), mn),
                                            (mod_name.clone(), m.clone()),
                                        );
                                    }
                                } else {
                                    let meta = self.build_fn_meta(
                                        m,
                                        Some(&target),
                                        None,
                                        &HashMap::new(),
                                    );
                                    for mn in m_names {
                                        self.method_metas
                                            .insert((target.clone(), mn), meta.clone());
                                    }
                                }
                            }
                        }
                    }
                    ItemKind::ExternSpec(es) => {
                        for m in &es.methods {
                            let params: Vec<(ParamMode, String, CgTy)> = m
                                .params
                                .iter()
                                .filter_map(|p| match p {
                                    Param::Regular { mode, name, ty, .. } => Some((
                                        *mode,
                                        name.clone(),
                                        self.lower_type(ty, &HashMap::new()),
                                    )),
                                    Param::Uses { .. } => None,
                                })
                                .collect();
                            let ret = m
                                .ret
                                .as_ref()
                                .map(|r| self.lower_type(&r.ty, &HashMap::new()))
                                .unwrap_or(CgTy::Void);
                            let c_name = m.extern_alias.clone().unwrap_or_else(|| m.name.clone());
                            let calling_conv =
                                attr_calling_conv(&m.attrs).unwrap_or(es.calling_conv);
                            self.extern_fns.insert(
                                (es.lib_name.clone(), m.name.clone()),
                                ExternFnMeta {
                                    lib_name: es.lib_name.clone(),
                                    method_name: m.name.clone(),
                                    c_name,
                                    params,
                                    ret,
                                    calling_conv,
                                },
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
        self.register_trait_mock_structs();
        self.collect_address_taken_fns();
    }

    /// Conservatively scan all items to record any function or method name whose address
    /// may be taken as a first-class `Fn(...)` pointer or `MethodRef`. Such functions MUST
    /// stay `ccc` (never `fastcc`) so indirect calls always match their calling convention.
    pub(crate) fn collect_address_taken_fns(&mut self) {
        fn visit_if_cond(c: &IfCond, out: &mut HashSet<String>) {
            match c {
                IfCond::Expr(e) => visit_expr(e, false, out),
                IfCond::Binding { value, .. } => visit_expr(value, false, out),
            }
        }
        fn visit_guard(g: &PostfixGuard, out: &mut HashSet<String>) {
            match g {
                PostfixGuard::If(e) | PostfixGuard::Unless(e) => visit_expr(e, false, out),
            }
        }
        fn visit_expr(e: &Expr, in_callee: bool, out: &mut HashSet<String>) {
            match &e.kind {
                ExprKind::Ident(name) => {
                    if !in_callee {
                        out.insert(name.clone());
                    }
                }
                ExprKind::FieldAccess { base, field, .. } => {
                    visit_expr(base, false, out);
                    if !in_callee {
                        out.insert(field.clone());
                    }
                }
                ExprKind::Path { base, member } => {
                    visit_expr(base, false, out);
                    if !in_callee {
                        out.insert(member.clone());
                    }
                }
                ExprKind::MethodRef { receiver, method } => {
                    visit_expr(receiver, false, out);
                    out.insert(method.clone());
                }
                ExprKind::Call {
                    callee,
                    args,
                    block,
                    ..
                } => {
                    visit_expr(callee, true, out);
                    for a in args {
                        visit_expr(&a.value, false, out);
                    }
                    if let Some(b) = block {
                        for s in &b.body {
                            visit_stmt(s, out);
                        }
                    }
                }
                ExprKind::Binary { left, right, .. } => {
                    visit_expr(left, false, out);
                    visit_expr(right, false, out);
                }
                ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => {
                    visit_expr(expr, false, out);
                }
                ExprKind::Index { base, index } => {
                    visit_expr(base, false, out);
                    visit_expr(index, false, out);
                }
                ExprKind::Range { start, end, .. } => {
                    if let Some(s) = start {
                        visit_expr(s, false, out);
                    }
                    if let Some(en) = end {
                        visit_expr(en, false, out);
                    }
                }
                ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                    for x in es {
                        visit_expr(x, false, out);
                    }
                }
                ExprKind::MapLit(pairs) => {
                    for (k, v) in pairs {
                        visit_expr(k, false, out);
                        visit_expr(v, false, out);
                    }
                }
                ExprKind::StructUpdate { base, updates } => {
                    visit_expr(base, false, out);
                    for (_, v) in updates {
                        visit_expr(v, false, out);
                    }
                }
                ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                } => {
                    visit_if_cond(cond, out);
                    for s in then_branch {
                        visit_stmt(s, out);
                    }
                    for (c, b) in elsifs {
                        visit_if_cond(c, out);
                        for s in b {
                            visit_stmt(s, out);
                        }
                    }
                    if let Some(eb) = else_branch {
                        for s in eb {
                            visit_stmt(s, out);
                        }
                    }
                }
                ExprKind::Match { scrutinee, arms } => {
                    visit_expr(scrutinee, false, out);
                    for arm in arms {
                        for s in &arm.body {
                            visit_stmt(s, out);
                        }
                    }
                }
                ExprKind::OrControl { expr, fallback } => {
                    visit_expr(expr, false, out);
                    match fallback {
                        OrFallback::Return(Some(v)) => visit_expr(v, false, out),
                        OrFallback::Block(stmts) => {
                            for s in stmts {
                                visit_stmt(s, out);
                            }
                        }
                        _ => {}
                    }
                }
                ExprKind::Lambda {
                    body, block_body, ..
                } => {
                    visit_expr(body, false, out);
                    if let Some(stmts) = block_body {
                        for s in stmts {
                            visit_stmt(s, out);
                        }
                    }
                }
                ExprKind::InlineAsm(asm) => {
                    for op in &asm.operands {
                        if let AsmOperand::In { expr, .. } = op {
                            visit_expr(expr, false, out);
                        }
                    }
                }
                ExprKind::TrustedBlock { body, .. }
                | ExprKind::SaturatingBlock { body }
                | ExprKind::FastMathBlock { body } => {
                    for s in body {
                        visit_stmt(s, out);
                    }
                }
                ExprKind::DispatchCpu { arms, fallback } => {
                    for arm in arms {
                        for s in &arm.body {
                            visit_stmt(s, out);
                        }
                    }
                    for s in fallback {
                        visit_stmt(s, out);
                    }
                }
                ExprKind::DispatchGpu { arms, fallback } => {
                    for arm in arms {
                        for s in &arm.body {
                            visit_stmt(s, out);
                        }
                    }
                    for s in fallback {
                        visit_stmt(s, out);
                    }
                }
                ExprKind::InterpolatedString(parts) => {
                    for p in parts {
                        if let StringPart::Expr(ex) = p {
                            visit_expr(ex, false, out);
                        }
                    }
                }
                ExprKind::Forall { domain, body, .. } => {
                    visit_expr(domain, false, out);
                    visit_expr(body, false, out);
                }
                ExprKind::IntLit(_)
                | ExprKind::FloatLit(_)
                | ExprKind::BoolLit(_)
                | ExprKind::CharLit(_)
                | ExprKind::StringLit(_)
                | ExprKind::Symbol(_)
                | ExprKind::Nil
                | ExprKind::FieldRef(_) => {}
            }
        }
        fn visit_stmt(s: &Stmt, out: &mut HashSet<String>) {
            match &s.kind {
                StmtKind::Expr(e) => visit_expr(e, false, out),
                StmtKind::TypedLet { value, .. } => visit_expr(value, false, out),
                StmtKind::Assign { value, .. } => visit_expr(value, false, out),
                StmtKind::Return { value, guard } => {
                    if let Some(v) = value {
                        visit_expr(v, false, out);
                    }
                    if let Some(g) = guard {
                        visit_guard(g, out);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(g) = guard {
                        visit_guard(g, out);
                    }
                }
                StmtKind::While {
                    cond,
                    contracts,
                    body,
                } => {
                    visit_expr(cond, false, out);
                    for c in contracts {
                        visit_expr(&c.expr, false, out);
                    }
                    for st in body {
                        visit_stmt(st, out);
                    }
                }
                StmtKind::For { iter, body, .. } => {
                    visit_expr(iter, false, out);
                    for st in body {
                        visit_stmt(st, out);
                    }
                }
                StmtKind::Defer(body) | StmtKind::Proof(body) => {
                    for st in body {
                        visit_stmt(st, out);
                    }
                }
            }
        }
        fn visit_fn(f: &FnDecl, out: &mut HashSet<String>) {
            for p in &f.params {
                if let Param::Regular {
                    default: Some(d), ..
                } = p
                {
                    visit_expr(d, false, out);
                }
            }
            if let Some(body) = &f.body {
                match body {
                    FnBody::Expr(e) => visit_expr(e, false, out),
                    FnBody::Block(stmts) => {
                        for s in stmts {
                            visit_stmt(s, out);
                        }
                    }
                }
            }
        }
        fn visit_items(items: &[Item], out: &mut HashSet<String>) {
            for item in items {
                match &item.kind {
                    ItemKind::Module(m) => visit_items(&m.items, out),
                    ItemKind::Fn(f) => visit_fn(f, out),
                    ItemKind::Impl(im) => {
                        for m in &im.methods {
                            visit_fn(m, out);
                        }
                    }
                    ItemKind::Extend(ex) => {
                        for m in &ex.methods {
                            visit_fn(m, out);
                        }
                    }
                    ItemKind::Trait(tr) => {
                        for m in &tr.methods {
                            visit_fn(m, out);
                        }
                    }
                    ItemKind::Const(c) => visit_expr(&c.value, false, out),
                    _ => {}
                }
            }
        }
        let modules = self.all_modules.clone();
        let mut out = HashSet::new();
        for (_, _, items) in &modules {
            visit_items(items, &mut out);
        }
        self.address_taken_fn_names = out;
    }

    pub(crate) fn fn_uses_fastcc_raw(
        &self,
        llvm_name: &str,
        raw_fn_name: &str,
        owner: Option<&str>,
    ) -> bool {
        if self.opts.opt_level == OptLevel::O0 || !self.fn_metas.contains_key("main") {
            return false;
        }
        if llvm_name == "dm_fn_main" || raw_fn_name == "main" {
            return false;
        }
        if self.exported_fn_syms.contains(llvm_name) || self.c_abi_fn_syms.contains(llvm_name) {
            return false;
        }
        if owner.is_some_and(|o| o.starts_with("__dm_mock_")) {
            return false;
        }
        if self.address_taken_fn_names.contains(raw_fn_name) {
            return false;
        }
        true
    }

    pub(crate) fn fn_uses_fastcc(&self, meta: &FnMeta) -> bool {
        let raw_name = meta
            .analysis_key
            .rsplit_once("::")
            .map(|(_, m)| m)
            .unwrap_or(&meta.analysis_key);
        self.fn_uses_fastcc_raw(&meta.llvm_name, raw_name, meta.is_method_of.as_deref())
    }

    pub(crate) fn llvm_cc_prefix(&self, cc: CallingConv) -> &'static str {
        match cc {
            CallingConv::C => "",
            CallingConv::Stdcall | CallingConv::System => {
                if self.opts.target == TargetArch::X86 && self.opts.target_os == TargetOs::Windows {
                    "x86_stdcallcc "
                } else {
                    ""
                }
            }
        }
    }

    /// On Windows (`x86_64` and `i686`), 1/2/4/8-byte `#[repr(C)]` structs pass and return
    /// by value in an integer register (`i8`/`i16`/`i32`/`i64`) across C ABI boundaries.
    pub(crate) fn win_c_abi_small_struct_int_ty(&self, ty: &CgTy) -> Option<&'static str> {
        if self.opts.target_os != TargetOs::Windows {
            return None;
        }
        let CgTy::Struct(name) = ty else {
            return None;
        };
        let layout = self.structs.get(name)?;
        if !layout.repr_c {
            return None;
        }
        match ty.byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums) {
            1 => Some("i8"),
            2 => Some("i16"),
            4 => Some("i32"),
            8 => Some("i64"),
            _ => None,
        }
    }

    pub(crate) fn fn_cc_prefix(&self, meta: &FnMeta) -> &'static str {
        let c_cc = self.llvm_cc_prefix(meta.calling_conv);
        if !c_cc.is_empty() {
            return c_cc;
        }
        if self.fn_uses_fastcc(meta) {
            "fastcc "
        } else {
            ""
        }
    }

    /// Returns true if `ty` is a small non-droppable flat POD struct eligible for direct
    /// register passing/returning under `fastcc`:
    /// - `<= 16` bytes of scalar fields (e.g. `Node { i32, i32 }`, `HeapEntry { i64, i64 }`, `Vec2`), OR
    /// - homogeneous `Float64` aggregate up to 3 fields (`<= 24B`, e.g. `Vec3`) or
    ///   homogeneous `Float32` aggregate up to 4 fields (`<= 16B`).
    pub(crate) fn is_direct_reg_struct(&self, ty: &CgTy) -> bool {
        let CgTy::Struct(name) = ty else {
            return false;
        };
        if self.drop_impls.contains(name) || self.generic_drop_impls.contains(name) {
            return false;
        }
        let Some(layout) = self.structs.get(name) else {
            return false;
        };
        if layout.repr_c || layout.fields.is_empty() {
            return false;
        }
        let all_scalar = layout.fields.iter().all(|(_, fty)| {
            fty.is_int()
                || fty.is_float()
                || matches!(fty, CgTy::I1 | CgTy::Char | CgTy::Enum(_))
        });
        if !all_scalar {
            return false;
        }
        let bytes = ty.byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums);
        if bytes > 0 && bytes <= 16 {
            return true;
        }
        let all_f64 = layout.fields.iter().all(|(_, fty)| matches!(fty, CgTy::F64));
        if all_f64 && layout.fields.len() <= 3 && bytes <= 24 {
            return true;
        }
        let all_f32 = layout.fields.iter().all(|(_, fty)| matches!(fty, CgTy::F32));
        all_f32 && layout.fields.len() <= 4 && bytes <= 16
    }

    pub(crate) fn fn_uses_direct_reg(&self, meta: &FnMeta) -> bool {
        if !self.fn_uses_fastcc(meta) {
            return false;
        }
        if self.no_direct_reg_fns.contains(&meta.llvm_name) {
            return false;
        }
        if meta.analysis_key == "equals?" || meta.analysis_key.ends_with("::equals?") {
            return false;
        }
        true
    }

    pub(crate) fn is_direct_struct_new_for_ret(&self, expr: &Expr, ret_ty: &CgTy, fctx: &FnEmitCtx) -> bool {
        let CgTy::Struct(ret_sname) = ret_ty else {
            return false;
        };
        let ExprKind::Call { callee, .. } = &expr.kind else {
            return false;
        };
        let ExprKind::FieldAccess { base, field, .. } = &callee.kind else {
            return false;
        };
        if field != "new" {
            return false;
        }
        if let Some(tname) = self.resolve_type_expr_ident(base, Some(fctx)) {
            if tname == *ret_sname
                && self.structs.contains_key(&tname)
                && !self.method_metas.contains_key(&(tname.clone(), "new".to_string()))
            {
                return true;
            }
        }
        false
    }

    pub(crate) fn emit_return_expr(&mut self, expr: &Expr, fctx: &mut FnEmitCtx) -> Val {
        let can_rvo = !fctx.ret_by_val
            && fctx.ret_int_abi_ty.is_none()
            && fctx.inline_ret_stack.is_empty()
            && fctx.task_env_ty.is_none()
            && !(self.opts.runtime_contracts && !fctx.contracts.is_empty())
            && self.is_direct_struct_new_for_ret(expr, &fctx.ret_ty, fctx);
        if can_rvo {
            fctx.rvo_dest = Some("%_ret".to_string());
            let v = self.emit_expr(expr, fctx);
            fctx.rvo_dest = None;
            v
        } else {
            self.emit_expr(expr, fctx)
        }
    }

}
