use std::collections::HashSet;
use std::fmt::Write as _;

use demantoid_ast::*;

use crate::*;

impl LlvmCodegen {
    pub(crate) fn is_droppable(&mut self, ty: &CgTy) -> bool {
        let mut visiting = HashSet::new();
        self.is_droppable_inner(ty, &mut visiting)
    }

    pub(crate) fn is_droppable_inner(&mut self, ty: &CgTy, visiting: &mut HashSet<String>) -> bool {
        match ty {
            CgTy::DmString
            | CgTy::DmArray(_)
            | CgTy::DmPool(_)
            | CgTy::DmShared(_)
            | CgTy::Box(_)
            | CgTy::DmRegion => true,
            CgTy::Struct(name) => {
                if !visiting.insert(name.clone()) {
                    return false;
                }
                let has_own_drop = if self.drop_impls.contains(name) {
                    let _ = self.ensure_generic_method(name, "drop!");
                    true
                } else {
                    false
                };
                let has_droppable_field = if let Some(layout) = self.structs.get(name).cloned() {
                    let mut any = false;
                    for (_, fty) in &layout.fields {
                        if self.is_droppable_inner(fty, visiting) {
                            any = true;
                        }
                    }
                    any
                } else {
                    false
                };
                visiting.remove(name);
                has_own_drop || has_droppable_field
            }
            CgTy::Option(inner) => self.is_droppable_inner(inner, visiting),
            CgTy::Result(ok, err) => {
                let d_ok = self.is_droppable_inner(ok, visiting);
                let d_err = self.is_droppable_inner(err, visiting);
                d_ok || d_err
            }
            CgTy::Tuple(elems) => {
                let mut any = false;
                for e in elems {
                    if self.is_droppable_inner(e, visiting) {
                        any = true;
                    }
                }
                any
            }
            CgTy::PayloadEnum(name) => {
                let key = format!("enum:{name}");
                if !visiting.insert(key.clone()) {
                    return false;
                }
                let any = if let Some(elayout) = self.payload_enums.get(name).cloned() {
                    let mut found = false;
                    for vl in elayout.variants.values() {
                        for ft in &vl.field_tys {
                            if self.is_droppable_inner(ft, visiting) {
                                found = true;
                            }
                        }
                    }
                    found
                } else {
                    false
                };
                visiting.remove(&key);
                any
            }
            CgTy::FixedArray(elem, n) => *n > 0 && self.is_droppable_inner(elem, visiting),
            _ => false,
        }
    }

