use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use demantoid_ast::*;
use demantoid_opt::{
    is_safe_assume_expr, rewrite_self_to_ident, split_conjunctions, AssumeBaseTy,
    CalleeEnsuresFact, FnOptInfo, InlineHint, OptLevel, Purity, TargetArch,
};

use crate::*;

impl LlvmCodegen {
    pub(crate) fn emit_item_in_module(
        &mut self,
        item: &Item,
        mod_name: &str,
        is_imported: bool,
    ) -> Result<(), Vec<Diagnostic>> {
        match &item.kind {
            ItemKind::Fn(f) => {
                if gpu_codegen::is_launchable_gpu_kernel(f) {
                    if let Some(compiled) = gpu_codegen::compile_gpu_kernel(f) {
                        let sym_base = sanitize_sym(&compiled.name);
                        let ptx_glob = gpu_codegen::format_llvm_byte_global(
                            &format!("__dm_gpu_ptx_{sym_base}"),
                            &compiled.ptx_bytes,
                        );
                        let hsaco_glob = gpu_codegen::format_llvm_byte_global(
                            &format!("__dm_gpu_hsaco_{sym_base}"),
                            &compiled.hsaco_bytes,
                        );
                        let spv_glob = gpu_codegen::format_llvm_byte_global(
                            &format!("__dm_gpu_spv_{sym_base}"),
                            &compiled.spv_bytes,
                        );
                        self.globals.push_str(&ptx_glob);
                        self.globals.push_str(&hsaco_glob);
                        self.globals.push_str(&spv_glob);
                        self.outlined_fns.push('\n');
                        self.outlined_fns.push_str(&compiled.cpu_fallback_ir);
                        self.outlined_fns.push('\n');
                        self.gpu_kernels.insert(compiled.name.clone(), compiled);
                    }
                    return Ok(());
                }
                if !f.modifiers.is_spec
                    && !Self::fn_has_yield(f)
                    && !self.fn_has_trait_param(f)
                    && f.generics.is_empty()
                {
                    let combined_attrs: Vec<Attribute> = item
                        .attrs
                        .iter()
                        .chain(f.attrs.iter())
                        .cloned()
                        .collect();
                    if f.body.is_none() {
                        if let Some(dsym) = crate::dm_meta_emit::attr_dm_sym(&combined_attrs) {
                            let mut meta = self.build_fn_meta(f, None, Some(&dsym), &HashMap::new());
                            meta.is_c_abi = true;
                            self.emit_dm_sym_declare(&meta);
                        }
                        return Ok(());
                    }
                    let export_dm_attr = crate::dm_meta_emit::attr_export_dm_sym(&combined_attrs);
                    let is_dm_export = export_dm_attr.is_some()
                        || (!is_imported
                            && self.opts.dm_abi
                            && f.modifiers.is_pub
                            && f.name != "main");
                    let ov = if let Some(exp) = combined_attrs
                        .iter()
                        .find(|a| a.name == "export")
                        .and_then(|a| a.args.iter().find(|arg| !arg.contains(':')))
                    {
                        Some(exp.clone())
                    } else if let Some(Some(exp_dm)) = export_dm_attr {
                        Some(exp_dm)
                    } else if is_dm_export {
                        Some(crate::dm_meta_emit::canonical_dm_fn_sym(mod_name, &f.name))
                    } else if let Some(ea) = combined_attrs.iter().find(|a| a.name == "entry") {
                        Some(
                            ea.args
                                .first()
                                .cloned()
                                .unwrap_or_else(|| "_start".to_string()),
                        )
                    } else if is_imported && f.name != "main" {
                        Some(format!(
                            "dm_mod_{}__{}",
                            sanitize_sym(mod_name),
                            sanitize_sym(&f.name)
                        ))
                    } else {
                        None
                    };
                    if let Some(mv_attr) = item.attrs.iter().find(|a| a.name == "multiversion") {
                        self.emit_multiversion_fn(f, &mv_attr.args, None, ov.as_deref(), &HashMap::new())?;
                    } else {
                        let tf = self.extract_target_features_from_attrs(&item.attrs);
                        let mut f_with_attrs = f.clone();
                        f_with_attrs.attrs = combined_attrs;
                        self.emit_fn_decl_with_features(&f_with_attrs, None, ov.as_deref(), &HashMap::new(), &tf)?;
                    }
                }
            }
            ItemKind::Impl(im) => {
                let raw_target = self.type_ident(&im.target_ty);
                let target = Self::canonical_builtin_target(&raw_target).to_string();
                if !im.generics.is_empty()
                    || self.generic_structs.contains_key(&target)
                    || (!self.structs.contains_key(&target)
                        && !self.enums.contains_key(&target)
                        && !self.payload_enums.contains_key(&target)
                        && !self.type_aliases.contains_key(&target)
                        && !Self::is_builtin_impl_target(&target))
                {
                    return Ok(());
                }
                for m in &im.methods {
                    if !m.modifiers.is_spec && !Self::fn_has_yield(m) {
                        if m.body.is_none() {
                            if let Some(dsym) = crate::dm_meta_emit::attr_dm_sym(&m.attrs) {
                                let mut meta = self.build_fn_meta(
                                    m,
                                    Some(&target),
                                    Some(&dsym),
                                    &HashMap::new(),
                                );
                                meta.is_c_abi = true;
                                self.emit_dm_sym_declare(&meta);
                            }
                            continue;
                        }
                        let ov = self
                            .method_metas
                            .get(&(target.clone(), m.name.clone()))
                            .map(|meta| meta.llvm_name.clone());
                        let sym = ov
                            .clone()
                            .unwrap_or_else(|| format!("dm_{target}__{}", sanitize_sym(&m.name)));
                        if self.monomorphized.insert(sym) {
                            self.emit_fn_decl(m, Some(&target), ov.as_deref(), &HashMap::new())?;
                        }
                    }
                }
                // Emit non-overridden non-yielding default trait methods
                if let Some(ref tr_ty) = im.trait_ty {
                    if im.via.is_none() {
                        let tr_name = self.type_ident(tr_ty);
                        if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                            let tr_subst =
                                self.compute_trait_subst(&tr_decl, tr_ty, &HashMap::new());
                            let saved_mod = self.current_module.clone();
                            if let Some(tmod) = self.trait_modules.get(&tr_name).cloned() {
                                self.current_module = tmod;
                            }
                            for dm in &tr_decl.methods {
                                if dm.body.is_none() || Self::fn_has_yield(dm) {
                                    continue;
                                }
                                if im.methods.iter().any(|m| m.name == dm.name) {
                                    continue;
                                }
                                let sym = format!("dm_{target}__{}", sanitize_sym(&dm.name));
                                if self.monomorphized.insert(sym) {
                                    self.emit_fn_decl(dm, Some(&target), None, &tr_subst)?;
                                }
                            }
                            self.current_module = saved_mod;
                        }
                    }
                }
                // Synthesize `impl Trait for Struct via @field` forwarding methods!
                if let (Some(tr_ty), Some(ImplVia::Field(field_name))) = (&im.trait_ty, &im.via) {
                    let tr_name = self.type_ident(tr_ty);
                    if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                        for tm in &tr_decl.methods {
                            self.emit_delegated_method(&target, &tm.name, field_name)?;
                        }
                    }
                }
                // Synthesize `delegate :m1, :m2 to: @field` forwarding methods!
                for d in &im.delegates {
                    for mname in &d.methods {
                        self.emit_delegated_method(&target, mname, &d.target_field)?;
                    }
                }
            }
            ItemKind::Extend(ex) => {
                let raw_target = self.type_ident(&ex.target_ty);
                let target = Self::canonical_builtin_target(&raw_target).to_string();
                if self.generic_structs.contains_key(&target)
                    || (!self.structs.contains_key(&target)
                        && !self.enums.contains_key(&target)
                        && !self.payload_enums.contains_key(&target)
                        && !self.type_aliases.contains_key(&target)
                        && !Self::is_builtin_impl_target(&target))
                {
                    return Ok(());
                }
                for m in &ex.methods {
                    if !m.modifiers.is_spec && m.body.is_some() && !Self::fn_has_yield(m) {
                        let sym = format!("dm_{target}__{}", sanitize_sym(&m.name));
                        if self.monomorphized.insert(sym) {
                            self.emit_fn_decl(m, Some(&target), None, &HashMap::new())?;
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn emit_delegated_method(
        &mut self,
        owner: &str,
        method_name: &str,
        field_name: &str,
    ) -> Result<(), Vec<Diagnostic>> {
        let Some(layout) = self.structs.get(owner).cloned() else {
            return Ok(());
        };
        let Some((fidx, (_, CgTy::Struct(field_ty)))) = layout
            .fields
            .iter()
            .enumerate()
            .find(|(_, (n, _))| n == field_name)
        else {
            return Ok(());
        };
        let Some(target_meta) = self
            .method_metas
            .get(&(field_ty.clone(), method_name.to_string()))
            .cloned()
        else {
            return Ok(());
        };

        let wrapper_name = format!("dm_{owner}__{}", sanitize_sym(method_name));
        self.tmp_counter = 0;
        self.lbl_counter = 0;
        self.sym_to_module
            .insert(wrapper_name.clone(), self.current_module.clone());
        if self.current_module == self.root_module {
            self.root_fn_syms.insert(wrapper_name.clone());
        }
        let mut sig_params = Vec::new();
        let mut call_args = Vec::new();

        if target_meta.ret.is_aggregate() {
            if self.opts.opt_level != OptLevel::O0 {
                sig_params.push("ptr noalias nonnull %_ret".to_string());
            } else {
                sig_params.push("ptr %_ret".to_string());
            }
            call_args.push("ptr %_ret".to_string());
        }
        sig_params.push("ptr %self".to_string());
        call_args.push("ptr %field_ptr".to_string());

        for (i, (mode, _, pty)) in target_meta.params.iter().enumerate() {
            let pname = format!("%p{i}");
            if pty.is_aggregate() || *mode == ParamMode::Mut {
                sig_params.push(format!("ptr {pname}"));
                call_args.push(format!("ptr {pname}"));
            } else {
                let lt = pty.llvm_name(self.opts.target);
                sig_params.push(format!("{lt} {pname}"));
                call_args.push(format!("{lt} {pname}"));
            }
        }

        let ret_ll = if target_meta.ret.is_aggregate() {
            "void".to_string()
        } else {
            target_meta.ret.llvm_name(self.opts.target)
        };

        let linkage = if self.opts.opt_level != OptLevel::O0 && self.fn_metas.contains_key("main") {
            "internal "
        } else {
            ""
        };
        let attrs = if self.opts.opt_level != OptLevel::O0 && !self.opts.opt_level.is_size() {
            "#0 inlinehint"
        } else {
            "#0"
        };

        let wrapper_cc = if self.fn_uses_fastcc_raw(&wrapper_name, method_name, Some(owner)) {
            "fastcc "
        } else {
            ""
        };
        let target_cc = self.fn_cc_prefix(&target_meta);

        writeln!(
            self.body_ir,
            "\ndefine {linkage}{wrapper_cc}{ret_ll} @{wrapper_name}({}) {attrs} {{",
            sig_params.join(", ")
        )
        .unwrap();
        writeln!(self.body_ir, "entry:").unwrap();
        let llvm_fidx = self
            .structs
            .get(owner)
            .map(|s| s.llvm_field_idx(fidx))
            .unwrap_or(fidx);
        writeln!(
            self.body_ir,
            "  %field_ptr = getelementptr inbounds %struct.{owner}, ptr %self, i32 0, i32 {llvm_fidx}"
        )
        .unwrap();
        if ret_ll == "void" {
            writeln!(
                self.body_ir,
                "  call {target_cc}void @{}({})",
                target_meta.llvm_name,
                call_args.join(", ")
            )
            .unwrap();
            writeln!(self.body_ir, "  ret void").unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  %res = call {target_cc}{ret_ll} @{}({})",
                target_meta.llvm_name,
                call_args.join(", ")
            )
            .unwrap();
            writeln!(self.body_ir, "  ret {ret_ll} %res").unwrap();
        }
        writeln!(self.body_ir, "}}").unwrap();
        Ok(())
    }

    pub(crate) fn cgty_to_assume_base_ty(ty: &CgTy) -> AssumeBaseTy {
        match ty {
            CgTy::Struct(name) => AssumeBaseTy::Struct(name.clone()),
            CgTy::DmArray(_)
            | CgTy::FixedArray(_, _)
            | CgTy::DmStr
            | CgTy::DmString
            | CgTy::DmBytes => AssumeBaseTy::AggregateWithLen,
            _ => AssumeBaseTy::Other,
        }
    }

    /// Returns `Some((size, align))` ONLY when the exact C/LLVM layout of `ty` is known
    /// (with `size > 0` and power-of-two `align >= 1`), NEVER falling back to guessed sizes!
    pub(crate) fn exact_byte_size_and_align(&self, ty: &CgTy) -> Option<(usize, usize)> {
        let p = self.opts.target.ptr_bytes();
        let (sz, al) = match ty {
            CgTy::Void => return None,
            CgTy::I1 | CgTy::I8 | CgTy::U8 | CgTy::F8E4M3 | CgTy::F8E5M2 | CgTy::F4E2M1 | CgTy::F4x2 => (1, 1),
            CgTy::I16 | CgTy::U16 | CgTy::F16 | CgTy::BF16 => (2, 2),
            CgTy::I32 | CgTy::U32 | CgTy::Char | CgTy::F32 | CgTy::Enum(_) => (4, 4),
            CgTy::I64 | CgTy::U64 | CgTy::F64 | CgTy::BitOnesIter | CgTy::MockHandle(_) => {
                let a = self.opts.target_spec().i64_align();
                (8, a)
            }
            CgTy::I128 | CgTy::U128 => (16, 16),
            CgTy::SimdVec(elem, n) => {
                let (es, _) = if matches!(elem.as_ref(), CgTy::I1) {
                    (1, 1)
                } else {
                    self.exact_byte_size_and_align(elem)?
                };
                let sz = if matches!(elem.as_ref(), CgTy::I1) {
                    (*n).div_ceil(8).max(1)
                } else {
                    es.checked_mul(*n)?
                };
                (sz, sz.next_power_of_two().clamp(1, 64))
            }
            CgTy::RawPtr | CgTy::Fn { .. } | CgTy::DmRegion | CgTy::DmShared(_) | CgTy::Box(_) | CgTy::TaskScope => (p, p),
            CgTy::TaskHandle(_) => (p * 2, p),
            CgTy::DmString => (p * 3, p),
            CgTy::DmStr | CgTy::DmBytes | CgTy::GpuSlice(_) => (p * 2, p),
            CgTy::DmArray(_) => (p * 4, p),
            CgTy::DmPool(_) => (p * 5, p),
            CgTy::PoolCursor(_) => (p + 8, p),
            CgTy::DmHandle(_) => (8, 4),
            CgTy::Struct(name) => {
                let layout = self.structs.get(name)?;
                (layout.size, layout.align)
            }
            CgTy::PayloadEnum(name) => {
                let layout = self.payload_enums.get(name)?;
                (layout.total_size, layout.total_align)
            }
            CgTy::FixedArray(elem, n) => {
                if *n == 0 {
                    return None;
                }
                let (es, ea) = if matches!(elem.as_ref(), CgTy::Void) {
                    (1, 1)
                } else {
                    self.exact_byte_size_and_align(elem)?
                };
                (es.checked_mul(*n)?, ea)
            }
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::I1) => (1, 1),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Enum(_)) => (4, 4),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Box(_)) => (p, p),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::DmHandle(_)) => (8, 4),
            CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::PoolCursor(_)) => (p + 8, p),
            CgTy::Option(inner) => {
                let (s, a) = if matches!(inner.as_ref(), CgTy::Void) {
                    (1, 1)
                } else {
                    self.exact_byte_size_and_align(inner)?
                };
                let off = (1 + a - 1) & !(a - 1);
                (((off + s) + a - 1) & !(a - 1), a)
            }
            CgTy::Result(ok, err) => {
                let (ok_s, ok_a) = if matches!(ok.as_ref(), CgTy::Void) {
                    (1, 1)
                } else {
                    self.exact_byte_size_and_align(ok)?
                };
                let (err_s, err_a) = if matches!(err.as_ref(), CgTy::Void) {
                    (1, 1)
                } else {
                    self.exact_byte_size_and_align(err)?
                };
                let payload_bytes = ok_s.max(err_s).max(1);
                let max_a = ok_a.max(err_a).max(1);
                let (unit_bytes, unit_align) = if max_a >= 16 {
                    (16usize, 16usize)
                } else if max_a >= 8 && self.opts.target_spec().i64_align() >= 8 {
                    (8usize, 8usize)
                } else if max_a >= 4 {
                    (4usize, 4usize)
                } else if max_a >= 2 {
                    (2usize, 2usize)
                } else {
                    (1usize, 1usize)
                };
                let unit_count = payload_bytes.div_ceil(unit_bytes).max(1);
                let payload_off = (1 + unit_align - 1) & !(unit_align - 1);
                let final_align = max_a.max(unit_align);
                let total_size =
                    ((payload_off + unit_count * unit_bytes) + final_align - 1) & !(final_align - 1);
                (total_size, final_align)
            }
            CgTy::Tuple(elems) => {
                let mut offset = 0usize;
                let mut max_align = 1usize;
                for e in elems {
                    let (s, a) = if matches!(e, CgTy::Void) {
                        (1, 1)
                    } else {
                        self.exact_byte_size_and_align(e)?
                    };
                    offset = (offset + a - 1) & !(a - 1);
                    offset += s;
                    max_align = max_align.max(a);
                }
                if offset == 0 {
                    (1, 1)
                } else {
                    ((offset + max_align - 1) & !(max_align - 1), max_align)
                }
            }
            CgTy::Expectation(inner) => self.exact_byte_size_and_align(inner)?,
        };
        if sz > 0 && al >= 1 && al.is_power_of_two() {
            Some((sz, al))
        } else {
            None
        }
    }

    pub(crate) fn ptr_deref_align_attrs(&self, ty: &CgTy) -> String {
        if let Some((sz, al)) = self.exact_byte_size_and_align(ty) {
            format!("nonnull dereferenceable({sz}) align {al}")
        } else {
            "nonnull".to_string()
        }
    }

    pub(crate) fn emit_assume_i1(&mut self, val: &Val) {
        let ci1 = self.coerce_to_i1(val);
        writeln!(self.body_ir, "  call void @llvm.assume(i1 {})", ci1.reg).unwrap();
        self.stats.assumes_emitted += 1;
    }

    pub(crate) fn emit_callee_ensures_assumes(
        &mut self,
        fact: &CalleeEnsuresFact,
        ret_val: &Val,
        param_vals: &[(ParamMode, String, Val)],
    ) {
        if self.opts.runtime_contracts
            || self.opts.retain_guards
            || self.opts.opt_level.llvm_numeric() < 2
            || fact.ensures_exprs.is_empty()
        {
            return;
        }

        let mut tmp_ctx = FnEmitCtx {
            fn_name: String::new(),
            llvm_name: String::new(),
            is_tail_recursive: false,
            is_verified: false,
            in_trusted_block: false,
            saturating_mode: false,
            active_cpu_features: Vec::new(),
            task_env_ty: None,
            immutable_param_bounds: HashMap::new(),
            owner: None,
            ret_ty: ret_val.ty.clone(),
            ret_binding: fact.ret_binding.clone(),
            locals: HashMap::new(),
            old_snapshots: HashMap::new(),
            contracts: Vec::new(),
            defers: Vec::new(),
            drop_scopes: vec![Vec::new()],
            task_scopes: Vec::new(),
            in_io_scope: false,
            lock_guards: Vec::new(),
            loop_stack: Vec::new(),
            yield_stack: Vec::new(),
            inline_ret_stack: Vec::new(),
            narrowed_option_origins: HashMap::new(),
            terminated: false,
            subst: HashMap::new(),
            expected_ty: None,
            mock_builders: HashMap::new(),
            coalesced_array_bounds: HashMap::new(),
            unchecked_arrays: HashMap::new(),
            unchecked_push_arrays: HashMap::new(),
            in_versioned_loop: false,
            in_assume_guarded_loop: false,
            ret_by_val: false,
            ret_int_abi_ty: None,
            rvo_dest: None,
            allow_verified_opts: false,
            verified_in_bounds: HashSet::new(),
            stack_promoted_arrays: HashMap::new(),
            active_stack_promoted_arrays: HashSet::new(),
            container_alloc_hints: HashMap::new(),
            mut_params: HashSet::new(),
        };

        if !matches!(ret_val.ty, CgTy::Void) {
            let rslot = if ret_val.ty.is_aggregate() {
                LocalSlot {
                    ptr: ret_val.reg.clone(),
                    ty: ret_val.ty.clone(),
                }
            } else {
                self.store_to_slot(ret_val)
            };
            tmp_ctx
                .locals
                .insert(fact.ret_binding.clone(), rslot.clone());
            tmp_ctx.locals.insert("result".to_string(), rslot);
        }

        for (mode, pname, aval) in param_vals {
            if *mode == ParamMode::Mut {
                continue;
            }
            if matches!(aval.ty, CgTy::Void) {
                continue;
            }
            let slot = if aval.ty.is_aggregate() {
                LocalSlot {
                    ptr: aval.reg.clone(),
                    ty: aval.ty.clone(),
                }
            } else {
                self.store_to_slot(aval)
            };
            tmp_ctx.locals.insert(pname.clone(), slot);
        }

        let allowed_types: HashMap<String, AssumeBaseTy> = tmp_ctx
            .locals
            .iter()
            .map(|(k, s)| (k.clone(), Self::cgty_to_assume_base_ty(&s.ty)))
            .collect();
        let const_names: HashSet<String> = self.consts.keys().cloned().collect();

        for expr in &fact.ensures_exprs {
            if is_safe_assume_expr(
                expr,
                &allowed_types,
                &self.analysis.struct_field_types,
                &const_names,
                &self.analysis.spec_fns,
            ) {
                let v = self.emit_expr(expr, &mut tmp_ctx);
                if !tmp_ctx.terminated {
                    self.emit_assume_i1(&v);
                    self.stats.callee_ensures_assumed += 1;
                }
            }
        }
    }

    pub(crate) fn extract_target_features_from_attrs(&self, attrs: &[Attribute]) -> Vec<String> {
        let mut feats = Vec::new();
        for a in attrs {
            if a.name == "target_feature" {
                for raw in &a.args {
                    for part in raw.split(',') {
                        let p = part.trim();
                        if !p.is_empty() {
                            feats.push(p.to_string());
                        }
                    }
                }
            }
        }
        feats
    }

    pub(crate) fn arch_matches_target(&self, arch: &str) -> bool {
        matches!(
            (self.opts.target, arch.trim().to_ascii_lowercase().as_str()),
            (TargetArch::X86_64, "x86_64" | "x86-64" | "amd64")
                | (TargetArch::Arm64, "aarch64" | "arm64")
        )
    }

    pub(crate) fn emit_multiversion_fn(
        &mut self,
        f: &FnDecl,
        specs: &[String],
        owner: Option<&str>,
        override_name: Option<&str>,
        subst: &HashMap<String, CgTy>,
    ) -> Result<(), Vec<Diagnostic>> {
        let meta = self.build_fn_meta(f, owner, override_name, subst);
        // Reset per-function SSA/label/helper counters so each emitted function's LLVM IR
        // is position-independent and deterministic for incremental fragment caching.
        self.tmp_counter = 0;
        self.lbl_counter = 0;
        self.lambda_counter = 0;
        self.task_counter = 0;
        self.par_counter = 0;
        self.sym_to_module
            .insert(meta.llvm_name.clone(), self.current_module.clone());
        if self.current_module == self.root_module {
            self.root_fn_syms.insert(meta.llvm_name.clone());
        }
        let base_sym = format!("{}__mv_base", meta.llvm_name);
        self.no_direct_reg_fns.insert(meta.llvm_name.clone());
        self.no_direct_reg_fns.insert(base_sym.clone());
        self.emit_fn_decl_with_features(f, owner, Some(&base_sym), subst, &[])?;

        // Collect target-matching variants: (clone_sym, bitmask, feature_names)
        let mut variants: Vec<(String, u64)> = Vec::new();
        for (idx, raw_spec) in specs.iter().enumerate() {
            let (arch_str, feat_csv) = match raw_spec.split_once(':') {
                Some((a, rest)) => (a.trim(), rest.trim()),
                None => (self.opts.target.as_cfg_str(), raw_spec.trim()),
            };
            if !self.arch_matches_target(arch_str) {
                continue;
            }
            let mut feat_names = Vec::new();
            let mut mask = 0u64;
            let mut valid = true;
            for part in feat_csv.split(',') {
                let p = part.trim();
                if p.is_empty() {
                    continue;
                }
                if let Some(bit) = cpu_feature_bit(arch_str, p) {
                    mask |= bit;
                    feat_names.push(p.to_string());
                } else {
                    valid = false;
                }
            }
            if !valid || feat_names.is_empty() {
                continue;
            }
            let clone_sym = format!("{}__mv_{idx}", meta.llvm_name);
            self.no_direct_reg_fns.insert(clone_sym.clone());
            self.emit_fn_decl_with_features(f, owner, Some(&clone_sym), subst, &feat_names)?;
            variants.push((clone_sym, mask));
        }

        // Emit dispatcher function at `meta.llvm_name`
        let ret_is_agg = meta.ret.is_aggregate();
        let ret_ll = if ret_is_agg || matches!(meta.ret, CgTy::Void) {
            "void".to_string()
        } else {
            meta.ret.llvm_name(self.opts.target)
        };
        let mut sig_parts = Vec::new();
        let mut call_args = Vec::new();
        let mut simd_spills: Vec<(String, String)> = Vec::new();
        if ret_is_agg {
            sig_parts.push("ptr %_ret".to_string());
            call_args.push("ptr %_ret".to_string());
        }
        if owner.is_some() {
            sig_parts.push("ptr %self".to_string());
            call_args.push("ptr %self".to_string());
        }
        for (mode, pname, pty) in &meta.params {
            if pty.is_aggregate() || *mode == ParamMode::Mut {
                sig_parts.push(format!("ptr %arg_{pname}"));
                call_args.push(format!("ptr %arg_{pname}"));
            } else if matches!(pty, CgTy::SimdVec(_, _)) {
                // Pass SIMD vectors to feature-specialized `__mv_*` clones via stack pointer so
                // mismatched caller/callee target-features (e.g. baseline SSE2 -> AVX2 ymm regs)
                // never hit an x86-64 vector register ABI mismatch.
                let ll = pty.llvm_name(self.opts.target);
                sig_parts.push(format!("{ll} %arg_{pname}"));
                simd_spills.push((pname.clone(), ll));
                call_args.push(format!("ptr %_mv_p_{pname}"));
            } else {
                let ll = pty.llvm_name(self.opts.target);
                sig_parts.push(format!("{ll} %arg_{pname}"));
                call_args.push(format!("{ll} %arg_{pname}"));
            }
        }
        let linkage = if self.opts.opt_level != OptLevel::O0 && self.fn_metas.contains_key("main") {
            "internal "
        } else {
            ""
        };
        let mv_cc = self.fn_cc_prefix(&meta);
        writeln!(
            self.body_ir,
            "\ndefine {linkage}{mv_cc}{ret_ll} @{}({}) #0 {{",
            meta.llvm_name,
            sig_parts.join(", ")
        )
        .unwrap();
        writeln!(self.body_ir, "entry:").unwrap();
        for (pname, ll) in &simd_spills {
            writeln!(self.body_ir, "  %_mv_p_{pname} = alloca {ll}").unwrap();
            writeln!(
                self.body_ir,
                "  store {ll} %arg_{pname}, ptr %_mv_p_{pname}"
            )
            .unwrap();
        }
        let call_args_str = call_args.join(", ");
        for (idx, (clone_sym, mask)) in variants.iter().enumerate() {
            let hit_lbl = format!("mv_hit_{idx}");
            let next_lbl = format!("mv_next_{idx}");
            let ok = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {ok} = call zeroext i1 @dm_cpu_mask_matches(i64 {mask})"
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {ok}, label %{hit_lbl}, label %{next_lbl}"
            )
            .unwrap();
            writeln!(self.body_ir, "{hit_lbl}:").unwrap();
            if ret_ll == "void" {
                writeln!(self.body_ir, "  call {mv_cc}void @{clone_sym}({call_args_str})").unwrap();
                writeln!(self.body_ir, "  ret void").unwrap();
            } else {
                let rv = self.fresh_tmp();
                writeln!(self.body_ir, "  {rv} = call {mv_cc}{ret_ll} @{clone_sym}({call_args_str})")
                    .unwrap();
                writeln!(self.body_ir, "  ret {ret_ll} {rv}").unwrap();
            }
            writeln!(self.body_ir, "{next_lbl}:").unwrap();
        }
        if ret_ll == "void" {
            writeln!(self.body_ir, "  call {mv_cc}void @{base_sym}({call_args_str})").unwrap();
            writeln!(self.body_ir, "  ret void").unwrap();
        } else {
            let rv = self.fresh_tmp();
            writeln!(self.body_ir, "  {rv} = call {mv_cc}{ret_ll} @{base_sym}({call_args_str})").unwrap();
            writeln!(self.body_ir, "  ret {ret_ll} {rv}").unwrap();
        }
        writeln!(self.body_ir, "}}").unwrap();
        Ok(())
    }

    pub(crate) fn emit_fn_decl(
        &mut self,
        f: &FnDecl,
        owner: Option<&str>,
        override_name: Option<&str>,
        subst: &HashMap<String, CgTy>,
    ) -> Result<(), Vec<Diagnostic>> {
        self.emit_fn_decl_with_features(f, owner, override_name, subst, &[])
    }

    pub(crate) fn emit_fn_decl_with_features(
        &mut self,
        f: &FnDecl,
        owner: Option<&str>,
        override_name: Option<&str>,
        subst: &HashMap<String, CgTy>,
        target_features: &[String],
    ) -> Result<(), Vec<Diagnostic>> {
        let meta = self.build_fn_meta(f, owner, override_name, subst);
        // Reset per-function SSA/label/helper counters so each emitted function's LLVM IR
        // is position-independent and deterministic for incremental fragment caching.
        self.tmp_counter = 0;
        self.lbl_counter = 0;
        self.lambda_counter = 0;
        self.task_counter = 0;
        self.par_counter = 0;
        self.sym_to_module
            .insert(meta.llvm_name.clone(), self.current_module.clone());
        if self.current_module == self.root_module {
            self.root_fn_syms.insert(meta.llvm_name.clone());
        }
        let ret_is_agg = meta.ret.is_aggregate();
        let fn_key = owner
            .map(|o| format!("{o}::{}", f.name))
            .unwrap_or_else(|| f.name.clone());
        let owner_origin = owner.and_then(|o| self.struct_generics_origin.get(o).cloned());
        let orig_fn_key = match (&owner_origin, owner) {
            (Some((orig_o, _)), _) => format!("{orig_o}::{}", f.name),
            (None, Some(o)) => format!("{o}::{}", f.name),
            (None, None) => f.name.clone(),
        };
        // Soundness guard (UB #5): monomorphized generic functions/methods MUST NOT inherit
        // `nofree`, `memory(none)`/`memory(read)`, `nosync`, `willreturn`, or `readonly` when
        // any substituted type parameter is droppable (e.g. `String`, `Array`, `impl Drop`).
        // When all substituted type parameters are non-droppable Copy types, `drop(T)` is a
        // compile-time no-op so those template attributes are sound; even for droppable
        // instantiations, `self_nonnull` and `InlineHint` remain sound.
        let is_generic_or_mono = !subst.is_empty()
            || !f.generics.is_empty()
            || self.fn_has_trait_param(f)
            || owner_origin.is_some();
        let is_mocked_fn = self
            .mocked_target_key_for_fn(f, owner, owner.is_some())
            .is_some();
        let opt_info: Option<FnOptInfo> = if is_mocked_fn {
            None
        } else if !is_generic_or_mono {
            self.analysis.fn_info.get(&fn_key).cloned()
        } else if self.fn_has_trait_param(f) {
            None
        } else {
            let mut any_subst_droppable = subst
                .iter()
                .any(|(k, t)| k != "Self" && self.is_droppable(t));
            if !any_subst_droppable {
                if let Some((_, ref struct_subst)) = owner_origin {
                    any_subst_droppable = struct_subst
                        .iter()
                        .any(|(k, t)| k != "Self" && self.is_droppable(t));
                }
            }
            let base_opt = if any_subst_droppable {
                self.analysis.fn_info.get(&orig_fn_key).cloned()
            } else {
                self.analysis
                    .copy_mono_fn_info
                    .get(&orig_fn_key)
                    .or_else(|| self.analysis.fn_info.get(&orig_fn_key))
                    .cloned()
            };
            base_opt.map(|mut info| {
                info.noalias_mut_params.clear();
                info.param_bounds.clear();
                info.ret_bound = None;
                info.param_refinements.clear();
                if any_subst_droppable {
                    info.purity = Purity::Impure;
                    info.will_return = false;
                    info.is_nofree = false;
                    info.is_nosync = false;
                    info.readonly_params.clear();
                    info.self_noalias = false;
                    info.self_non_capturing = false;
                    info.non_capturing_params.clear();
                    if info.inline_hint == InlineHint::AlwaysInline {
                        info.inline_hint = InlineHint::InlineHint;
                    }
                }
                info
            })
        };
        let opt_enabled = self.opts.opt_level != OptLevel::O0;
        let use_fastcc = self.fn_uses_fastcc(&meta);
        let use_direct_reg = self.fn_uses_direct_reg(&meta);
        let is_win_c_abi = meta.is_c_abi && self.opts.target_os == TargetOs::Windows;
        let ret_int_abi_ty = if is_win_c_abi {
            self.win_c_abi_small_struct_int_ty(&meta.ret)
        } else {
            None
        };
        let ret_by_val = use_direct_reg && self.is_direct_reg_struct(&meta.ret);
        let ret_uses_sret = ret_is_agg && !ret_by_val && ret_int_abi_ty.is_none();
        let ret_uses_c_sret_attr =
            is_win_c_abi && ret_uses_sret && matches!(meta.ret, CgTy::Struct(_));
        let is_verified = f.modifiers.is_verified && f.modifiers.trusted_reason.is_none();
        let allow_verified_opts = !is_generic_or_mono
            && is_verified
            && !self.opts.runtime_contracts
            && !self.opts.retain_guards
            && self.opts.opt_level.llvm_numeric() >= 2;

        let ret_ll = if ret_uses_sret || matches!(meta.ret, CgTy::Void) {
            "void".to_string()
        } else if let Some(int_ty) = ret_int_abi_ty {
            if opt_enabled {
                format!("noundef {int_ty}")
            } else {
                int_ty.to_string()
            }
        } else if ret_by_val {
            meta.ret.llvm_name(self.opts.target)
        } else {
            let base_ll = meta.ret.llvm_name(self.opts.target);
            if opt_enabled {
                let mut ret_prefix = String::from("noundef ");
                if allow_verified_opts && meta.ret.is_int() {
                    if let Some((bits, lo, hi)) = opt_info
                        .as_ref()
                        .and_then(|i| i.ret_bound.as_ref())
                        .and_then(|b| b.to_llvm_range())
                    {
                        if bits == meta.ret.int_bits() {
                            write!(ret_prefix, "range(i{bits} {lo}, {hi}) ").unwrap();
                            self.stats.range_attrs_emitted += 1;
                        }
                    }
                }
                format!("{ret_prefix}{base_ll}")
            } else {
                base_ll
            }
        };

        let has_rt_contracts = self.opts.runtime_contracts && !f.contracts.is_empty();
        let self_nonnull = opt_info.as_ref().is_some_and(|i| i.self_nonnull);

        let mut sig_parts = Vec::new();
        if ret_uses_sret {
            let sret_clause = if ret_uses_c_sret_attr {
                format!("sret({}) ", meta.ret.llvm_name(self.opts.target))
            } else {
                String::new()
            };
            if opt_enabled {
                let da = self.ptr_deref_align_attrs(&meta.ret);
                let sz = meta.ret.byte_size(
                    self.opts.target_spec(),
                    &self.structs,
                    &self.payload_enums,
                );
                if sz > 0 {
                    sig_parts.push(format!(
                        "ptr {sret_clause}noalias noundef writable captures(none) initializes((0, {sz})) {da} %_ret"
                    ));
                } else {
                    sig_parts.push(format!(
                        "ptr {sret_clause}noalias noundef writable captures(none) {da} %_ret"
                    ));
                }
                self.stats.deref_nonnull_params += 1;
            } else if ret_uses_c_sret_attr {
                sig_parts.push(format!("ptr {sret_clause}%_ret"));
            } else {
                sig_parts.push("ptr %_ret".to_string());
            }
        }
        if let Some(o) = owner {
            if opt_enabled {
                if self_nonnull {
                    let sty = self.owner_cgty(o);
                    let da = self.ptr_deref_align_attrs(&sty);
                    let mut attrs = Vec::new();
                    if !has_rt_contracts && opt_info.as_ref().is_some_and(|i| i.self_noalias) {
                        attrs.push("noalias".to_string());
                    }
                    if !has_rt_contracts
                        && opt_info
                            .as_ref()
                            .is_some_and(|i| i.purity == Purity::ReadOnly)
                    {
                        attrs.push("readonly".to_string());
                    } else {
                        attrs.push("writable".to_string());
                    }
                    if !has_rt_contracts
                        && opt_info.as_ref().is_some_and(|i| i.self_non_capturing)
                    {
                        attrs.push("captures(none)".to_string());
                    }
                    attrs.push("noundef".to_string());
                    attrs.push(da);
                    sig_parts.push(format!("ptr {} %self", attrs.join(" ")));
                    self.stats.deref_nonnull_params += 1;
                } else {
                    sig_parts.push("ptr noundef %self".to_string());
                }
            } else {
                sig_parts.push("ptr %self".to_string());
            }
        }
        let is_mv_clone = override_name.is_some_and(|n| n.contains("__mv_"));
        for (mode, pname, pty) in &meta.params {
            let param_int_abi_ty = if is_win_c_abi && *mode != ParamMode::Mut {
                self.win_c_abi_small_struct_int_ty(pty)
            } else {
                None
            };
            let param_by_val =
                use_direct_reg && *mode != ParamMode::Mut && self.is_direct_reg_struct(pty);
            let mv_simd_ptr = is_mv_clone && matches!(pty, CgTy::SimdVec(_, _));
            if let Some(int_ty) = param_int_abi_ty {
                if opt_enabled {
                    sig_parts.push(format!("{int_ty} noundef %arg_{pname}"));
                } else {
                    sig_parts.push(format!("{int_ty} %arg_{pname}"));
                }
            } else if param_by_val {
                sig_parts.push(format!("{} %arg_{pname}", pty.llvm_name(self.opts.target)));
            } else if pty.is_aggregate() || *mode == ParamMode::Mut || mv_simd_ptr {
                if opt_enabled {
                    let mut attrs = Vec::new();
                    if *mode == ParamMode::Mut {
                        if opt_info
                            .as_ref()
                            .is_some_and(|i| i.noalias_mut_params.contains(pname))
                        {
                            attrs.push("noalias".to_string());
                        }
                        attrs.push("writable".to_string());
                    } else if *mode == ParamMode::Borrow
                        && pty.is_aggregate()
                        && opt_info
                            .as_ref()
                            .is_some_and(|i| i.readonly_params.contains(pname))
                    {
                        if opt_info.as_ref().is_some_and(|i| {
                            !has_rt_contracts
                                && matches!(i.purity, Purity::Pure | Purity::ReadOnly)
                                && i.is_nofree
                                && i.is_nosync
                        }) {
                            attrs.push("noalias".to_string());
                        }
                        attrs.push("readonly".to_string());
                    }
                    if !has_rt_contracts
                        && opt_info
                            .as_ref()
                            .is_some_and(|i| i.is_param_non_capturing(pname))
                    {
                        attrs.push("captures(none)".to_string());
                    }
                    attrs.push("noundef".to_string());
                    attrs.push(self.ptr_deref_align_attrs(pty));
                    self.stats.deref_nonnull_params += 1;
                    sig_parts.push(format!("ptr {} %arg_{pname}", attrs.join(" ")));
                } else {
                    sig_parts.push(format!("ptr %arg_{pname}"));
                }
            } else if opt_enabled {
                let mut pattrs = String::from("noundef");
                if allow_verified_opts && pty.is_int() {
                    if let Some((bits, lo, hi)) = opt_info
                        .as_ref()
                        .and_then(|i| i.param_bounds.get(pname))
                        .and_then(|b| b.to_llvm_range())
                    {
                        if bits == pty.int_bits() {
                            write!(pattrs, " range(i{bits} {lo}, {hi})").unwrap();
                            self.stats.range_attrs_emitted += 1;
                        }
                    }
                }
                sig_parts.push(format!(
                    "{} {pattrs} %arg_{pname}",
                    pty.llvm_name(self.opts.target)
                ));
            } else {
                sig_parts.push(format!("{} %arg_{pname}", pty.llvm_name(self.opts.target)));
            }
        }

        let is_exported_sym = self.exported_fn_syms.contains(&meta.llvm_name);
        let is_interrupt = f.attrs.iter().any(|a| a.name == "interrupt");
        let is_naked = f.attrs.iter().any(|a| a.name == "naked");
        let is_never_ret = f
            .ret
            .as_ref()
            .is_some_and(|r| self.type_ident(&r.ty) == "Never");
        let section_clause = f
            .attrs
            .iter()
            .find(|a| a.name == "section")
            .and_then(|a| a.args.first())
            .map(|s| format!("section \"{s}\" "))
            .unwrap_or_default();

        let linkage = if is_exported_sym && self.opts.shared && self.opts.target_os == TargetOs::Windows {
            "dllexport "
        } else if !is_exported_sym && opt_enabled && self.fn_metas.contains_key("main") {
            "internal "
        } else {
            ""
        };
        let cc = if is_interrupt && matches!(self.opts.target, TargetArch::X86_64 | TargetArch::X86)
        {
            if let Some((_, first_pname, first_pty)) = meta.params.first() {
                if !sig_parts.is_empty() {
                    let byval_ty = if first_pty.is_aggregate() {
                        first_pty.llvm_name(self.opts.target)
                    } else {
                        "i64".to_string()
                    };
                    sig_parts[0] = format!("ptr byval({byval_ty}) %arg_{first_pname}");
                }
            }
            "x86_intrcc "
        } else {
            let c_cc = self.llvm_cc_prefix(meta.calling_conv);
            if !c_cc.is_empty() {
                c_cc
            } else if use_fastcc && !is_exported_sym {
                "fastcc "
            } else {
                ""
            }
        };
        let arch_str = self.opts.target.as_cfg_str();
        let llvm_feat_tokens: Vec<&str> = target_features
            .iter()
            .filter_map(|ft| cpu_feature_llvm_token(arch_str, ft))
            .collect();
        let base_attr_grp = if !llvm_feat_tokens.is_empty() {
            self.intern_target_feature_attr(&llvm_feat_tokens.join(","))
        } else {
            "#0".to_string()
        };
        let mut fn_attrs: Vec<String> = vec![base_attr_grp];
        if opt_enabled {
            if let Some(ref info) = opt_info {
                if info.will_return && !has_rt_contracts && !is_never_ret {
                    fn_attrs.push("willreturn".to_string());
                }
                if info.is_nofree && !has_rt_contracts {
                    fn_attrs.push("nofree".to_string());
                }
                if info.is_nosync && !has_rt_contracts {
                    fn_attrs.push("nosync".to_string());
                }
                if !has_rt_contracts {
                    match info.purity {
                        Purity::Pure => {
                            if ret_uses_sret {
                                fn_attrs.push("memory(argmem: write)".to_string());
                            } else {
                                fn_attrs.push("memory(none)".to_string());
                            }
                        }
                        Purity::ReadOnly => {
                            if ret_uses_sret {
                                fn_attrs.push("memory(read, argmem: readwrite)".to_string());
                            } else {
                                fn_attrs.push("memory(read)".to_string());
                            }
                        }
                        Purity::Impure => {}
                    }
                }
                if !self.opts.opt_level.is_size() && llvm_feat_tokens.is_empty() {
                    match info.inline_hint {
                        InlineHint::AlwaysInline => fn_attrs.push("alwaysinline".to_string()),
                        InlineHint::InlineHint => fn_attrs.push("inlinehint".to_string()),
                        InlineHint::Cold => fn_attrs.push("cold".to_string()),
                        InlineHint::Normal => {}
                    }
                }
            }
        }
        if !llvm_feat_tokens.is_empty() {
            fn_attrs.push("noinline".to_string());
        }
        let has_extern_c_no_unwind = f.attrs.iter().any(|a| {
            a.name == "extern_c"
                && (a.args.is_empty() || a.args.iter().any(|arg| arg == "no_unwind"))
        });
        if has_extern_c_no_unwind {
            fn_attrs.push("nounwind".to_string());
        }
        if is_naked {
            fn_attrs.push("naked".to_string());
        }
        if is_never_ret {
            fn_attrs.push("noreturn".to_string());
        }

        let (fn_line, fn_col) = self.span_line_col(f.span);
        let fn_di_sp = if self.opts.debug_info && !self.freestanding && !is_naked {
            Some(self.create_di_subprogram(&f.name, &meta.llvm_name, fn_line))
        } else {
            None
        };
        let dbg_clause = match fn_di_sp {
            Some(sp_id) => format!(" !dbg !{sp_id}"),
            None => String::new(),
        };

        writeln!(
            self.body_ir,
            "\ndefine {linkage}{cc}{ret_ll} @{}({}) {}{}{} {{",
            meta.llvm_name,
            sig_parts.join(", "),
            fn_attrs.join(" "),
            if section_clause.is_empty() {
                String::new()
            } else {
                format!(" {}", section_clause.trim_end())
            },
            dbg_clause
        )
        .unwrap();
        writeln!(self.body_ir, "entry:").unwrap();
        self.entry_allocas.clear();
        let saved_body = std::mem::take(&mut self.body_ir);

        let immutable_param_bounds = if allow_verified_opts {
            if let Some(ref info) = opt_info {
                let mut m = info.param_bounds.clone();
                for (mode, pname, _) in &meta.params {
                    if *mode == ParamMode::Mut {
                        m.remove(pname);
                    }
                }
                for mp in &info.mutated_params {
                    m.remove(mp);
                }
                m
            } else {
                HashMap::new()
            }
        } else {
            HashMap::new()
        };

        let verified_in_bounds = if allow_verified_opts {
            self.extract_verified_in_bounds(&f.contracts, &meta, opt_info.as_ref())
        } else {
            HashSet::new()
        };
        let stack_promoted_arrays = opt_info
            .as_ref()
            .map(|i| i.stack_promoted_arrays.clone())
            .unwrap_or_default();
        let container_alloc_hints = opt_info
            .as_ref()
            .map(|i| i.container_alloc_hints.clone())
            .unwrap_or_default();

        let mut fctx = FnEmitCtx {
            fn_name: f.name.clone(),
            llvm_name: meta.llvm_name.clone(),
            is_tail_recursive: opt_info.as_ref().is_some_and(|i| i.tail_recursive),
            is_verified,
            in_trusted_block: false,
            saturating_mode: false,
            active_cpu_features: target_features.to_vec(),
            task_env_ty: None,
            immutable_param_bounds,
            owner: owner.map(|s| s.to_string()),
            ret_ty: meta.ret.clone(),
            ret_binding: f
                .ret
                .as_ref()
                .and_then(|r| r.binding.clone())
                .unwrap_or_else(|| "result".to_string()),
            locals: HashMap::new(),
            old_snapshots: HashMap::new(),
            contracts: f.contracts.clone(),
            defers: Vec::new(),
            drop_scopes: vec![Vec::new()],
            task_scopes: Vec::new(),
            in_io_scope: false,
            lock_guards: Vec::new(),
            loop_stack: Vec::new(),
            yield_stack: Vec::new(),
            inline_ret_stack: Vec::new(),
            narrowed_option_origins: HashMap::new(),
            terminated: false,
            subst: {
                let mut s = subst.clone();
                if let Some(o) = owner {
                    s.entry("Self".to_string())
                        .or_insert_with(|| self.owner_cgty(o));
                }
                s
            },
            expected_ty: None,
            mock_builders: HashMap::new(),
            coalesced_array_bounds: HashMap::new(),
            unchecked_arrays: HashMap::new(),
            unchecked_push_arrays: HashMap::new(),
            in_versioned_loop: false,
            in_assume_guarded_loop: false,
            ret_by_val,
            ret_int_abi_ty,
            rvo_dest: None,
            allow_verified_opts,
            verified_in_bounds,
            stack_promoted_arrays,
            active_stack_promoted_arrays: HashSet::new(),
            container_alloc_hints,
            mut_params: HashSet::new(),
        };

        // Configure DME runtime allocator profile at `main` entry when a non-default profile is chosen.
        if f.name == "main"
            && owner.is_none()
            && self.opts.alloc_profile != AllocProfile::Balanced
            && !opt_info.as_ref().is_some_and(|i| i.is_no_alloc)
        {
            writeln!(
                self.body_ir,
                "  call void @dm_rt_alloc_set_profile(i8 {})",
                self.opts.alloc_profile.as_u8()
            )
            .unwrap();
        }

        // Bind `self` inside impl methods (works for both structs AND primitive/builtin trait impls!)
        if let Some(o) = owner {
            let sty = self.owner_cgty(o);
            fctx.locals.insert(
                "self".to_string(),
                LocalSlot {
                    ptr: "%self".to_string(),
                    ty: sty,
                },
            );
        }

        // Bind parameters into local slots
        for (mode, pname, pty) in &meta.params {
            let param_int_abi_ty = if is_win_c_abi && *mode != ParamMode::Mut {
                self.win_c_abi_small_struct_int_ty(pty)
            } else {
                None
            };
            let param_by_val =
                use_direct_reg && *mode != ParamMode::Mut && self.is_direct_reg_struct(pty);
            let mv_simd_ptr = is_mv_clone && matches!(pty, CgTy::SimdVec(_, _));
            if let Some(int_ty) = param_int_abi_ty {
                let slot = self.fresh_tmp();
                let lt = pty.llvm_name(self.opts.target);
                let al = pty
                    .align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
                    .max(1);
                writeln!(self.entry_allocas, "  {slot} = alloca {lt}, align {al}").unwrap();
                writeln!(
                    self.body_ir,
                    "  store {int_ty} %arg_{pname}, ptr {slot}, align {al}"
                )
                .unwrap();
                fctx.locals.insert(
                    pname.clone(),
                    LocalSlot {
                        ptr: slot,
                        ty: pty.clone(),
                    },
                );
            } else if !param_by_val && (pty.is_aggregate() || *mode == ParamMode::Mut || mv_simd_ptr) {
                let slot = LocalSlot {
                    ptr: format!("%arg_{pname}"),
                    ty: pty.clone(),
                };
                if *mode == ParamMode::Take {
                    self.register_owned_local(pname, &slot, &mut fctx);
                } else if *mode == ParamMode::Mut {
                    fctx.mut_params.insert(pname.clone());
                }
                fctx.locals.insert(pname.clone(), slot);
            } else {
                let slot = self.fresh_tmp();
                let lt = pty.llvm_name(self.opts.target);
                writeln!(self.entry_allocas, "  {slot} = alloca {lt}").unwrap();
                writeln!(self.body_ir, "  store {lt} %arg_{pname}, ptr {slot}").unwrap();
                fctx.locals.insert(
                    pname.clone(),
                    LocalSlot {
                        ptr: slot,
                        ty: pty.clone(),
                    },
                );
            }
        }

        // Emit test-only mock dispatch prologue when this function/method is mocked
        self.maybe_emit_fn_mock_prologue(f, owner, &meta, &mut fctx);

        // Emit runtime `requires` checks & capture `old(...)` snapshots, OR emit
        // sound `@llvm.assume` hints from formally verified `requires`, named `where`
        // refinements, and struct `invariant`s when `!runtime_contracts` at O2+!
        let emit_rt_contracts = self.should_emit_runtime_contracts(f.modifiers.is_verified);
        if emit_rt_contracts && !f.contracts.is_empty() {
            for c in &f.contracts {
                if self.expr_uses_spec_fn(&c.expr) {
                    continue;
                }
                if matches!(c.kind, ContractKind::Requires) {
                    let v = self.emit_expr(&c.expr, &mut fctx);
                    self.emit_contract_assert("requires", &f.name, &v);
                }
                if matches!(c.kind, ContractKind::Ensures) {
                    self.capture_old_exprs(&c.expr, &mut fctx);
                }
            }
        } else if allow_verified_opts {
            let const_names: HashSet<String> = self.consts.keys().cloned().collect();
            let mut allowed_types: HashMap<String, AssumeBaseTy> = meta
                .params
                .iter()
                .map(|(_, n, t)| (n.clone(), Self::cgty_to_assume_base_ty(t)))
                .collect();
            if let Some(o) = owner {
                if self_nonnull {
                    let sty = self.owner_cgty(o);
                    allowed_types.insert("self".to_string(), Self::cgty_to_assume_base_ty(&sty));
                }
            }

            // (a) Verified `requires` clauses on both functions and impl/extend methods.
            for c in &f.contracts {
                if matches!(c.kind, ContractKind::Requires) {
                    for part in split_conjunctions(&c.expr) {
                        if self.try_emit_verified_ptr_bundle_assume(part, &meta, &fctx) {
                            continue;
                        }
                        if is_safe_assume_expr(
                            part,
                            &allowed_types,
                            &self.analysis.struct_field_types,
                            &const_names,
                            &self.analysis.spec_fns,
                        ) {
                            let v = self.emit_expr(part, &mut fctx);
                            self.emit_assume_i1(&v);
                        }
                    }
                }
            }

            // (b) Named parameter `where` refinements (e.g. `PositiveU64`, `BasisPoints`, `NonZeroI64`).
            if let Some(ref info) = opt_info {
                for (_, ref_expr) in &info.param_refinements {
                    if is_safe_assume_expr(
                        ref_expr,
                        &allowed_types,
                        &self.analysis.struct_field_types,
                        &const_names,
                        &self.analysis.spec_fns,
                    ) {
                        let v = self.emit_expr(ref_expr, &mut fctx);
                        self.emit_assume_i1(&v);
                        self.stats.refinements_assumed += 1;
                    }
                }
            }

            // (c) Struct `invariant`s on `self` for verified instance methods (ONLY when `self_nonnull`!).
            if let Some(o) = owner {
                if self_nonnull {
                    if let Some(invs) = self.analysis.struct_invariants.get(o).cloned() {
                        for inv in &invs {
                            if is_safe_assume_expr(
                                inv,
                                &allowed_types,
                                &self.analysis.struct_field_types,
                                &const_names,
                                &self.analysis.spec_fns,
                            ) {
                                let v = self.emit_expr(inv, &mut fctx);
                                self.emit_assume_i1(&v);
                                self.stats.struct_invariants_assumed += 1;
                            }
                        }
                    }
                }
            }

            // (d) Struct `invariant`s on struct parameters of verified functions/methods.
            for (_, pname, pty) in &meta.params {
                if let CgTy::Struct(sname) = pty {
                    if let Some(invs) = self.analysis.struct_invariants.get(sname).cloned() {
                        let mut param_allowed = HashMap::new();
                        param_allowed.insert(pname.clone(), AssumeBaseTy::Struct(sname.clone()));
                        for inv in &invs {
                            let rewritten = rewrite_self_to_ident(inv, pname);
                            if is_safe_assume_expr(
                                &rewritten,
                                &param_allowed,
                                &self.analysis.struct_field_types,
                                &const_names,
                                &self.analysis.spec_fns,
                            ) {
                                let v = self.emit_expr(&rewritten, &mut fctx);
                                self.emit_assume_i1(&v);
                                self.stats.struct_invariants_assumed += 1;
                            }
                        }
                    }
                }
            }
        }

        if let Some(body) = &f.body {
            match body {
                FnBody::Expr(expr) => {
                    fctx.expected_ty = Some(fctx.ret_ty.clone());
                    let v = self.emit_return_expr(expr, &mut fctx);
                    fctx.expected_ty = None;
                    if !fctx.terminated {
                        let v = self.materialize_return_val(expr, v, &mut fctx);
                        self.emit_return_val(Some(v), &mut fctx);
                    }
                }
                FnBody::Block(stmts) => {
                    let len = stmts.len();
                    for (idx, stmt) in stmts.iter().enumerate() {
                        if fctx.terminated {
                            break;
                        }
                        let stmt_ir_start = self.body_ir.len();
                        let is_tail = idx + 1 == len;
                        if is_tail && !matches!(fctx.ret_ty, CgTy::Void) {
                            if let StmtKind::Expr(e) = &stmt.kind {
                                fctx.expected_ty = Some(fctx.ret_ty.clone());
                                let v = self.emit_return_expr(e, &mut fctx);
                                fctx.expected_ty = None;
                                if !fctx.terminated {
                                    let v = self.materialize_return_val(e, v, &mut fctx);
                                    self.emit_return_val(Some(v), &mut fctx);
                                }
                                if let Some(sp_id) = fn_di_sp {
                                    let (sl, sc) = self.span_line_col(stmt.span);
                                    let loc = self.get_or_create_di_loc(sp_id, sl, sc);
                                    self.stamp_ir_slice_with_dbg(stmt_ir_start, loc);
                                }
                                continue;
                            }
                        }
                        self.emit_stmt(stmt, &mut fctx);
                        if let Some(sp_id) = fn_di_sp {
                            let (sl, sc) = self.span_line_col(stmt.span);
                            let loc = self.get_or_create_di_loc(sp_id, sl, sc);
                            self.stamp_ir_slice_with_dbg(stmt_ir_start, loc);
                        }
                    }
                    if !fctx.terminated {
                        if matches!(fctx.ret_ty, CgTy::Void) {
                            self.emit_return_val(None, &mut fctx);
                        } else {
                            let def = self.zero_val(&fctx.ret_ty);
                            self.emit_return_val(Some(def), &mut fctx);
                        }
                    }
                }
            }
        }

        if let Some(sp_id) = fn_di_sp {
            let fn_loc = self.get_or_create_di_loc(sp_id, fn_line, fn_col);
            self.stamp_ir_slice_with_dbg(0, fn_loc);
        }
        let fn_body = std::mem::replace(&mut self.body_ir, saved_body);
        self.body_ir.push_str(&self.entry_allocas);
        self.body_ir.push_str(&fn_body);
        writeln!(self.body_ir, "}}").unwrap();
        Ok(())
    }

    pub(crate) fn capture_old_stmts(&mut self, stmts: &[Stmt], fctx: &mut FnEmitCtx) {
        for s in stmts {
            match &s.kind {
                StmtKind::Expr(e) | StmtKind::Return { value: Some(e), .. } => {
                    self.capture_old_exprs(e, fctx);
                }
                StmtKind::TypedLet { value, .. } | StmtKind::Assign { value, .. } => {
                    self.capture_old_exprs(value, fctx);
                }
                _ => {}
            }
        }
    }

    pub(crate) fn capture_old_if_cond(&mut self, cond: &IfCond, fctx: &mut FnEmitCtx) {
        match cond {
            IfCond::Expr(e) => self.capture_old_exprs(e, fctx),
            IfCond::Binding { value, .. } => self.capture_old_exprs(value, fctx),
        }
    }

    pub(crate) fn capture_old_exprs(&mut self, expr: &Expr, fctx: &mut FnEmitCtx) {
        match &expr.kind {
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                if let ExprKind::Ident(n) = &callee.kind {
                    if n == "old" && args.len() == 1 {
                        let key = format!("{:?}", args[0].value.kind);
                        if !fctx.old_snapshots.contains_key(&key) {
                            let val = self.emit_expr(&args[0].value, fctx);
                            let snap = if val.ty.is_aggregate() && !self.is_droppable(&val.ty) {
                                let copy = self.alloc_agg(&val.ty);
                                self.emit_memcpy(&copy.reg, &val.reg, &val.ty);
                                copy
                            } else {
                                val
                            };
                            fctx.old_snapshots.insert(key, snap);
                        }
                        return;
                    }
                }
                self.capture_old_exprs(callee, fctx);
                for a in args {
                    self.capture_old_exprs(&a.value, fctx);
                }
                if let Some(b) = block {
                    self.capture_old_stmts(&b.body, fctx);
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.capture_old_exprs(left, fctx);
                self.capture_old_exprs(right, fctx);
            }
            ExprKind::Unary { expr: inner, .. } => self.capture_old_exprs(inner, fctx),
            ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                self.capture_old_exprs(base, fctx);
            }
            ExprKind::Index { base, index } => {
                self.capture_old_exprs(base, fctx);
                self.capture_old_exprs(index, fctx);
            }
            ExprKind::Tuple(es) | ExprKind::ArrayLit(es) => {
                for e in es {
                    self.capture_old_exprs(e, fctx);
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.capture_old_exprs(s, fctx);
                }
                if let Some(e) = end {
                    self.capture_old_exprs(e, fctx);
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                self.capture_old_if_cond(cond, fctx);
                self.capture_old_stmts(then_branch, fctx);
                for (ec, eb) in elsifs {
                    self.capture_old_if_cond(ec, fctx);
                    self.capture_old_stmts(eb, fctx);
                }
                if let Some(eb) = else_branch {
                    self.capture_old_stmts(eb, fctx);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                // Note: do NOT recurse into `scrutinee` if it's `res` (not yet bound at entry),
                // but DO recurse into arm bodies to snapshot any `old(...)` inside!
                let _ = scrutinee;
                for arm in arms {
                    self.capture_old_stmts(&arm.body, fctx);
                }
            }
            ExprKind::StructUpdate { base, updates } => {
                self.capture_old_exprs(base, fctx);
                for (_, v) in updates {
                    self.capture_old_exprs(v, fctx);
                }
            }
            ExprKind::Forall { domain, body, .. } => {
                self.capture_old_exprs(domain, fctx);
                self.capture_old_exprs(body, fctx);
            }
            _ => {}
        }
    }

    #[inline]
    pub(crate) fn expr_uses_spec_fn(&self, expr: &Expr) -> bool {
        if self.spec_fn_names.is_empty() {
            return false;
        }
        match &expr.kind {
            ExprKind::Ident(name) => self.spec_fn_names.contains(name),
            ExprKind::FieldAccess { base, field, .. } => {
                self.spec_fn_names.contains(field) || self.expr_uses_spec_fn(base)
            }
            ExprKind::Call { callee, args, .. } => {
                self.expr_uses_spec_fn(callee)
                    || args.iter().any(|a| self.expr_uses_spec_fn(&a.value))
            }
            ExprKind::Binary { left, right, .. } => {
                self.expr_uses_spec_fn(left) || self.expr_uses_spec_fn(right)
            }
            ExprKind::Unary { expr: e, .. } | ExprKind::Spread(e) => self.expr_uses_spec_fn(e),
            ExprKind::Index { base, index } => {
                self.expr_uses_spec_fn(base) || self.expr_uses_spec_fn(index)
            }
            ExprKind::Forall { domain, body, .. } => {
                self.expr_uses_spec_fn(domain) || self.expr_uses_spec_fn(body)
            }
            ExprKind::Range { start, end, .. } => {
                start.as_deref().is_some_and(|e| self.expr_uses_spec_fn(e))
                    || end.as_deref().is_some_and(|e| self.expr_uses_spec_fn(e))
            }
            ExprKind::Tuple(es) | ExprKind::ArrayLit(es) => {
                es.iter().any(|e| self.expr_uses_spec_fn(e))
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let cond_uses = match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => self.expr_uses_spec_fn(e),
                };
                cond_uses
                    || then_branch.iter().any(|s| matches!(&s.kind, StmtKind::Expr(e) if self.expr_uses_spec_fn(e)))
                    || elsifs.iter().any(|(c, b)| {
                        let cu = match c {
                            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => self.expr_uses_spec_fn(e),
                        };
                        cu || b.iter().any(|s| matches!(&s.kind, StmtKind::Expr(e) if self.expr_uses_spec_fn(e)))
                    })
                    || else_branch.as_ref().is_some_and(|b| {
                        b.iter().any(|s| matches!(&s.kind, StmtKind::Expr(e) if self.expr_uses_spec_fn(e)))
                    })
            }
            _ => false,
        }
    }

    pub(crate) fn should_emit_runtime_contracts(&self, is_verified: bool) -> bool {
        if self.opts.retain_guards {
            return true;
        }
        if is_verified {
            self.opts.runtime_contracts
        } else {
            match self.opts.contract_mode {
                ContractMode::Always => true,
                ContractMode::Debug => self.opts.opt_level == OptLevel::O0,
                ContractMode::Off => false,
            }
        }
    }

    pub(crate) fn emit_contract_assert(&mut self, kind: &str, fn_name: &str, cond: &Val) {
        let cond_i1 = self.coerce_to_i1(cond);
        let ok_lbl = self.fresh_lbl("contract_ok");
        let fail_lbl = self.fresh_lbl("contract_fail");
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{ok_lbl}, label %{fail_lbl}",
            cond_i1.reg
        )
        .unwrap();
        writeln!(self.body_ir, "{fail_lbl}:").unwrap();
        let (k_sym, _) = self.intern_cstring(kind);
        let (f_sym, _) = self.intern_cstring(fn_name);
        let (m_sym, _) = self.intern_cstring("contract condition evaluated to false");
        if self.opts.debug_info {
            writeln!(
                self.body_ir,
                "  call void @dm_rt_contract_fail_at(ptr {k_sym}, ptr {m_sym}, ptr {f_sym}, i32 0)"
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  call void @dm_contract_fail(ptr {k_sym}, ptr {f_sym}, ptr {m_sym})"
            )
            .unwrap();
        }
        writeln!(self.body_ir, "  unreachable").unwrap();
        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
    }

    pub(crate) fn emit_exact_int_cast(&mut self, bval: Val, target: &CgTy, fctx: &FnEmitCtx) -> Val {
        if !fctx.is_verified || self.opts.runtime_contracts {
            let src_ll = bval.ty.llvm_name(self.opts.target);
            let check_cond: Option<(String, &str, &str)> = match target {
                CgTy::U64 => match bval.ty {
                    CgTy::I8 | CgTy::I16 | CgTy::I32 | CgTy::I64 | CgTy::Enum(_) => {
                        let cmp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {cmp} = icmp sge {src_ll} {}, 0", bval.reg)
                            .unwrap();
                        Some((cmp, "to_u64_exact", "value out of range for UInt64"))
                    }
                    CgTy::U128 | CgTy::I128 => {
                        // In two's complement i128, `0 <= x <= u64::MAX` is equivalent to `ule u64::MAX`.
                        let cmp = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {cmp} = icmp ule i128 {}, {}",
                            bval.reg,
                            u64::MAX
                        )
                        .unwrap();
                        Some((cmp, "to_u64_exact", "value out of range for UInt64"))
                    }
                    _ => None,
                },
                CgTy::I64 => match bval.ty {
                    CgTy::U64 => {
                        let cmp = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {cmp} = icmp ule i64 {}, {}",
                            bval.reg,
                            i64::MAX
                        )
                        .unwrap();
                        Some((cmp, "to_i64_exact", "value out of range for Int64"))
                    }
                    CgTy::U128 => {
                        let cmp = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {cmp} = icmp ule i128 {}, {}",
                            bval.reg,
                            i64::MAX
                        )
                        .unwrap();
                        Some((cmp, "to_i64_exact", "value out of range for Int64"))
                    }
                    CgTy::I128 => {
                        let ge = self.fresh_tmp();
                        let le = self.fresh_tmp();
                        let cmp = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {ge} = icmp sge i128 {}, {}",
                            bval.reg,
                            i64::MIN
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {le} = icmp sle i128 {}, {}",
                            bval.reg,
                            i64::MAX
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  {cmp} = and i1 {ge}, {le}").unwrap();
                        Some((cmp, "to_i64_exact", "value out of range for Int64"))
                    }
                    _ => None,
                },
                _ => None,
            };
            if let Some((in_bounds, fn_name, msg)) = check_cond {
                let ok_lbl = self.fresh_lbl("exact_cast_ok");
                let fail_lbl = self.fresh_lbl("exact_cast_fail");
                writeln!(
                    self.body_ir,
                    "  br i1 {in_bounds}, label %{ok_lbl}, label %{fail_lbl}"
                )
                .unwrap();
                writeln!(self.body_ir, "{fail_lbl}:").unwrap();
                let (k_sym, _) = self.intern_cstring("exact_cast");
                let (f_sym, _) = self.intern_cstring(fn_name);
                let (m_sym, _) = self.intern_cstring(msg);
                writeln!(
                    self.body_ir,
                    "  call void @dm_contract_fail(ptr {k_sym}, ptr {f_sym}, ptr {m_sym})"
                )
                .unwrap();
                writeln!(self.body_ir, "  unreachable").unwrap();
                writeln!(self.body_ir, "{ok_lbl}:").unwrap();
            }
        }
        self.coerce_val(bval, target)
    }

}