    /// Inline `DmString::empty()` initialization (0 runtime calls).
    /// Layout: 24B (64-bit) / 12B (32-bit) zeroed, with `raw[DM_SSO_MAX] = DM_SSO_MAX`
    /// (`len = DM_SSO_MAX - tag = 0`, and `raw[0] = 0` NUL terminator).
    pub(crate) fn emit_string_new(&mut self, out_ptr: &str) {
        let sz = self.opts.target.size_ty();
        let sso_max = self.opts.target.ptr_bytes() * 3 - 1;
        let tag_p = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  store %DmString zeroinitializer, ptr {out_ptr}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {tag_p} = getelementptr inbounds i8, ptr {out_ptr}, {sz} {sso_max}"
        )
        .unwrap();
        writeln!(self.body_ir, "  store i8 {sso_max}, ptr {tag_p}").unwrap();
    }

    /// Inline SSO/Static/Region fast-path for `DmString` drop.
    /// Only `DM_TAG_HEAP` (0x81 = 129) owns a heap allocation requiring `@dm_rt_string_drop`.
    /// SSO (`<= DM_SSO_MAX`), Static (`0x80`), and Region (`0x82`) are no-ops.
    pub(crate) fn emit_string_drop(&mut self, ptr: &str) {
        let sz = self.opts.target.size_ty();
        let sso_max = self.opts.target.ptr_bytes() * 3 - 1;
        let tag_p = self.fresh_tmp();
        let tag = self.fresh_tmp();
        let is_heap = self.fresh_tmp();
        let heap_lbl = self.fresh_lbl("str_drop_heap");
        let done_lbl = self.fresh_lbl("str_drop_done");
        writeln!(
            self.body_ir,
            "  {tag_p} = getelementptr inbounds i8, ptr {ptr}, {sz} {sso_max}"
        )
        .unwrap();
        writeln!(self.body_ir, "  {tag} = load i8, ptr {tag_p}").unwrap();
        writeln!(self.body_ir, "  {is_heap} = icmp eq i8 {tag}, 129").unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {is_heap}, label %{heap_lbl}, label %{done_lbl}"
        )
        .unwrap();
        writeln!(self.body_ir, "{heap_lbl}:").unwrap();
        writeln!(self.body_ir, "  call void @dm_rt_string_drop(ptr {ptr})").unwrap();
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
        writeln!(self.body_ir, "{done_lbl}:").unwrap();
    }

    /// Inline SSO/Static/Region fast-path for `DmString` clone.
    /// For non-Heap tags (`tag != DM_TAG_HEAP` / 129: SSO, Static, Region), clone is a
    /// plain bitwise `DmString` copy (24B on 64-bit, 12B on 32-bit) with no atomics or runtime call.
    /// Only `DM_TAG_HEAP` (129) calls `@dm_rt_string_clone` to increment the ARC refcount.
    pub(crate) fn emit_string_clone(&mut self, dst: &str, src: &str) {
        let sz = self.opts.target.size_ty();
        let sso_max = self.opts.target.ptr_bytes() * 3 - 1;
        let tag_p = self.fresh_tmp();
        let tag = self.fresh_tmp();
        let is_heap = self.fresh_tmp();
        let heap_lbl = self.fresh_lbl("str_clone_heap");
        let fast_lbl = self.fresh_lbl("str_clone_fast");
        let done_lbl = self.fresh_lbl("str_clone_done");
        writeln!(
            self.body_ir,
            "  {tag_p} = getelementptr inbounds i8, ptr {src}, {sz} {sso_max}"
        )
        .unwrap();
        writeln!(self.body_ir, "  {tag} = load i8, ptr {tag_p}").unwrap();
        writeln!(self.body_ir, "  {is_heap} = icmp eq i8 {tag}, 129").unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {is_heap}, label %{heap_lbl}, label %{fast_lbl}"
        )
        .unwrap();
        writeln!(self.body_ir, "{heap_lbl}:").unwrap();
        writeln!(
            self.body_ir,
            "  call void @dm_rt_string_clone(ptr {dst}, ptr {src})"
        )
        .unwrap();
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
        writeln!(self.body_ir, "{fast_lbl}:").unwrap();
        self.emit_memcpy(dst, src, &CgTy::DmString);
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
        writeln!(self.body_ir, "{done_lbl}:").unwrap();
    }

    pub(crate) fn emit_drop_call(&mut self, ptr: &str, ty: &CgTy) {
        let mut visiting = HashSet::new();
        self.emit_drop_call_inner(ptr, ty, &mut visiting);
    }

    pub(crate) fn emit_drop_call_inner(&mut self, ptr: &str, ty: &CgTy, visiting: &mut HashSet<String>) {
        match ty {
            CgTy::DmString => {
                self.emit_string_drop(ptr);
            }
            CgTy::DmArray(elem) => {
                if self.is_droppable_inner(elem, visiting) {
                    let sz = self.opts.target.size_ty();
                    let (data_ptr, len_val) = self.hoist_array_data_and_len(ptr);
                    let elem_slot_ll = elem.llvm_slot_name(self.opts.target);
                    let idx_ptr = self.fresh_tmp();
                    writeln!(self.entry_allocas, "  {idx_ptr} = alloca {sz}").unwrap();
                    writeln!(self.body_ir, "  store {sz} 0, ptr {idx_ptr}").unwrap();
                    let cond_lbl = self.fresh_lbl("arr_drop_c");
                    let body_lbl = self.fresh_lbl("arr_drop_b");
                    let done_lbl = self.fresh_lbl("arr_drop_d");
                    writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                    writeln!(self.body_ir, "{cond_lbl}:").unwrap();
                    let iv = self.fresh_tmp();
                    let cmp = self.fresh_tmp();
                    writeln!(self.body_ir, "  {iv} = load {sz}, ptr {idx_ptr}").unwrap();
                    writeln!(self.body_ir, "  {cmp} = icmp ult {sz} {iv}, {len_val}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {cmp}, label %{body_lbl}, label %{done_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{body_lbl}:").unwrap();
                    let egep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {egep} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {iv}"
                    )
                    .unwrap();
                    self.emit_drop_call_inner(&egep, elem, visiting);
                    let next = self.fresh_tmp();
                    writeln!(self.body_ir, "  {next} = add {sz} {iv}, 1").unwrap();
                    writeln!(self.body_ir, "  store {sz} {next}, ptr {idx_ptr}").unwrap();
                    writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                }
                writeln!(self.body_ir, "  call void @dm_array_free(ptr {ptr})").unwrap();
            }
            CgTy::DmPool(elem) => {
                if self.is_droppable_inner(elem, visiting) {
                    let cur_ptr = self.fresh_tmp();
                    writeln!(self.entry_allocas, "  {cur_ptr} = alloca i32").unwrap();
                    writeln!(self.body_ir, "  store i32 0, ptr {cur_ptr}").unwrap();
                    let cond_lbl = self.fresh_lbl("pool_drop_c");
                    let body_lbl = self.fresh_lbl("pool_drop_b");
                    let done_lbl = self.fresh_lbl("pool_drop_d");
                    writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                    writeln!(self.body_ir, "{cond_lbl}:").unwrap();
                    let ep = self.fresh_tmp();
                    let live = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {ep} = call ptr @dm_rt_pool_next_live(ptr {ptr}, ptr {cur_ptr}, ptr null)"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {live} = icmp ne ptr {ep}, null").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {live}, label %{body_lbl}, label %{done_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{body_lbl}:").unwrap();
                    self.emit_drop_call_inner(&ep, elem, visiting);
                    writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                }
                writeln!(self.body_ir, "  call void @dm_pool_free(ptr {ptr})").unwrap();
            }
            CgTy::DmShared(_) => {
                let s = self.fresh_tmp();
                writeln!(self.body_ir, "  {s} = load ptr, ptr {ptr}").unwrap();
                writeln!(self.body_ir, "  call void @dm_shared_release(ptr {s})").unwrap();
            }
            CgTy::Box(inner) => {
                let p = self.fresh_tmp();
                let drop_fn = self.ensure_box_drop_fn(inner);
                writeln!(self.body_ir, "  {p} = load ptr, ptr {ptr}").unwrap();
                writeln!(self.body_ir, "  call void @{drop_fn}(ptr {p})").unwrap();
            }
            CgTy::DmRegion => {
                let r = self.fresh_tmp();
                writeln!(self.body_ir, "  {r} = load ptr, ptr {ptr}").unwrap();
                writeln!(self.body_ir, "  call void @dm_region_free(ptr {r})").unwrap();
            }
            CgTy::Struct(name) => {
                if !visiting.insert(name.clone()) {
                    return;
                }
                if self.drop_impls.contains(name) {
                    if let Some(meta) = self
                        .method_metas
                        .get(&(name.clone(), "drop!".to_string()))
                        .cloned()
                        .or_else(|| self.ensure_generic_method(name, "drop!"))
                    {
                        let drop_cc = self.fn_cc_prefix(&meta);
                        writeln!(
                            self.body_ir,
                            "  call {drop_cc}void @{}(ptr {ptr})",
                            meta.llvm_name
                        )
                        .unwrap();
                    }
                }
                if let Some(layout) = self.structs.get(name).cloned() {
                    for (idx, (_, fty)) in layout.fields.iter().enumerate().rev() {
                        if self.is_droppable_inner(fty, visiting) {
                            let lidx = layout.llvm_field_idx(idx);
                            let fgep = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {fgep} = getelementptr inbounds %struct.{name}, ptr {ptr}, i32 0, i32 {lidx}"
                            )
                            .unwrap();
                            self.emit_drop_call_inner(&fgep, fty, visiting);
                        }
                    }
                }
                visiting.remove(name);
            }
            CgTy::Option(inner) => {
                if let CgTy::Box(box_inner) = inner.as_ref() {
                    let p = self.fresh_tmp();
                    let drop_fn = self.ensure_box_drop_fn(box_inner);
                    writeln!(self.body_ir, "  {p} = load ptr, ptr {ptr}").unwrap();
                    writeln!(self.body_ir, "  call void @{drop_fn}(ptr {p})").unwrap();
                } else if self.is_droppable_inner(inner, visiting) {
                    let opt_ll = ty.llvm_name(self.opts.target);
                    let tag = self.load_tag_i8(&opt_ll, ptr);
                    let is_some = self.fresh_tmp();
                    let some_lbl = self.fresh_lbl("opt_drop_some");
                    let done_lbl = self.fresh_lbl("opt_drop_done");
                    writeln!(self.body_ir, "  {is_some} = icmp eq i8 {tag}, 1").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {is_some}, label %{some_lbl}, label %{done_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{some_lbl}:").unwrap();
                    let gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds {opt_ll}, ptr {ptr}, i32 0, i32 1"
                    )
                    .unwrap();
                    self.emit_drop_call_inner(&gep, inner, visiting);
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                }
            }
            CgTy::Result(ok, err) => {
                let ok_drop = self.is_droppable_inner(ok, visiting);
                let err_drop = self.is_droppable_inner(err, visiting);
                if ok_drop || err_drop {
                    let res_ll = ty.llvm_name(self.opts.target);
                    let tag = self.load_tag_i8(&res_ll, ptr);
                    let is_ok = self.fresh_tmp();
                    let ok_lbl = self.fresh_lbl("res_drop_ok");
                    let not_ok_lbl = self.fresh_lbl("res_drop_not_ok");
                    let err_lbl = self.fresh_lbl("res_drop_err");
                    let done_lbl = self.fresh_lbl("res_drop_done");
                    writeln!(self.body_ir, "  {is_ok} = icmp eq i8 {tag}, 1").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {is_ok}, label %{ok_lbl}, label %{not_ok_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    if ok_drop {
                        let gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {gep} = getelementptr inbounds {res_ll}, ptr {ptr}, i32 0, i32 1"
                        )
                        .unwrap();
                        self.emit_drop_call_inner(&gep, ok, visiting);
                    }
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{not_ok_lbl}:").unwrap();
                    if err_drop {
                        // Only tag == 0 is live Err; tag == 2 is the moved-out sentinel from `take`.
                        let is_err = self.fresh_tmp();
                        writeln!(self.body_ir, "  {is_err} = icmp eq i8 {tag}, 0").unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {is_err}, label %{err_lbl}, label %{done_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{err_lbl}:").unwrap();
                        let gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {gep} = getelementptr inbounds {res_ll}, ptr {ptr}, i32 0, i32 1"
                        )
                        .unwrap();
                        self.emit_drop_call_inner(&gep, err, visiting);
                    }
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                }
            }
            CgTy::Tuple(elems) => {
                let tup_ll = ty.llvm_name(self.opts.target);
                for (idx, ety) in elems.iter().enumerate().rev() {
                    if self.is_droppable_inner(ety, visiting) {
                        let gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {gep} = getelementptr inbounds {tup_ll}, ptr {ptr}, i32 0, i32 {idx}"
                        )
                        .unwrap();
                        self.emit_drop_call_inner(&gep, ety, visiting);
                    }
                }
            }
            CgTy::PayloadEnum(name) => {
                let key = format!("enum:{name}");
                if !visiting.insert(key.clone()) {
                    return;
                }
                if let Some(elayout) = self.payload_enums.get(name).cloned() {
                    let tag_ty = elayout.tag_llvm_ty();
                    let mut droppable_variants: Vec<EnumVariantLayout> = Vec::new();
                    for vl in elayout.variants.values() {
                        if vl
                            .field_tys
                            .iter()
                            .any(|ft| self.is_droppable_inner(ft, visiting))
                        {
                            droppable_variants.push(vl.clone());
                        }
                    }
                    droppable_variants.sort_by_key(|vl| vl.tag);
                    if !droppable_variants.is_empty() {
                        let tag = self.fresh_tmp();
                        writeln!(self.body_ir, "  {tag} = load {tag_ty}, ptr {ptr}").unwrap();
                        let done_lbl = self.fresh_lbl("penum_drop_done");
                        for vl in droppable_variants {
                            let match_lbl = self.fresh_lbl("penum_drop_arm");
                            let next_lbl = self.fresh_lbl("penum_drop_next");
                            let cmp = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {cmp} = icmp eq {tag_ty} {tag}, {}",
                                vl.tag
                            )
                            .unwrap();
                            writeln!(
                                self.body_ir,
                                "  br i1 {cmp}, label %{match_lbl}, label %{next_lbl}"
                            )
                            .unwrap();
                            writeln!(self.body_ir, "{match_lbl}:").unwrap();
                            for (fty, &foff) in
                                vl.field_tys.iter().zip(vl.field_offsets.iter()).rev()
                            {
                                if self.is_droppable_inner(fty, visiting) {
                                    let fptr = self.emit_byte_offset_gep(ptr, foff);
                                    self.emit_drop_call_inner(&fptr, fty, visiting);
                                }
                            }
                            writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                            writeln!(self.body_ir, "{next_lbl}:").unwrap();
                        }
                        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                        writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    }
                }
                visiting.remove(&key);
            }
            CgTy::FixedArray(elem, n) if *n > 0 && self.is_droppable_inner(elem, visiting) => {
                let sz = self.opts.target.size_ty();
                let fa_ll = ty.llvm_name(self.opts.target);
                let idx_ptr = self.fresh_tmp();
                writeln!(self.entry_allocas, "  {idx_ptr} = alloca {sz}").unwrap();
                writeln!(self.body_ir, "  store {sz} 0, ptr {idx_ptr}").unwrap();
                let cond_lbl = self.fresh_lbl("fa_drop_c");
                let body_lbl = self.fresh_lbl("fa_drop_b");
                let done_lbl = self.fresh_lbl("fa_drop_d");
                writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                writeln!(self.body_ir, "{cond_lbl}:").unwrap();
                let iv = self.fresh_tmp();
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {iv} = load {sz}, ptr {idx_ptr}").unwrap();
                writeln!(self.body_ir, "  {cmp} = icmp ult {sz} {iv}, {n}").unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {cmp}, label %{body_lbl}, label %{done_lbl}"
                )
                .unwrap();
                writeln!(self.body_ir, "{body_lbl}:").unwrap();
                let egep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {egep} = getelementptr inbounds {fa_ll}, ptr {ptr}, {sz} 0, {sz} {iv}"
                )
                .unwrap();
                self.emit_drop_call_inner(&egep, elem, visiting);
                let next = self.fresh_tmp();
                writeln!(self.body_ir, "  {next} = add {sz} {iv}, 1").unwrap();
                writeln!(self.body_ir, "  store {sz} {next}, ptr {idx_ptr}").unwrap();
                writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                writeln!(self.body_ir, "{done_lbl}:").unwrap();
            }
            _ => {}
        }
    }

    pub(crate) fn emit_drop_var_if_live(&mut self, dv: &DropVar) {
        let alive = self.fresh_tmp();
        let do_lbl = self.fresh_lbl("drop_do");
        let skip_lbl = self.fresh_lbl("drop_skip");
        writeln!(self.body_ir, "  {alive} = load i1, ptr {}", dv.flag_ptr).unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {alive}, label %{do_lbl}, label %{skip_lbl}"
        )
        .unwrap();
        writeln!(self.body_ir, "{do_lbl}:").unwrap();
        writeln!(self.body_ir, "  store i1 false, ptr {}", dv.flag_ptr).unwrap();
        self.emit_drop_call(&dv.ptr, &dv.ty);
        writeln!(self.body_ir, "  br label %{skip_lbl}").unwrap();
        writeln!(self.body_ir, "{skip_lbl}:").unwrap();
    }

    pub(crate) fn emit_drop_scope_vars(&mut self, vars: &[DropVar]) {
        for dv in vars.iter().rev() {
            self.emit_drop_var_if_live(dv);
        }
    }

    pub(crate) fn emit_drop_all_scopes(&mut self, fctx: &FnEmitCtx) {
        for scope in fctx.drop_scopes.iter().rev() {
            self.emit_drop_scope_vars(scope);
        }
    }

    pub(crate) fn emit_drop_scopes_from(&mut self, fctx: &FnEmitCtx, start_depth: usize) {
        if start_depth < fctx.drop_scopes.len() {
            for scope in fctx.drop_scopes[start_depth..].iter().rev() {
                self.emit_drop_scope_vars(scope);
            }
        }
    }

    pub(crate) fn extern_uses_sret(&self, ret: &CgTy) -> bool {
        if !matches!(ret, CgTy::Struct(_)) {
            return false;
        }
        let sz = ret.byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums);
        if self.opts.target_os == TargetOs::Windows {
            // Win64 / Win32 ABI: only power-of-2 sizes <= 8 bytes return in a register.
            !matches!(sz, 1 | 2 | 4 | 8)
        } else if !self.opts.target.is_64bit() {
            sz > 8
        } else {
            sz > 16
        }
    }

    pub(crate) fn contains_custom_drop(&self, ty: &CgTy) -> bool {
        let mut visiting = HashSet::new();
        self.contains_custom_drop_inner(ty, &mut visiting)
    }

    pub(crate) fn contains_custom_drop_inner(&self, ty: &CgTy, visiting: &mut HashSet<String>) -> bool {
        match ty {
            CgTy::DmRegion | CgTy::DmPool(_) => true,
            CgTy::Struct(name) => {
                if self.drop_impls.contains(name) {
                    return true;
                }
                if !visiting.insert(format!("s:{name}")) {
                    return false;
                }
                let hit = self
                    .structs
                    .get(name)
                    .cloned()
                    .is_some_and(|l| {
                        l.fields
                            .iter()
                            .any(|(_, fty)| self.contains_custom_drop_inner(fty, visiting))
                    });
                visiting.remove(&format!("s:{name}"));
                hit
            }
            CgTy::DmArray(e) | CgTy::FixedArray(e, _) | CgTy::Option(e) | CgTy::Box(e) => {
                self.contains_custom_drop_inner(e, visiting)
            }
            CgTy::Result(ok, err) => {
                self.contains_custom_drop_inner(ok, visiting)
                    || self.contains_custom_drop_inner(err, visiting)
            }
            CgTy::Tuple(es) => es.iter().any(|e| self.contains_custom_drop_inner(e, visiting)),
            CgTy::PayloadEnum(name) => {
                if !visiting.insert(format!("e:{name}")) {
                    return false;
                }
                let hit = self.payload_enums.get(name).cloned().is_some_and(|el| {
                    el.variants.values().any(|vl| {
                        vl.field_tys
                            .iter()
                            .any(|ft| self.contains_custom_drop_inner(ft, visiting))
                    })
                });
                visiting.remove(&format!("e:{name}"));
                hit
            }
            _ => false,
        }
    }

    pub(crate) fn emit_clone_into_ptr(&mut self, dst: &str, src: &str, ty: &CgTy) {
        let mut visiting = HashSet::new();
        self.emit_clone_into_ptr_inner(dst, src, ty, &mut visiting);
    }

    pub(crate) fn emit_clone_into_ptr_inner(
        &mut self,
        dst: &str,
        src: &str,
        ty: &CgTy,
        visiting: &mut HashSet<String>,
    ) {
        if !self.is_droppable(ty) || self.contains_custom_drop(ty) {
            if ty.is_aggregate() {
                self.emit_memcpy(dst, src, ty);
            } else if !matches!(ty, CgTy::Void) {
                let ll = ty.llvm_name(self.opts.target);
                let tmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {tmp} = load {ll}, ptr {src}").unwrap();
                writeln!(self.body_ir, "  store {ll} {tmp}, ptr {dst}").unwrap();
            }
            return;
        }
        let sz = self.opts.target.size_ty();
        match ty {
            CgTy::DmString => {
                self.emit_string_clone(dst, src);
            }
            CgTy::DmShared(_) => {
                let s = self.fresh_tmp();
                let r = self.fresh_tmp();
                writeln!(self.body_ir, "  {s} = load ptr, ptr {src}").unwrap();
                writeln!(self.body_ir, "  {r} = call ptr @dm_shared_retain(ptr {s})").unwrap();
                writeln!(self.body_ir, "  store ptr {r}, ptr {dst}").unwrap();
            }
            CgTy::Box(inner) => {
                let s = self.fresh_tmp();
                let r = self.fresh_tmp();
                let clone_fn = self.ensure_box_clone_fn(inner);
                writeln!(self.body_ir, "  {s} = load ptr, ptr {src}").unwrap();
                writeln!(self.body_ir, "  {r} = call ptr @{clone_fn}(ptr {s})").unwrap();
                writeln!(self.body_ir, "  store ptr {r}, ptr {dst}").unwrap();
            }
            CgTy::DmArray(elem_ty) => {
                let (src_data, len) = self.hoist_array_data_and_len(src);
                let esz = elem_ty
                    .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
                    .max(1);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_array_with_capacity(ptr {dst}, {sz} {esz}, {sz} {len})"
                )
                .unwrap();
                let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                if !self.is_droppable(elem_ty) {
                    // POD fast path: single bulk `llvm.memcpy` instead of O(N) runtime push calls.
                    let nz = self.fresh_tmp();
                    let cp_l = self.fresh_lbl("arr_cl_cp");
                    let done_l = self.fresh_lbl("arr_cl_done");
                    writeln!(self.body_ir, "  {nz} = icmp ne {sz} {len}, 0").unwrap();
                    writeln!(self.body_ir, "  br i1 {nz}, label %{cp_l}, label %{done_l}").unwrap();
                    writeln!(self.body_ir, "{cp_l}:").unwrap();
                    let dst_data = self.fresh_tmp();
                    let bytes = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {dst_data} = load ptr, ptr {dst}, !tbaa !{hdr_tbaa}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {bytes} = mul nuw {sz} {len}, {esz}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  call void @llvm.memcpy.p0.p0.{sz}(ptr {dst_data}, ptr {src_data}, {sz} {bytes}, i1 false)"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  br label %{done_l}").unwrap();
                    writeln!(self.body_ir, "{done_l}:").unwrap();
                    let dst_len_gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {dst_len_gep} = getelementptr inbounds nuw %DmArray, ptr {dst}, i32 0, i32 1"
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  store {sz} {len}, ptr {dst_len_gep}, !tbaa !{hdr_tbaa}"
                    )
                    .unwrap();
                } else if self.can_direct_gep_array_elem_checked(elem_ty) {
                    // Droppable elements (e.g. Array[String]): clone directly into `dst_data[i]`
                    // with zero `@dm_array_get_ptr` / `@dm_array_push` calls.
                    let dst_data = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {dst_data} = load ptr, ptr {dst}, !tbaa !{hdr_tbaa}"
                    )
                    .unwrap();
                    let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
                    let idx = self.alloc_and_init_slot(&Val {
                        reg: "0".to_string(),
                        ty: CgTy::U64,
                    });
                    let len64 = self.from_size_val(len.clone());
                    let c_l = self.fresh_lbl("arr_cl_c");
                    let b_l = self.fresh_lbl("arr_cl_b");
                    let e_l = self.fresh_lbl("arr_cl_e");
                    writeln!(self.body_ir, "  br label %{c_l}").unwrap();
                    writeln!(self.body_ir, "{c_l}:").unwrap();
                    let i = self.load_slot(&idx);
                    let cmp = self.fresh_tmp();
                    writeln!(self.body_ir, "  {cmp} = icmp ult i64 {}, {}", i.reg, len64.reg).unwrap();
                    writeln!(self.body_ir, "  br i1 {cmp}, label %{b_l}, label %{e_l}").unwrap();
                    writeln!(self.body_ir, "{b_l}:").unwrap();
                    let isz = self.coerce_size(i.clone());
                    let src_ep = self.fresh_tmp();
                    let dst_ep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {src_ep} = getelementptr inbounds nuw {elem_ll}, ptr {src_data}, {sz} {}",
                        isz.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {dst_ep} = getelementptr inbounds nuw {elem_ll}, ptr {dst_data}, {sz} {}",
                        isz.reg
                    )
                    .unwrap();
                    self.emit_clone_into_ptr_inner(&dst_ep, &src_ep, elem_ty, visiting);
                    let ni = self.fresh_tmp();
                    writeln!(self.body_ir, "  {ni} = add nuw i64 {}, 1", i.reg).unwrap();
                    writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                    writeln!(self.body_ir, "  br label %{c_l}").unwrap();
                    writeln!(self.body_ir, "{e_l}:").unwrap();
                    let dst_len_gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {dst_len_gep} = getelementptr inbounds nuw %DmArray, ptr {dst}, i32 0, i32 1"
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  store {sz} {len}, ptr {dst_len_gep}, !tbaa !{hdr_tbaa}"
                    )
                    .unwrap();
                } else {
                    let idx = self.alloc_and_init_slot(&Val {
                        reg: "0".to_string(),
                        ty: CgTy::U64,
                    });
                    let len64 = self.from_size_val(len);
                    let c_l = self.fresh_lbl("arr_cl_c");
                    let b_l = self.fresh_lbl("arr_cl_b");
                    let e_l = self.fresh_lbl("arr_cl_e");
                    writeln!(self.body_ir, "  br label %{c_l}").unwrap();
                    writeln!(self.body_ir, "{c_l}:").unwrap();
                    let i = self.load_slot(&idx);
                    let cmp = self.fresh_tmp();
                    writeln!(self.body_ir, "  {cmp} = icmp ult i64 {}, {}", i.reg, len64.reg).unwrap();
                    writeln!(self.body_ir, "  br i1 {cmp}, label %{b_l}, label %{e_l}").unwrap();
                    writeln!(self.body_ir, "{b_l}:").unwrap();
                    let isz = self.coerce_size(i.clone());
                    let src_ep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {src_ep} = call ptr @dm_array_get_ptr(ptr {src}, {sz} {})",
                        isz.reg
                    )
                    .unwrap();
                    let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
                    let tmp_elem = self.fresh_tmp();
                    writeln!(self.entry_allocas, "  {tmp_elem} = alloca {elem_ll}").unwrap();
                    self.emit_clone_into_ptr_inner(&tmp_elem, &src_ep, elem_ty, visiting);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst}, ptr {tmp_elem})"
                    )
                    .unwrap();
                    let ni = self.fresh_tmp();
                    writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
                    writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                    writeln!(self.body_ir, "  br label %{c_l}").unwrap();
                    writeln!(self.body_ir, "{e_l}:").unwrap();
                }
            }
            CgTy::FixedArray(elem_ty, n) => {
                self.emit_memcpy(dst, src, ty);
                if self.is_droppable(elem_ty) && *n > 0 {
                    let elt_ll = elem_ty.llvm_slot_name(self.opts.target);
                    let idx = self.alloc_and_init_slot(&Val {
                        reg: "0".to_string(),
                        ty: CgTy::I64,
                    });
                    let c_l = self.fresh_lbl("fa_cl_c");
                    let b_l = self.fresh_lbl("fa_cl_b");
                    let e_l = self.fresh_lbl("fa_cl_e");
                    writeln!(self.body_ir, "  br label %{c_l}").unwrap();
                    writeln!(self.body_ir, "{c_l}:").unwrap();
                    let i = self.load_slot(&idx);
                    let cmp = self.fresh_tmp();
                    writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {n}", i.reg).unwrap();
                    writeln!(self.body_ir, "  br i1 {cmp}, label %{b_l}, label %{e_l}").unwrap();
                    writeln!(self.body_ir, "{b_l}:").unwrap();
                    let sp = self.fresh_tmp();
                    let dp = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {sp} = getelementptr inbounds [{n} x {elt_ll}], ptr {src}, i64 0, i64 {}",
                        i.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {dp} = getelementptr inbounds [{n} x {elt_ll}], ptr {dst}, i64 0, i64 {}",
                        i.reg
                    )
                    .unwrap();
                    self.emit_clone_into_ptr_inner(&dp, &sp, elem_ty, visiting);
                    let ni = self.fresh_tmp();
                    writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
                    writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                    writeln!(self.body_ir, "  br label %{c_l}").unwrap();
                    writeln!(self.body_ir, "{e_l}:").unwrap();
                }
            }
            CgTy::Struct(sname) => {
                self.emit_memcpy(dst, src, ty);
                if !visiting.insert(format!("s:{sname}")) {
                    return;
                }
                if let Some(layout) = self.structs.get(sname).cloned() {
                    for (idx, (_, fty)) in layout.fields.iter().enumerate() {
                        if self.is_droppable(fty) {
                            let lidx = layout.llvm_field_idx(idx);
                            let sp = self.fresh_tmp();
                            let dp = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {sp} = getelementptr inbounds %struct.{sname}, ptr {src}, i32 0, i32 {lidx}"
                            )
                            .unwrap();
                            writeln!(
                                self.body_ir,
                                "  {dp} = getelementptr inbounds %struct.{sname}, ptr {dst}, i32 0, i32 {lidx}"
                            )
                            .unwrap();
                            self.emit_clone_into_ptr_inner(&dp, &sp, fty, visiting);
                        }
                    }
                }
                visiting.remove(&format!("s:{sname}"));
            }
            CgTy::Option(inner) => {
                if let CgTy::Box(box_inner) = inner.as_ref() {
                    let s = self.fresh_tmp();
                    let r = self.fresh_tmp();
                    let clone_fn = self.ensure_box_clone_fn(box_inner);
                    writeln!(self.body_ir, "  {s} = load ptr, ptr {src}").unwrap();
                    writeln!(self.body_ir, "  {r} = call ptr @{clone_fn}(ptr {s})").unwrap();
                    writeln!(self.body_ir, "  store ptr {r}, ptr {dst}").unwrap();
                } else {
                    self.emit_memcpy(dst, src, ty);
                    if self.is_droppable(inner) {
                        let ll = ty.llvm_name(self.opts.target);
                        let tag = self.load_tag_i8(&ll, src);
                        let is_some = self.fresh_tmp();
                        let s_l = self.fresh_lbl("opt_cl_s");
                        let d_l = self.fresh_lbl("opt_cl_d");
                        writeln!(self.body_ir, "  {is_some} = icmp eq i8 {tag}, 1").unwrap();
                        writeln!(self.body_ir, "  br i1 {is_some}, label %{s_l}, label %{d_l}").unwrap();
                        writeln!(self.body_ir, "{s_l}:").unwrap();
                        let sp = self.fresh_tmp();
                        let dp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {sp} = getelementptr inbounds {ll}, ptr {src}, i32 0, i32 1").unwrap();
                        writeln!(self.body_ir, "  {dp} = getelementptr inbounds {ll}, ptr {dst}, i32 0, i32 1").unwrap();
                        self.emit_clone_into_ptr_inner(&dp, &sp, inner, visiting);
                        writeln!(self.body_ir, "  br label %{d_l}").unwrap();
                        writeln!(self.body_ir, "{d_l}:").unwrap();
                    }
                }
            }
            CgTy::Result(ok, err) => {
                self.emit_memcpy(dst, src, ty);
                let ok_d = self.is_droppable(ok);
                let err_d = self.is_droppable(err);
                if ok_d || err_d {
                    let ll = ty.llvm_name(self.opts.target);
                    let tag = self.load_tag_i8(&ll, src);
                    let is_ok = self.fresh_tmp();
                    let ok_l = self.fresh_lbl("res_cl_ok");
                    let err_l = self.fresh_lbl("res_cl_err");
                    let d_l = self.fresh_lbl("res_cl_d");
                    writeln!(self.body_ir, "  {is_ok} = icmp eq i8 {tag}, 1").unwrap();
                    writeln!(self.body_ir, "  br i1 {is_ok}, label %{ok_l}, label %{err_l}").unwrap();
                    writeln!(self.body_ir, "{ok_l}:").unwrap();
                    if ok_d {
                        let sp = self.fresh_tmp();
                        let dp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {sp} = getelementptr inbounds {ll}, ptr {src}, i32 0, i32 1").unwrap();
                        writeln!(self.body_ir, "  {dp} = getelementptr inbounds {ll}, ptr {dst}, i32 0, i32 1").unwrap();
                        self.emit_clone_into_ptr_inner(&dp, &sp, ok, visiting);
                    }
                    writeln!(self.body_ir, "  br label %{d_l}").unwrap();
                    writeln!(self.body_ir, "{err_l}:").unwrap();
                    if err_d {
                        let sp = self.fresh_tmp();
                        let dp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {sp} = getelementptr inbounds {ll}, ptr {src}, i32 0, i32 1").unwrap();
                        writeln!(self.body_ir, "  {dp} = getelementptr inbounds {ll}, ptr {dst}, i32 0, i32 1").unwrap();
                        self.emit_clone_into_ptr_inner(&dp, &sp, err, visiting);
                    }
                    writeln!(self.body_ir, "  br label %{d_l}").unwrap();
                    writeln!(self.body_ir, "{d_l}:").unwrap();
                }
            }
            CgTy::Tuple(elems) => {
                self.emit_memcpy(dst, src, ty);
                let ll = ty.llvm_name(self.opts.target);
                for (idx, ety) in elems.iter().enumerate() {
                    if self.is_droppable(ety) {
                        let sp = self.fresh_tmp();
                        let dp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {sp} = getelementptr inbounds {ll}, ptr {src}, i32 0, i32 {idx}").unwrap();
                        writeln!(self.body_ir, "  {dp} = getelementptr inbounds {ll}, ptr {dst}, i32 0, i32 {idx}").unwrap();
                        self.emit_clone_into_ptr_inner(&dp, &sp, ety, visiting);
                    }
                }
            }
            CgTy::PayloadEnum(name) => {
                self.emit_memcpy(dst, src, ty);
                let key = format!("enum:{name}");
                if !visiting.insert(key.clone()) {
                    return;
                }
                if let Some(elayout) = self.payload_enums.get(name).cloned() {
                    let tag_ty = elayout.tag_llvm_ty();
                    let mut droppable_variants: Vec<EnumVariantLayout> = Vec::new();
                    for vl in elayout.variants.values() {
                        if vl.field_tys.iter().any(|ft| self.is_droppable(ft)) {
                            droppable_variants.push(vl.clone());
                        }
                    }
                    droppable_variants.sort_by_key(|vl| vl.tag);
                    if !droppable_variants.is_empty() {
                        let tag = self.fresh_tmp();
                        writeln!(self.body_ir, "  {tag} = load {tag_ty}, ptr {src}").unwrap();
                        let done_lbl = self.fresh_lbl("penum_cl_done");
                        for vl in droppable_variants {
                            let match_lbl = self.fresh_lbl("penum_cl_arm");
                            let next_lbl = self.fresh_lbl("penum_cl_next");
                            let cmp = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {cmp} = icmp eq {tag_ty} {tag}, {}",
                                vl.tag
                            )
                            .unwrap();
                            writeln!(
                                self.body_ir,
                                "  br i1 {cmp}, label %{match_lbl}, label %{next_lbl}"
                            )
                            .unwrap();
                            writeln!(self.body_ir, "{match_lbl}:").unwrap();
                            for (fty, &foff) in
                                vl.field_tys.iter().zip(vl.field_offsets.iter())
                            {
                                if self.is_droppable(fty) {
                                    let sp = self.emit_byte_offset_gep(src, foff);
                                    let dp = self.emit_byte_offset_gep(dst, foff);
                                    self.emit_clone_into_ptr_inner(&dp, &sp, fty, visiting);
                                }
                            }
                            writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                            writeln!(self.body_ir, "{next_lbl}:").unwrap();
                        }
                        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                        writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    }
                }
                visiting.remove(&key);
            }
            _ => {
                if ty.is_aggregate() {
                    self.emit_memcpy(dst, src, ty);
                }
            }
        }
    }

    pub(crate) fn emit_join_and_free_task_scope(&mut self, scope_arr_ptr: &str) {
        let sz = self.opts.target.size_ty();
        let len = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {len} = call {sz} @dm_array_len(ptr {scope_arr_ptr})"
        )
        .unwrap();
        let len64 = self.from_size_val(len);
        let idx = self.alloc_and_init_slot(&Val {
            reg: len64.reg,
            ty: CgTy::I64,
        });
        let c_l = self.fresh_lbl("ts_join_c");
        let b_l = self.fresh_lbl("ts_join_b");
        let e_l = self.fresh_lbl("ts_join_e");
        writeln!(self.body_ir, "  br label %{c_l}").unwrap();
        writeln!(self.body_ir, "{c_l}:").unwrap();
        let cur = self.load_slot(&idx);
        let has_more = self.fresh_tmp();
        writeln!(self.body_ir, "  {has_more} = icmp sgt i64 {}, 0", cur.reg).unwrap();
        writeln!(self.body_ir, "  br i1 {has_more}, label %{b_l}, label %{e_l}").unwrap();
        writeln!(self.body_ir, "{b_l}:").unwrap();
        let prev = self.fresh_tmp();
        writeln!(self.body_ir, "  {prev} = sub i64 {}, 1", cur.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {prev}, ptr {}", idx.ptr).unwrap();
        let psz = self.coerce_size(Val {
            reg: prev,
            ty: CgTy::I64,
        });
        let slot_p = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {slot_p} = call ptr @dm_array_get_ptr(ptr {scope_arr_ptr}, {sz} {})",
            psz.reg
        )
        .unwrap();
        let node = self.fresh_tmp();
        writeln!(self.body_ir, "  {node} = load ptr, ptr {slot_p}").unwrap();
        let th = self.fresh_tmp();
        writeln!(self.body_ir, "  {th} = load ptr, ptr {node}").unwrap();
        writeln!(self.body_ir, "  call void @dm_task_join(ptr {th})").unwrap();
        writeln!(self.body_ir, "  store ptr null, ptr {node}").unwrap();
        writeln!(self.body_ir, "  call void @dm_rt_ffi_free(ptr {node})").unwrap();
        writeln!(self.body_ir, "  br label %{c_l}").unwrap();
        writeln!(self.body_ir, "{e_l}:").unwrap();
        writeln!(
            self.body_ir,
            "  call void @dm_array_free(ptr {scope_arr_ptr})"
        )
        .unwrap();
    }

    pub(crate) fn emit_auto_join_task_scopes_from(&mut self, fctx: &FnEmitCtx, start_drop_depth: usize) {
        for (scope_arr, drop_depth) in fctx.task_scopes.iter().rev() {
            if *drop_depth >= start_drop_depth {
                self.emit_join_and_free_task_scope(scope_arr);
            }
        }
    }

    pub(crate) fn emit_auto_join_all_task_scopes(&mut self, fctx: &FnEmitCtx) {
        for (scope_arr, _) in fctx.task_scopes.iter().rev() {
            self.emit_join_and_free_task_scope(scope_arr);
        }
    }

    pub(crate) fn emit_unlock_guards_from(&mut self, fctx: &FnEmitCtx, start_drop_depth: usize) {
        for (mtx_ptr, drop_depth, _) in fctx.lock_guards.iter().rev() {
            if *drop_depth >= start_drop_depth {
                writeln!(self.body_ir, "  call void @dm_sync_mutex_unlock(ptr {mtx_ptr})").unwrap();
            }
        }
    }

    pub(crate) fn emit_unlock_all_guards(&mut self, fctx: &FnEmitCtx) {
        for (mtx_ptr, _, _) in fctx.lock_guards.iter().rev() {
            writeln!(self.body_ir, "  call void @dm_sync_mutex_unlock(ptr {mtx_ptr})").unwrap();
        }
    }

    pub(crate) fn register_owned_local(&mut self, name: &str, slot: &LocalSlot, fctx: &mut FnEmitCtx) {
        if !self.is_droppable(&slot.ty) {
            return;
        }
        let flag = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {flag} = alloca i1").unwrap();
        writeln!(self.entry_allocas, "  store i1 false, ptr {flag}").unwrap();
        writeln!(self.body_ir, "  store i1 true, ptr {flag}").unwrap();
        if let Some(scope) = fctx.drop_scopes.last_mut() {
            scope.push(DropVar {
                name: name.to_string(),
                ptr: slot.ptr.clone(),
                ty: slot.ty.clone(),
                flag_ptr: flag,
            });
        }
    }

    pub(crate) fn register_owned_local_in_fn_scope(
        &mut self,
        name: &str,
        slot: &LocalSlot,
        fctx: &mut FnEmitCtx,
    ) {
        if !self.is_droppable(&slot.ty) || slot.ptr.starts_with("%arg_") {
            return;
        }
        let flag = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {flag} = alloca i1").unwrap();
        writeln!(self.entry_allocas, "  store i1 false, ptr {flag}").unwrap();
        writeln!(self.body_ir, "  store i1 true, ptr {flag}").unwrap();
        if let Some(scope) = fctx.drop_scopes.first_mut() {
            scope.push(DropVar {
                name: name.to_string(),
                ptr: slot.ptr.clone(),
                ty: slot.ty.clone(),
                flag_ptr: flag,
            });
        }
    }

    pub(crate) fn find_drop_var(&self, name: &str, fctx: &FnEmitCtx) -> Option<DropVar> {
        for scope in fctx.drop_scopes.iter().rev() {
            if let Some(dv) = scope.iter().rev().find(|d| d.name == name) {
                return Some(dv.clone());
            }
        }
        None
    }

    pub(crate) fn mark_local_moved(&mut self, name: &str, fctx: &mut FnEmitCtx) {
        if let Some(dv) = self.find_drop_var(name, fctx) {
            writeln!(self.body_ir, "  store i1 false, ptr {}", dv.flag_ptr).unwrap();
        }
    }

    pub(crate) fn mark_ptr_moved(&mut self, ptr: &str, fctx: &mut FnEmitCtx) {
        for scope in fctx.drop_scopes.iter().rev() {
            for dv in scope.iter().rev() {
                if dv.ptr == ptr {
                    writeln!(self.body_ir, "  store i1 false, ptr {}", dv.flag_ptr).unwrap();
                    return;
                }
            }
        }
    }

    /// Lowers `take <inner>`.
    ///
    /// - For owned locals tracked by a `DropVar`, marks the dynamic liveness flag `false`.
    /// - For mutable places without their own `DropVar` (`@field`, `obj.field`, `arr[i]`,
    ///   `Locked[T].lock!` guard bindings, `mut` params), evaluates the place address once,
    ///   moves the value into a fresh temporary BEFORE neutralizing the source slot in memory.
    ///   That guarantees any subsequent drop of the source slot — whether from immediately
    ///   reassigning `@field = fresh` or from the enclosing owner dropping on early return —
    ///   is a safe no-op with zero UAF / double-free.
    pub(crate) fn emit_take_expr(&mut self, inner: &Expr, fctx: &mut FnEmitCtx) -> Val {
        if let ExprKind::Ident(name) = &inner.kind {
            if self.find_drop_var(name, fctx).is_some() {
                let v = self.emit_expr(inner, fctx);
                self.mark_local_moved(name, fctx);
                return v;
            }
        }

        let is_mutable_place = matches!(
            inner.kind,
            ExprKind::FieldRef(_)
                | ExprKind::FieldAccess { safe_nav: false, .. }
                | ExprKind::Index { .. }
        ) || matches!(
            &inner.kind,
            ExprKind::Ident(name)
                if fctx
                    .lock_guards
                    .iter()
                    .any(|(_, _, bp)| bp.as_deref() == Some(name.as_str()))
                    || fctx.mut_params.contains(name)
        );

        if is_mutable_place {
            if let Some((lptr, lty)) = self.emit_lvalue_ptr(inner, fctx) {
                if self.is_droppable(&lty) {
                    let moved_val = if lty.is_aggregate() {
                        let tmp = self.alloc_agg(&lty);
                        self.emit_memcpy(&tmp.reg, &lptr, &lty);
                        tmp
                    } else {
                        self.load_slot(&LocalSlot {
                            ptr: lptr.clone(),
                            ty: lty.clone(),
                        })
                    };
                    self.emit_neutralize_moved_slot(&lptr, &lty);
                    return moved_val;
                }
                return self.load_slot(&LocalSlot {
                    ptr: lptr,
                    ty: lty,
                });
            }
        }

        let v = self.emit_expr(inner, fctx);
        self.mark_expr_escaped(inner, fctx);
        v
    }

    /// Places a moved-out lvalue slot into a drop-safe neutralized state so any
    /// later `emit_drop_call(ptr, ty)` is a guaranteed no-op.
    pub(crate) fn emit_neutralize_moved_slot(&mut self, ptr: &str, ty: &CgTy) {
        let mut visiting = HashSet::new();
        self.emit_neutralize_moved_slot_inner(ptr, ty, &mut visiting);
    }

    fn emit_neutralize_moved_slot_inner(
        &mut self,
        ptr: &str,
        ty: &CgTy,
        visiting: &mut HashSet<String>,
    ) {
        if !self.is_droppable_inner(ty, visiting) {
            return;
        }
        match ty {
            CgTy::DmString => {
                // Valid empty SSO string (tag = DM_SSO_MAX != DM_TAG_HEAP): drop is a no-op.
                self.emit_string_new(ptr);
            }
            CgTy::DmArray(_) => {
                writeln!(self.body_ir, "  store %DmArray zeroinitializer, ptr {ptr}").unwrap();
            }
            CgTy::DmPool(_) => {
                writeln!(self.body_ir, "  store %DmPool zeroinitializer, ptr {ptr}").unwrap();
            }
            CgTy::DmShared(_) | CgTy::Box(_) | CgTy::DmRegion => {
                writeln!(self.body_ir, "  store ptr null, ptr {ptr}").unwrap();
            }
            CgTy::Option(inner) => {
                if matches!(inner.as_ref(), CgTy::Box(_)) {
                    writeln!(self.body_ir, "  store ptr null, ptr {ptr}").unwrap();
                } else {
                    let opt_ll = ty.llvm_name(self.opts.target);
                    writeln!(self.body_ir, "  store {opt_ll} zeroinitializer, ptr {ptr}").unwrap();
                }
            }
            CgTy::Result(_, _) => {
                let res_ll = ty.llvm_name(self.opts.target);
                writeln!(self.body_ir, "  store {res_ll} zeroinitializer, ptr {ptr}").unwrap();
                let tag_p = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {tag_p} = getelementptr inbounds {res_ll}, ptr {ptr}, i32 0, i32 0"
                )
                .unwrap();
                writeln!(self.body_ir, "  store i8 2, ptr {tag_p}").unwrap();
            }
            CgTy::PayloadEnum(name) => {
                let key = format!("enum:{name}");
                if !visiting.insert(key.clone()) {
                    return;
                }
                if let Some(elayout) = self.payload_enums.get(name).cloned() {
                    let ell = ty.llvm_name(self.opts.target);
                    let tag_ty = elayout.tag_llvm_ty();
                    writeln!(self.body_ir, "  store {ell} zeroinitializer, ptr {ptr}").unwrap();
                    writeln!(self.body_ir, "  store {tag_ty} -1, ptr {ptr}").unwrap();
                }
                visiting.remove(&key);
            }
            CgTy::Struct(name) => {
                if !visiting.insert(name.clone()) {
                    return;
                }
                if let Some(layout) = self.structs.get(name).cloned() {
                    for (idx, (_, fty)) in layout.fields.iter().enumerate() {
                        if self.is_droppable_inner(fty, visiting) {
                            let lidx = layout.llvm_field_idx(idx);
                            let fgep = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {fgep} = getelementptr inbounds %struct.{name}, ptr {ptr}, i32 0, i32 {lidx}"
                            )
                            .unwrap();
                            self.emit_neutralize_moved_slot_inner(&fgep, fty, visiting);
                        }
                    }
                }
                visiting.remove(name);
            }
            CgTy::Tuple(elems) => {
                let tup_ll = ty.llvm_name(self.opts.target);
                for (idx, ety) in elems.iter().enumerate() {
                    if self.is_droppable_inner(ety, visiting) {
                        let gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {gep} = getelementptr inbounds {tup_ll}, ptr {ptr}, i32 0, i32 {idx}"
                        )
                        .unwrap();
                        self.emit_neutralize_moved_slot_inner(&gep, ety, visiting);
                    }
                }
            }
            CgTy::FixedArray(elem, n) if *n > 0 && self.is_droppable_inner(elem, visiting) => {
                let sz = self.opts.target.size_ty();
                let fa_ll = ty.llvm_name(self.opts.target);
                let idx_ptr = self.fresh_tmp();
                writeln!(self.entry_allocas, "  {idx_ptr} = alloca {sz}").unwrap();
                writeln!(self.body_ir, "  store {sz} 0, ptr {idx_ptr}").unwrap();
                let cond_lbl = self.fresh_lbl("fa_neut_c");
                let body_lbl = self.fresh_lbl("fa_neut_b");
                let done_lbl = self.fresh_lbl("fa_neut_d");
                writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                writeln!(self.body_ir, "{cond_lbl}:").unwrap();
                let iv = self.fresh_tmp();
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {iv} = load {sz}, ptr {idx_ptr}").unwrap();
                writeln!(self.body_ir, "  {cmp} = icmp ult {sz} {iv}, {n}").unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {cmp}, label %{body_lbl}, label %{done_lbl}"
                )
                .unwrap();
                writeln!(self.body_ir, "{body_lbl}:").unwrap();
                let egep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {egep} = getelementptr inbounds {fa_ll}, ptr {ptr}, {sz} 0, {sz} {iv}"
                )
                .unwrap();
                self.emit_neutralize_moved_slot_inner(&egep, elem, visiting);
                let next = self.fresh_tmp();
                writeln!(self.body_ir, "  {next} = add {sz} {iv}, 1").unwrap();
                writeln!(self.body_ir, "  store {sz} {next}, ptr {idx_ptr}").unwrap();
                writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                writeln!(self.body_ir, "{done_lbl}:").unwrap();
            }
            _ => {}
        }
    }

    pub(crate) fn materialize_return_val(&mut self, expr: &Expr, val: Val, fctx: &mut FnEmitCtx) -> Val {
        let target_ret_ty = fctx
            .inline_ret_stack
            .last()
            .map(|f| &f.ret_ty)
            .unwrap_or(&fctx.ret_ty);
        // When returning a non-droppable borrowed view (e.g. `StrView`, `Bytes`, `Option[StrView]`)
        // coerced from a `String` (such as `@field` on `self` or a borrowed `s: String` param),
        // NEVER clone into a callee-local stack alloca: cloning an SSO `String` onto the callee's
        // stack produces a dangling `StrView` pointer on return (and leaks heap strings).
        if !self.is_droppable(target_ret_ty) && matches!(val.ty, CgTy::DmString) {
            return val;
        }
        if self.is_droppable(&val.ty)
            && !self.contains_custom_drop(&val.ty)
            && !self.expr_produces_fresh_owned(expr, fctx)
        {
            self.clone_val(&val)
        } else {
            self.mark_expr_escaped(expr, fctx);
            val
        }
    }

    pub(crate) fn clone_val(&mut self, val: &Val) -> Val {
        if val.ty.is_aggregate() {
            let cloned = self.alloc_agg(&val.ty);
            self.emit_clone_into_ptr(&cloned.reg, &val.reg, &val.ty);
            cloned
        } else {
            let src_slot = self.store_to_slot(val);
            let dst_slot = self.alloc_agg(&val.ty);
            self.emit_clone_into_ptr(&dst_slot.reg, &src_slot.ptr, &val.ty);
            self.load_slot(&LocalSlot {
                ptr: dst_slot.reg,
                ty: val.ty.clone(),
            })
        }
    }

    pub(crate) fn emit_box_value(&mut self, owned_val: Val) -> Val {
        let sz = self.opts.target.size_ty();
        let esz = owned_val
            .ty
            .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
            .max(1);
        let ptr = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {ptr} = call ptr @dm_rt_box_alloc({sz} {esz})"
        )
        .unwrap();
        if !matches!(owned_val.ty, CgTy::Void) {
            self.store_into_ptr(&ptr, &owned_val);
        }
        Val {
            reg: ptr,
            ty: CgTy::Box(Box::new(owned_val.ty)),
        }
    }

    pub(crate) fn emit_unbox_borrow(&mut self, box_val: &Val, inner_ty: &CgTy) -> Val {
        if matches!(inner_ty, CgTy::Void) {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        } else if inner_ty.is_aggregate() {
            Val {
                reg: box_val.reg.clone(),
                ty: inner_ty.clone(),
            }
        } else {
            let ll = inner_ty.llvm_name(self.opts.target);
            let loaded = self.fresh_tmp();
            writeln!(self.body_ir, "  {loaded} = load {ll}, ptr {}", box_val.reg).unwrap();
            Val {
                reg: loaded,
                ty: inner_ty.clone(),
            }
        }
    }

    pub(crate) fn ensure_box_drop_fn(&mut self, elem_ty: &CgTy) -> String {
        let mangle = elem_ty.mangle();
        if let Some(existing) = self.box_drop_fns.get(&mangle) {
            return existing.clone();
        }
        let fn_name = format!("__dm_box_drop_{mangle}");
        self.box_drop_fns.insert(mangle, fn_name.clone());

        let saved_body = std::mem::take(&mut self.body_ir);
        let saved_allocas = std::mem::take(&mut self.entry_allocas);
        let is_nonnull = self.fresh_tmp();
        let drop_lbl = self.fresh_lbl("box_drop_nn");
        let done_lbl = self.fresh_lbl("box_drop_done");
        writeln!(self.body_ir, "  {is_nonnull} = icmp ne ptr %p, null").unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {is_nonnull}, label %{drop_lbl}, label %{done_lbl}"
        )
        .unwrap();
        writeln!(self.body_ir, "{drop_lbl}:").unwrap();
        if self.is_droppable(elem_ty) {
            self.emit_drop_call("%p", elem_ty);
        }
        writeln!(self.body_ir, "  call void @dm_rt_box_free(ptr %p)").unwrap();
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
        writeln!(self.body_ir, "{done_lbl}:").unwrap();

        let drop_body = std::mem::replace(&mut self.body_ir, saved_body);
        let drop_allocas = std::mem::replace(&mut self.entry_allocas, saved_allocas);

        let mut fn_ir = String::new();
        writeln!(fn_ir, "define internal void @{fn_name}(ptr %p) {{").unwrap();
        writeln!(fn_ir, "entry:").unwrap();
        fn_ir.push_str(&drop_allocas);
        fn_ir.push_str(&drop_body);
        writeln!(fn_ir, "  ret void").unwrap();
        writeln!(fn_ir, "}}\n").unwrap();
        self.outlined_fns.push_str(&fn_ir);
        fn_name
    }

    pub(crate) fn ensure_box_clone_fn(&mut self, elem_ty: &CgTy) -> String {
        let mangle = elem_ty.mangle();
        if let Some(existing) = self.box_clone_fns.get(&mangle) {
            return existing.clone();
        }
        let fn_name = format!("__dm_box_clone_{mangle}");
        self.box_clone_fns.insert(mangle, fn_name.clone());

        let saved_body = std::mem::take(&mut self.body_ir);
        let saved_allocas = std::mem::take(&mut self.entry_allocas);
        let sz = self.opts.target.size_ty();
        let esz = elem_ty
            .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
            .max(1);
        let is_nonnull = self.fresh_tmp();
        let clone_lbl = self.fresh_lbl("box_clone_nn");
        let null_lbl = self.fresh_lbl("box_clone_null");
        writeln!(self.body_ir, "  {is_nonnull} = icmp ne ptr %src, null").unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {is_nonnull}, label %{clone_lbl}, label %{null_lbl}"
        )
        .unwrap();
        writeln!(self.body_ir, "{clone_lbl}:").unwrap();
        let dst = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {dst} = call ptr @dm_rt_box_alloc({sz} {esz})"
        )
        .unwrap();
        self.emit_clone_into_ptr(&dst, "%src", elem_ty);
        writeln!(self.body_ir, "  ret ptr {dst}").unwrap();
        writeln!(self.body_ir, "{null_lbl}:").unwrap();
        writeln!(self.body_ir, "  ret ptr null").unwrap();

        let clone_body = std::mem::replace(&mut self.body_ir, saved_body);
        let clone_allocas = std::mem::replace(&mut self.entry_allocas, saved_allocas);

        let mut fn_ir = String::new();
        writeln!(fn_ir, "define internal ptr @{fn_name}(ptr %src) {{").unwrap();
        writeln!(fn_ir, "entry:").unwrap();
        fn_ir.push_str(&clone_allocas);
        fn_ir.push_str(&clone_body);
        writeln!(fn_ir, "}}\n").unwrap();
        self.outlined_fns.push_str(&fn_ir);
        fn_name
    }

    pub(crate) fn coerce_and_materialize_sink(
        &mut self,
        expr: &Expr,
        val: Val,
        target: &CgTy,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        if let CgTy::Box(dst_inner) = target {
            if !matches!(val.ty, CgTy::Box(_)) {
                let cv = self.coerce_val(val, dst_inner);
                let owned = self.materialize_owned_sink(expr, cv, fctx);
                return self.emit_box_value(owned);
            }
        }
        if let CgTy::Option(opt_inner) = target {
            if matches!(opt_inner.as_ref(), CgTy::Box(_)) && !matches!(val.ty, CgTy::Option(_)) {
                let boxed = self.coerce_and_materialize_sink(expr, val, opt_inner, fctx);
                return self.make_some(boxed);
            }
        }
        let cv = self.coerce_val(val, target);
        self.materialize_owned_sink(expr, cv, fctx)
    }

    pub(crate) fn materialize_owned_sink(&mut self, expr: &Expr, val: Val, fctx: &mut FnEmitCtx) -> Val {
        if !self.is_droppable(&val.ty) {
            return val;
        }
        if self.contains_custom_drop(&val.ty) {
            self.mark_expr_escaped(expr, fctx);
            return val;
        }
        let is_explicit_take = matches!(
            expr.kind,
            ExprKind::Unary {
                op: UnaryOp::Take,
                ..
            }
        );
        let is_fresh_non_ident = self.expr_produces_fresh_owned(expr, fctx)
            && !matches!(&expr.kind, ExprKind::Ident(n) if n != "None");
        if is_explicit_take || is_fresh_non_ident {
            self.mark_expr_escaped(expr, fctx);
            val
        } else {
            self.clone_val(&val)
        }
    }

    pub(crate) fn mark_expr_escaped(&mut self, expr: &Expr, fctx: &mut FnEmitCtx) {
        match &expr.kind {
            ExprKind::Ident(name) => self.mark_local_moved(name, fctx),
            ExprKind::Unary {
                op: UnaryOp::Take | UnaryOp::Try,
                expr: inner,
            } => self.mark_expr_escaped(inner, fctx),
            ExprKind::Spread(inner) => self.mark_expr_escaped(inner, fctx),
            ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) => {
                for e in elems {
                    self.mark_expr_escaped(e, fctx);
                }
            }
            ExprKind::OrControl { expr: inner, .. } => {
                self.mark_expr_escaped(inner, fctx);
            }
            ExprKind::Binary {
                op: BinOp::Coalesce,
                left,
                ..
            } => {
                self.mark_expr_escaped(left, fctx);
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "unwrap_or" {
                        self.mark_expr_escaped(base, fctx);
                        return;
                    }
                    if field == "new" {
                        let has_named = args.iter().any(|a| a.name.is_some());
                        if let ExprKind::Ident(bname) = &base.kind {
                            if !has_named
                                && self
                                    .method_metas
                                    .contains_key(&(bname.clone(), "new".to_string()))
                            {
                                return;
                            }
                            if let Some(layout) = self.structs.get(bname).cloned() {
                                for (pos, a) in args.iter().enumerate() {
                                    let fty = if let Some(ref aname) = a.name {
                                        layout
                                            .fields
                                            .iter()
                                            .find(|(n, _)| n == aname)
                                            .map(|(_, t)| t.clone())
                                    } else {
                                        layout.fields.get(pos).map(|(_, t)| t.clone())
                                    };
                                    if let Some(ft) = fty {
                                        if self.is_droppable(&ft) {
                                            self.mark_expr_escaped(&a.value, fctx);
                                        }
                                    }
                                }
                                return;
                            }
                        }
                    }
                }
                let is_wrap = match &callee.kind {
                    ExprKind::Ident(n) => {
                        if let Some(layout) = self.structs.get(n).cloned() {
                            for (pos, a) in args.iter().enumerate() {
                                let fty = if let Some(ref aname) = a.name {
                                    layout
                                        .fields
                                        .iter()
                                        .find(|(nm, _)| nm == aname)
                                        .map(|(_, t)| t.clone())
                                } else {
                                    layout.fields.get(pos).map(|(_, t)| t.clone())
                                };
                                if let Some(ft) = fty {
                                    if self.is_droppable(&ft) {
                                        self.mark_expr_escaped(&a.value, fctx);
                                    }
                                }
                            }
                            return;
                        }
                        matches!(n.as_str(), "Some" | "Ok" | "Err")
                            || self.generic_structs.contains_key(n)
                    }
                    ExprKind::Path { .. } => true,
                    ExprKind::FieldAccess { field, .. } => field == "new",
                    _ => false,
                };
                if is_wrap {
                    for a in args {
                        self.mark_expr_escaped(&a.value, fctx);
                    }
                }
            }
            _ => {}
        }
    }

    /// Recursively resolves the `CgTy` of a borrowed lvalue expression chain
    /// (variables, `@field`, `.field`, `[idx]`, `.first`/`.last`, `.unwrap`/`.unwrap_err`,
    /// `or ...`, `try ...`) so `expr_produces_fresh_owned` can accurately distinguish
    /// borrowed struct/tuple field projections from fresh method calls at arbitrary nesting depth.
    pub(crate) fn infer_lvalue_cgty(&self, expr: &Expr, fctx: &FnEmitCtx) -> Option<CgTy> {
        match &expr.kind {
            ExprKind::Ident(n) => fctx
                .locals
                .get(n)
                .map(|s| s.ty.clone())
                .or_else(|| self.statics.get(n).map(|(_, ty, _)| ty.clone())),
            ExprKind::FieldRef(field) => {
                let owner = fctx.owner.as_ref()?;
                let layout = self.structs.get(owner)?;
                layout
                    .fields
                    .iter()
                    .find(|(n, _)| n == field)
                    .map(|(_, t)| t.clone())
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => {
                let bty = self.infer_lvalue_cgty(base, fctx)?;
                let bty_deref = match &bty {
                    CgTy::Box(inner) => {
                        if matches!(field.as_str(), "value" | "unbox" | "into_inner") {
                            return Some((**inner).clone());
                        }
                        inner.as_ref()
                    }
                    CgTy::PoolCursor(inner) => {
                        if field == "handle" {
                            return Some(CgTy::DmHandle(inner.clone()));
                        }
                        inner.as_ref()
                    }
                    CgTy::DmShared(inner) => {
                        if matches!(
                            field.as_str(),
                            "get" | "clone" | "strong_count" | "ptr_eq?"
                        ) {
                            return None;
                        }
                        inner.as_ref()
                    }
                    other => other,
                };
                match (bty_deref, field.as_str()) {
                    (CgTy::Struct(sname), _) => {
                        let layout = self.structs.get(sname)?;
                        layout
                            .fields
                            .iter()
                            .find(|(n, _)| n == field)
                            .map(|(_, t)| t.clone())
                    }
                    (CgTy::Tuple(elems), _) => {
                        let idx: usize = field.parse().ok()?;
                        elems.get(idx).cloned()
                    }
                    (CgTy::DmArray(elem), "first" | "last") => Some((**elem).clone()),
                    _ => None,
                }
            }
            ExprKind::Index { base, .. } => match self.infer_lvalue_cgty(base, fctx)? {
                CgTy::DmArray(inner)
                | CgTy::FixedArray(inner, _)
                | CgTy::DmPool(inner) => Some(*inner),
                _ => None,
            },
            ExprKind::Call {
                callee,
                args,
                block: None,
                ..
            } if args.is_empty() => {
                if let ExprKind::FieldAccess {
                    base,
                    field,
                    safe_nav: false,
                } = &callee.kind
                {
                    let bty = self.infer_lvalue_cgty(base, fctx)?;
                    match (&bty, field.as_str()) {
                        (CgTy::DmArray(elem), "first" | "last") => Some((**elem).clone()),
                        _ => None,
                    }
                } else {
                    None
                }
            }
            ExprKind::OrControl { expr: inner, .. } => match self.infer_lvalue_cgty(inner, fctx)? {
                CgTy::Option(t) | CgTy::Result(t, _) => Some(*t),
                other => Some(other),
            },
            ExprKind::Unary {
                op: UnaryOp::Try,
                expr: inner,
            } => match self.infer_lvalue_cgty(inner, fctx)? {
                CgTy::Result(ok, _) => Some(*ok),
                CgTy::Option(t) => Some(*t),
                other => Some(other),
            },
            _ => None,
        }
    }

    pub(crate) fn expr_produces_fresh_owned(&self, expr: &Expr, fctx: &FnEmitCtx) -> bool {
        match &expr.kind {
            ExprKind::FieldRef(_) | ExprKind::Index { .. } => false,
            ExprKind::Ident(name) => {
                name == "None"
                    || self.find_drop_var(name, fctx).is_some()
                    || (!fctx.locals.contains_key(name)
                        && (self.fn_metas.contains_key(name)
                            || self
                                .module_fn_metas
                                .contains_key(&(self.current_module.clone(), name.clone()))
                            || fctx.owner.as_ref().is_some_and(|o| {
                                self.method_metas.contains_key(&(o.clone(), name.clone()))
                                    || self.struct_generics_origin.contains_key(o)
                            })))
            }
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Take => true,
                UnaryOp::Try => self.expr_produces_fresh_owned(inner, fctx),
                _ => false,
            },
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav,
            } => {
                if matches!(field.as_str(), "first" | "last") {
                    return false;
                }
                if field == "new" {
                    return true;
                }
                if let ExprKind::Ident(bname) = &base.kind {
                    if !fctx.locals.contains_key(bname)
                        && (matches!(
                            bname.as_str(),
                            "File"
                                | "Math"
                                | "Env"
                                | "Ffi"
                                | "Gpu"
                                | "String"
                                | "Array"
                                | "Pool"
                                | "Shared"
                                | "Box"
                        ) || self.structs.contains_key(bname)
                            || self.generic_structs.contains_key(bname)
                            || self.extern_fns.contains_key(&(bname.clone(), field.clone())))
                    {
                        return true;
                    }
                }
                if !*safe_nav && self.infer_lvalue_cgty(expr, fctx).is_some() {
                    return false;
                }
                if *safe_nav {
                    if let Some(CgTy::Option(inner)) = self.infer_lvalue_cgty(base, fctx) {
                        let inner_deref = match inner.as_ref() {
                            CgTy::Box(b) => b.as_ref(),
                            CgTy::PoolCursor(c) => c.as_ref(),
                            other => other,
                        };
                        if let CgTy::Struct(sname) = inner_deref {
                            if self
                                .structs
                                .get(sname)
                                .is_some_and(|l| l.fields.iter().any(|(n, _)| n == field))
                            {
                                return false;
                            }
                        }
                    }
                }
                true
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if matches!(field.as_str(), "first" | "last") {
                        return false;
                    }
                    if field == "unwrap_or" {
                        return self.expr_produces_fresh_owned(base, fctx)
                            && args
                                .first()
                                .is_some_and(|a| self.expr_produces_fresh_owned(&a.value, fctx));
                    }
                }
                true
            }
            ExprKind::OrControl { expr: inner, .. } => {
                self.expr_produces_fresh_owned(inner, fctx)
            }
            ExprKind::Binary {
                op: BinOp::Coalesce,
                left,
                right,
            } => {
                self.expr_produces_fresh_owned(left, fctx)
                    && self.expr_produces_fresh_owned(right, fctx)
            }
            ExprKind::If {
                then_branch,
                elsifs,
                else_branch,
                ..
            } => {
                let tail_fresh = |stmts: &[Stmt]| -> bool {
                    stmts
                        .last()
                        .and_then(|s| match &s.kind {
                            StmtKind::Expr(e) => {
                                if let ExprKind::Ident(n) = &e.kind {
                                    if let Some(rhs_fresh) = stmts.iter().rev().find_map(|st| {
                                        match &st.kind {
                                            StmtKind::TypedLet { name, value, .. } if name == n => {
                                                Some(self.expr_produces_fresh_owned(value, fctx))
                                            }
                                            StmtKind::Assign {
                                                target:
                                                    AssignTarget::Expr(Expr {
                                                        kind: ExprKind::Ident(t),
                                                        ..
                                                    }),
                                                value,
                                                ..
                                            } if t == n => {
                                                Some(self.expr_produces_fresh_owned(value, fctx))
                                            }
                                            _ => None,
                                        }
                                    }) {
                                        return Some(rhs_fresh);
                                    }
                                }
                                Some(self.expr_produces_fresh_owned(e, fctx))
                            }
                            _ => None,
                        })
                        .unwrap_or(true)
                };
                tail_fresh(then_branch)
                    && elsifs.iter().all(|(_, b)| tail_fresh(b))
                    && else_branch.as_deref().map(tail_fresh).unwrap_or(true)
            }
            ExprKind::Match { arms, .. } => arms.iter().all(|a| {
                a.body
                    .last()
                    .and_then(|s| match &s.kind {
                        StmtKind::Expr(e) => Some(self.expr_produces_fresh_owned(e, fctx)),
                        _ => None,
                    })
                    .unwrap_or(true)
            }),
            ExprKind::Binary {
                op: BinOp::Shl, ..
            } => false,
            ExprKind::StringLit(_)
            | ExprKind::InterpolatedString(_)
            | ExprKind::ArrayLit(_)
            | ExprKind::Tuple(_)
            | ExprKind::Nil
            | ExprKind::Binary { .. }
            | ExprKind::TrustedBlock { .. }
            | ExprKind::SaturatingBlock { .. }
            | ExprKind::DispatchCpu { .. }
            | ExprKind::StructUpdate { .. }
            | ExprKind::MapLit(_) => true,
            _ => false,
        }
    }

    pub(crate) fn emit_run_defers(&mut self, fctx: &mut FnEmitCtx) {
        let defers = std::mem::take(&mut fctx.defers);
        for (flag_ptr, d) in defers.iter().rev() {
            let active = self.fresh_tmp();
            let run_lbl = self.fresh_lbl("defer_run");
            let skip_lbl = self.fresh_lbl("defer_skip");
            writeln!(self.body_ir, "  {active} = load i1, ptr {flag_ptr}").unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {active}, label %{run_lbl}, label %{skip_lbl}"
            )
            .unwrap();
            writeln!(self.body_ir, "{run_lbl}:").unwrap();
            writeln!(self.body_ir, "  store i1 false, ptr {flag_ptr}").unwrap();
            let pre_locals = fctx.locals.clone();
            let saved_narrowed = fctx.narrowed_option_origins.clone();
            fctx.drop_scopes.push(Vec::new());
            for s in d {
                if fctx.terminated {
                    break;
                }
                self.emit_stmt(s, fctx);
            }
            let d_drops = fctx.drop_scopes.pop().unwrap_or_default();
            Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
            if !fctx.terminated {
                self.emit_drop_scope_vars(&d_drops);
                writeln!(self.body_ir, "  br label %{skip_lbl}").unwrap();
            }
            fctx.terminated = false;
            writeln!(self.body_ir, "{skip_lbl}:").unwrap();
        }
        fctx.defers = defers;
    }

    pub(crate) fn emit_return_val(&mut self, val: Option<Val>, fctx: &mut FnEmitCtx) {
        if fctx.terminated {
            return;
        }
        // Early return inside an inline-expanded yielding method (e.g. Enumerable#find / any?)
        if let Some(frame) = fctx.inline_ret_stack.last().cloned() {
            if let Some(ref v) = val {
                self.mark_ptr_moved(&v.reg, fctx);
            }
            if let Some(ref rslot) = frame.res_slot {
                if let Some(v) = val {
                    let c = self.coerce_val(v, &frame.ret_ty);
                    self.store_into_ptr(&rslot.ptr, &c);
                }
            }
            self.emit_unlock_guards_from(fctx, frame.base_drop_depth);
            self.emit_auto_join_task_scopes_from(fctx, frame.base_drop_depth);
            self.emit_drop_scopes_from(fctx, frame.base_drop_depth);
            writeln!(self.body_ir, "  br label %{}", frame.end_lbl).unwrap();
            fctx.terminated = true;
            return;
        }

        if let Some(ref v) = val {
            self.mark_ptr_moved(&v.reg, fctx);
        }

        // Run dynamically-activated defers in LIFO order
        self.emit_run_defers(fctx);

        // Release any active scoped `Locked[T].lock!` guards before joining scopes / dropping locals
        self.emit_unlock_all_guards(fctx);

        // Auto-join any active structured concurrency scopes before locals are dropped
        self.emit_auto_join_all_task_scopes(fctx);

        // Early return inside a spawned `task_scope` worker (`define internal ptr @dm_task_N(ptr %env)`)
        if let Some(env_ty_name) = fctx.task_env_ty.clone() {
            if let Some(v) = val {
                if !matches!(v.ty, CgTy::Void) {
                    if matches!(fctx.ret_ty, CgTy::Void) {
                        fctx.ret_ty = v.ty.clone();
                    }
                    let c = self.coerce_val(v, &fctx.ret_ty);
                    let res_gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {res_gep} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 0"
                    )
                    .unwrap();
                    self.store_into_ptr(&res_gep, &c);
                }
            }
            self.emit_drop_all_scopes(fctx);
            fctx.terminated = true;
            writeln!(self.body_ir, "  ret ptr null").unwrap();
            return;
        }

        // Coerce return value to `fctx.ret_ty` BEFORE checking `ensures` contracts so
        // `res` / `result` always has the declared return type (e.g. `T` -> `Option[T]`).
        let coerced_val = if matches!(fctx.ret_ty, CgTy::Void) {
            None
        } else {
            val.map(|x| self.coerce_val(x, &fctx.ret_ty))
        };

        // Check `ensures` contracts before returning (save & restore ret_binding/result so early returns don't leak locals)
        if self.should_emit_runtime_contracts(fctx.is_verified) && !fctx.contracts.is_empty() {
            let saved_ret_binding = fctx.locals.get(&fctx.ret_binding).cloned();
            let saved_result = fctx.locals.get("result").cloned();
            let saved_ret_narrow = fctx.narrowed_option_origins.remove(&fctx.ret_binding);
            let saved_res_narrow = fctx.narrowed_option_origins.remove("result");
            if let Some(ref v) = coerced_val {
                let slot = self.store_to_slot(v);
                fctx.locals.insert(fctx.ret_binding.clone(), slot.clone());
                fctx.locals.insert("result".to_string(), slot);
            }
            let contracts = fctx.contracts.clone();
            let fname = fctx.fn_name.clone();
            for c in &contracts {
                if matches!(c.kind, ContractKind::Ensures) && !self.expr_uses_spec_fn(&c.expr) {
                    let ev = self.emit_expr(&c.expr, fctx);
                    self.emit_contract_assert("ensures", &fname, &ev);
                }
            }
            let rb = fctx.ret_binding.clone();
            if let Some(s) = saved_ret_binding {
                fctx.locals.insert(rb.clone(), s);
            } else {
                fctx.locals.remove(&rb);
            }
            if let Some(s) = saved_result {
                fctx.locals.insert("result".to_string(), s);
            } else {
                fctx.locals.remove("result");
            }
            if let Some(n) = saved_ret_narrow {
                fctx.narrowed_option_origins.insert(rb, n);
            }
            if let Some(n) = saved_res_narrow {
                fctx.narrowed_option_origins.insert("result".to_string(), n);
            }
        }

        // Prepare return value BEFORE dropping scope locals
        let direct_ret = if let Some(int_ty) = fctx.ret_int_abi_ty {
            let al = fctx
                .ret_ty
                .align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
                .max(1);
            if let Some(v) = coerced_val {
                if v.ty.is_aggregate() && v.reg != "0" && v.reg != "null" {
                    let loaded = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {loaded} = load {int_ty}, ptr {}, align {al}",
                        v.reg
                    )
                    .unwrap();
                    Some(Val {
                        reg: loaded,
                        ty: fctx.ret_ty.clone(),
                    })
                } else {
                    Some(Val {
                        reg: "0".to_string(),
                        ty: fctx.ret_ty.clone(),
                    })
                }
            } else {
                Some(Val {
                    reg: "0".to_string(),
                    ty: fctx.ret_ty.clone(),
                })
            }
        } else if fctx.ret_by_val {
            let rlt = fctx.ret_ty.llvm_name(self.opts.target);
            if let Some(v) = coerced_val {
                if v.ty.is_aggregate() && v.reg != "0" && v.reg != "null" {
                    let loaded = self.fresh_tmp();
                    writeln!(self.body_ir, "  {loaded} = load {rlt}, ptr {}", v.reg).unwrap();
                    Some(Val {
                        reg: loaded,
                        ty: fctx.ret_ty.clone(),
                    })
                } else {
                    Some(Val {
                        reg: "zeroinitializer".to_string(),
                        ty: fctx.ret_ty.clone(),
                    })
                }
            } else {
                Some(Val {
                    reg: "zeroinitializer".to_string(),
                    ty: fctx.ret_ty.clone(),
                })
            }
        } else if fctx.ret_ty.is_aggregate() {
            if let Some(v) = coerced_val {
                if v.reg == "%_ret" {
                    // Direct RVO already constructed the aggregate in-place into `%_ret`!
                } else if v.ty.is_aggregate() && v.reg != "0" && v.reg != "null" {
                    self.emit_memcpy("%_ret", &v.reg, &fctx.ret_ty);
                } else {
                    let rlt = fctx.ret_ty.llvm_name(self.opts.target);
                    writeln!(self.body_ir, "  store {rlt} zeroinitializer, ptr %_ret").unwrap();
                }
            } else {
                let rlt = fctx.ret_ty.llvm_name(self.opts.target);
                writeln!(self.body_ir, "  store {rlt} zeroinitializer, ptr %_ret").unwrap();
            }
            None
        } else if matches!(fctx.ret_ty, CgTy::Void) {
            None
        } else {
            let v = coerced_val.unwrap_or_else(|| self.zero_val(&fctx.ret_ty));
            Some(v)
        };

        // Emit deterministic LIFO RAII drops for all remaining owned locals
        self.emit_drop_all_scopes(fctx);

        fctx.terminated = true;
        if let Some(v) = direct_ret {
            let ret_llvm_ty = if let Some(int_ty) = fctx.ret_int_abi_ty {
                int_ty.to_string()
            } else {
                fctx.ret_ty.llvm_name(self.opts.target)
            };
            writeln!(self.body_ir, "  ret {ret_llvm_ty} {}", v.reg).unwrap();
        } else {
            writeln!(self.body_ir, "  ret void").unwrap();
        }
    }

}
