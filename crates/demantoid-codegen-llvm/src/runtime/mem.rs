use std::fmt::Write as _;

use demantoid_ast::*;

use crate::*;

impl LlvmCodegen {
    pub(crate) fn emit_memcpy(&mut self, dst: &str, src: &str, ty: &CgTy) {
        if dst == "0" || dst == "null" {
            return;
        }
        if src == "0" || src == "null" {
            let lt = ty.llvm_name(self.opts.target);
            writeln!(self.body_ir, "  store {lt} zeroinitializer, ptr {dst}").unwrap();
            return;
        }
        let bytes = ty.byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums);
        let al = ty
            .llvm_align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
            .clamp(1, self.opts.target.ptr_bytes());
        let sz = self.opts.target.size_ty();
        if al > 1 {
            writeln!(
                self.body_ir,
                "  call void @llvm.memcpy.p0.p0.{sz}(ptr align {al} {dst}, ptr align {al} {src}, {sz} {bytes}, i1 false)"
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  call void @llvm.memcpy.p0.p0.{sz}(ptr {dst}, ptr {src}, {sz} {bytes}, i1 false)"
            )
            .unwrap();
        }
    }

    pub(crate) fn store_to_slot(&mut self, v: &Val) -> LocalSlot {
        if v.ty.is_aggregate() {
            LocalSlot {
                ptr: v.reg.clone(),
                ty: v.ty.clone(),
            }
        } else {
            let slot = self.fresh_tmp();
            let lt = v.ty.llvm_name(self.opts.target);
            let al = v.ty.align_of(self.opts.target_spec(), &self.structs, &self.payload_enums);
            if al > 8 {
                writeln!(self.entry_allocas, "  {slot} = alloca {lt}, align {al}").unwrap();
                writeln!(self.body_ir, "  store {lt} {}, ptr {slot}, align {al}", v.reg).unwrap();
            } else {
                writeln!(self.entry_allocas, "  {slot} = alloca {lt}").unwrap();
                writeln!(self.body_ir, "  store {lt} {}, ptr {slot}", v.reg).unwrap();
            }
            LocalSlot {
                ptr: slot,
                ty: v.ty.clone(),
            }
        }
    }

    pub(crate) fn load_slot(&mut self, slot: &LocalSlot) -> Val {
        self.load_slot_with_alias_and_range(slot, None, None)
    }

    pub(crate) fn load_slot_with_range(&mut self, slot: &LocalSlot, range_md: Option<usize>) -> Val {
        self.load_slot_with_alias_and_range(slot, None, range_md)
    }

    pub(crate) fn load_slot_with_alias(
        &mut self,
        slot: &LocalSlot,
        alias_mds: Option<(usize, usize)>,
    ) -> Val {
        self.load_slot_with_alias_and_range(slot, alias_mds, None)
    }

    pub(crate) fn load_slot_with_alias_and_range(
        &mut self,
        slot: &LocalSlot,
        alias_mds: Option<(usize, usize)>,
        range_md: Option<usize>,
    ) -> Val {
        if slot.ty.is_aggregate() {
            Val {
                reg: slot.ptr.clone(),
                ty: slot.ty.clone(),
            }
        } else {
            let t = self.fresh_tmp();
            let lt = slot.ty.llvm_name(self.opts.target);
            let mut md_suffix = String::new();
            if let Some((scope, noalias)) = alias_mds {
                write!(md_suffix, ", !alias.scope !{scope}, !noalias !{noalias}").unwrap();
            }
            if let Some(rmd) = range_md {
                write!(md_suffix, ", !range !{rmd}").unwrap();
            }
            if slot.ty.is_int() || slot.ty.is_float() {
                let tbaa = self.tbaa_scalar_md();
                writeln!(
                    self.body_ir,
                    "  {t} = load {lt}, ptr {}, !tbaa !{tbaa}{md_suffix}",
                    slot.ptr
                )
                .unwrap();
            } else {
                writeln!(
                    self.body_ir,
                    "  {t} = load {lt}, ptr {}{md_suffix}",
                    slot.ptr
                )
                .unwrap();
            }
            Val {
                reg: t,
                ty: slot.ty.clone(),
            }
        }
    }

    pub(crate) fn alloc_agg(&mut self, ty: &CgTy) -> Val {
        self.register_nested_result_types(ty);
        let p = self.fresh_tmp();
        let lt = ty.llvm_name(self.opts.target);
        let al = ty.align_of(self.opts.target_spec(), &self.structs, &self.payload_enums);
        if al > 8 {
            writeln!(self.entry_allocas, "  {p} = alloca {lt}, align {al}").unwrap();
        } else {
            writeln!(self.entry_allocas, "  {p} = alloca {lt}").unwrap();
        }
        Val {
            reg: p,
            ty: ty.clone(),
        }
    }

    pub(crate) fn zero_val(&mut self, ty: &CgTy) -> Val {
        if ty.is_niche_option_bool() {
            return Val {
                reg: "2".to_string(),
                ty: ty.clone(),
            };
        }
        if ty.is_niche_option_enum() {
            return Val {
                reg: "-1".to_string(),
                ty: ty.clone(),
            };
        }
        if ty.is_niche_option_box() {
            return Val {
                reg: "null".to_string(),
                ty: ty.clone(),
            };
        }
        if ty.is_aggregate() {
            let p = self.alloc_agg(ty);
            let lt = ty.llvm_name(self.opts.target);
            writeln!(self.body_ir, "  store {lt} zeroinitializer, ptr {}", p.reg).unwrap();
            p
        } else if matches!(ty, CgTy::SimdVec(_, _)) {
            Val {
                reg: "zeroinitializer".to_string(),
                ty: ty.clone(),
            }
        } else if ty.is_float() && !ty.is_sub16_float() {
            Val {
                reg: "0.0".to_string(),
                ty: ty.clone(),
            }
        } else if matches!(ty, CgTy::RawPtr | CgTy::DmRegion | CgTy::DmShared(_) | CgTy::Box(_)) {
            Val {
                reg: "null".to_string(),
                ty: ty.clone(),
            }
        } else {
            Val {
                reg: "0".to_string(),
                ty: ty.clone(),
            }
        }
    }


    pub(crate) fn alloc_and_init_slot(&mut self, v: &Val) -> LocalSlot {
        let p = self.fresh_tmp();
        let lt = v.ty.llvm_name(self.opts.target);
        let al = v.ty.align_of(self.opts.target_spec(), &self.structs, &self.payload_enums);
        if al > 8 {
            writeln!(self.entry_allocas, "  {p} = alloca {lt}, align {al}").unwrap();
        } else {
            writeln!(self.entry_allocas, "  {p} = alloca {lt}").unwrap();
        }
        self.store_into_ptr(&p, v);
        LocalSlot {
            ptr: p,
            ty: v.ty.clone(),
        }
    }

    pub(crate) fn store_into_ptr(&mut self, dst: &str, v: &Val) {
        self.store_into_ptr_with_alias(dst, v, None);
    }

    pub(crate) fn emit_byte_offset_gep(&mut self, base_ptr: &str, byte_offset: usize) -> String {
        if byte_offset == 0 {
            return base_ptr.to_string();
        }
        let gep = self.fresh_tmp();
        let nuw = if self.opts.opt_level != OptLevel::O0 {
            " nuw"
        } else {
            ""
        };
        let sz = self.opts.target.size_ty();
        writeln!(
            self.body_ir,
            "  {gep} = getelementptr inbounds{nuw} i8, ptr {base_ptr}, {sz} {byte_offset}"
        )
        .unwrap();
        gep
    }

    pub(crate) fn load_payload_enum_field(
        &mut self,
        base_ptr: &str,
        byte_offset: usize,
        fty: &CgTy,
    ) -> Val {
        if matches!(fty, CgTy::Void) {
            return Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            };
        }
        let ptr = self.emit_byte_offset_gep(base_ptr, byte_offset);
        self.load_slot(&LocalSlot {
            ptr,
            ty: fty.clone(),
        })
    }

    pub(crate) fn store_into_ptr_with_alias(
        &mut self,
        dst: &str,
        v: &Val,
        alias_mds: Option<(usize, usize)>,
    ) {
        if v.ty.is_aggregate() {
            if dst != v.reg {
                self.emit_memcpy(dst, &v.reg, &v.ty);
            }
        } else if !matches!(v.ty, CgTy::Void) {
            let lt = v.ty.llvm_name(self.opts.target);
            let alias_suffix = match alias_mds {
                Some((scope, noalias)) => format!(", !alias.scope !{scope}, !noalias !{noalias}"),
                None => String::new(),
            };
            if v.ty.is_int() || v.ty.is_float() {
                let tbaa = self.tbaa_scalar_md();
                writeln!(
                    self.body_ir,
                    "  store {lt} {}, ptr {dst}, !tbaa !{tbaa}{alias_suffix}",
                    v.reg
                )
                .unwrap();
            } else {
                writeln!(
                    self.body_ir,
                    "  store {lt} {}, ptr {dst}{alias_suffix}",
                    v.reg
                )
                .unwrap();
            }
        }
    }

    pub(crate) fn emit_lvalue_ptr(&mut self, expr: &Expr, fctx: &mut FnEmitCtx) -> Option<(String, CgTy)> {
        match &expr.kind {
            ExprKind::Ident(name) => fctx
                .locals
                .get(name)
                .map(|s| (s.ptr.clone(), s.ty.clone()))
                .or_else(|| {
                    self.statics
                        .get(name)
                        .map(|(sym, ty, _)| (format!("@{sym}"), ty.clone()))
                }),
            ExprKind::FieldRef(field) => {
                let owner = fctx.owner.clone()?;
                let layout = self.structs.get(&owner)?.clone();
                let (idx, (_, fty)) = layout
                    .fields
                    .iter()
                    .enumerate()
                    .find(|(_, (n, _))| n == field)?;
                let self_ptr = fctx
                    .locals
                    .get("self")
                    .map(|s| s.ptr.as_str())
                    .unwrap_or("%self");
                let lidx = layout.llvm_field_idx(idx);
                let gep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {gep} = getelementptr inbounds nuw %struct.{owner}, ptr {self_ptr}, i32 0, i32 {lidx}"
                )
                .unwrap();
                Some((gep, fty.clone()))
            }
            ExprKind::FieldAccess { base, field, .. } => {
                let base_ty = self.infer_lvalue_cgty(base, fctx);
                let is_valid = match base_ty.as_ref() {
                    Some(CgTy::Struct(sname)) => self
                        .structs
                        .get(sname)
                        .is_some_and(|l| l.fields.iter().any(|(n, _)| n == field)),
                    Some(CgTy::Box(inner)) => {
                        matches!(field.as_str(), "value" | "unbox" | "into_inner")
                            || matches!(
                                inner.as_ref(),
                                CgTy::Struct(sname)
                                    if self.structs.get(sname).is_some_and(|l| l.fields.iter().any(|(n, _)| n == field))
                            )
                    }
                    _ => false,
                };
                if !is_valid {
                    return None;
                }
                let (bptr, bty) = self.emit_lvalue_ptr(base, fctx)?;
                let (eff_ptr, eff_ty) = if let CgTy::Box(inner) = bty {
                    let bp = self.fresh_tmp();
                    writeln!(self.body_ir, "  {bp} = load ptr, ptr {bptr}").unwrap();
                    if matches!(field.as_str(), "value" | "unbox" | "into_inner") {
                        return Some((bp, *inner));
                    }
                    (bp, *inner)
                } else {
                    (bptr, bty)
                };
                if let CgTy::Struct(sname) = eff_ty {
                    let layout = self.structs.get(&sname)?.clone();
                    let (idx, (_, fty)) = layout
                        .fields
                        .iter()
                        .enumerate()
                        .find(|(_, (n, _))| n == field)?;
                    let lidx = layout.llvm_field_idx(idx);
                    let gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds nuw %struct.{sname}, ptr {eff_ptr}, i32 0, i32 {lidx}"
                    )
                    .unwrap();
                    return Some((gep, fty.clone()));
                }
                None
            }
            ExprKind::Index { base, index } => {
                if !matches!(
                    self.infer_lvalue_cgty(base, fctx),
                    Some(CgTy::FixedArray(_, _) | CgTy::DmArray(_) | CgTy::DmPool(_))
                ) {
                    return None;
                }
                if !fctx.coalesced_array_bounds.is_empty() {
                    if let Some((arr_name, base_var, off)) = Self::extract_array_base_offset(expr) {
                        if let Some(cb) = fctx
                            .coalesced_array_bounds
                            .get(&(arr_name.to_string(), base_var.to_string()))
                            .cloned()
                        {
                            if off <= cb.max_k {
                                if let Some(slot) = fctx.locals.get(arr_name) {
                                    if let CgTy::DmArray(elem) = slot.ty.clone() {
                                        if off == 0 {
                                            return Some((cb.base_elem_ptr, *elem));
                                        }
                                        let sz = self.opts.target.size_ty();
                                        let eptr = self.fresh_tmp();
                                        writeln!(
                                            self.body_ir,
                                            "  {eptr} = getelementptr inbounds nuw {}, ptr {}, {sz} {off}",
                                            cb.elem_ll, cb.base_elem_ptr
                                        )
                                        .unwrap();
                                        return Some((eptr, *elem));
                                    }
                                }
                            }
                        }
                    }
                }
                let (bptr, bty) = self.emit_lvalue_ptr(base, fctx)?;
                let idx_val = self.emit_expr(index, fctx);
                match bty {
                    CgTy::FixedArray(elem, n) => {
                        let iv = self.coerce_val(idx_val, &CgTy::I64);
                        let checked = !fctx.is_verified || self.opts.runtime_contracts;
                        if checked {
                            let in_bounds = self.fresh_tmp();
                            let ok_lbl = self.fresh_lbl("fa_ok");
                            let oob_lbl = self.fresh_lbl("fa_oob");
                            writeln!(self.body_ir, "  {in_bounds} = icmp ult i64 {}, {n}", iv.reg)
                                .unwrap();
                            writeln!(
                                self.body_ir,
                                "  br i1 {in_bounds}, label %{ok_lbl}, label %{oob_lbl}"
                            )
                            .unwrap();
                            writeln!(self.body_ir, "{oob_lbl}:").unwrap();
                            let (k_sym, _) = self.intern_cstring("bounds");
                            let (f_sym, _) = self.intern_cstring("FixedArray");
                            let (m_sym, _) = self.intern_cstring("FixedArray index out of bounds");
                            writeln!(
                                self.body_ir,
                                "  call void @dm_contract_fail(ptr {k_sym}, ptr {f_sym}, ptr {m_sym})"
                            )
                            .unwrap();
                            writeln!(self.body_ir, "  unreachable").unwrap();
                            writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                        }
                        let gep = self.fresh_tmp();
                        let lt = elem.llvm_slot_name(self.opts.target);
                        let nuw = if checked { " nuw" } else { "" };
                        writeln!(
                            self.body_ir,
                            "  {gep} = getelementptr inbounds{nuw} [{n} x {lt}], ptr {bptr}, i64 0, i64 {}",
                            iv.reg
                        )
                        .unwrap();
                        Some((gep, *elem))
                    }
                    CgTy::DmArray(elem) => {
                        let iv = self.coerce_size(idx_val);
                        if self.can_direct_gep_array_elem_checked(&elem) {
                            if let ExprKind::Ident(arr_name) = &base.kind {
                                if let Some(info) = fctx.unchecked_arrays.get(arr_name) {
                                    let sz = self.opts.target.size_ty();
                                    let eptr = self.fresh_tmp();
                                    let elem_ll = elem.llvm_slot_name(self.opts.target);
                                    writeln!(
                                        self.body_ir,
                                        "  {eptr} = getelementptr inbounds nuw {elem_ll}, ptr {}, {sz} {}",
                                        info.data_ptr, iv.reg
                                    )
                                    .unwrap();
                                    return Some((eptr, *elem));
                                }
                                // Item #10: Direct bounds-check elision when `allow_verified_opts`
                                // has a verified `requires` / `invariant` proving `0 <= idx < arr.len`!
                                if fctx.allow_verified_opts && !fctx.in_trusted_block {
                                    let idx_ident = match &index.kind {
                                        ExprKind::Ident(n) => Some(n.as_str()),
                                        ExprKind::FieldAccess { base: ib, field, .. }
                                            if matches!(
                                                field.as_str(),
                                                "to_u64" | "to_i64" | "to_size" | "to_int"
                                            ) =>
                                        {
                                            match &ib.kind {
                                                ExprKind::Ident(n) => Some(n.as_str()),
                                                _ => None,
                                            }
                                        }
                                        _ => None,
                                    };
                                    if let Some(idx_name) = idx_ident {
                                        if fctx
                                            .verified_in_bounds
                                            .contains(&(arr_name.clone(), idx_name.to_string()))
                                        {
                                            let sz = self.opts.target.size_ty();
                                            let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                                            let data_ptr = self.fresh_tmp();
                                            let eptr = self.fresh_tmp();
                                            let elem_ll = elem.llvm_slot_name(self.opts.target);
                                            writeln!(
                                                self.body_ir,
                                                "  {data_ptr} = load ptr, ptr {bptr}, !tbaa !{hdr_tbaa}"
                                            )
                                            .unwrap();
                                            writeln!(
                                                self.body_ir,
                                                "  {eptr} = getelementptr inbounds nuw {elem_ll}, ptr {data_ptr}, {sz} {}",
                                                iv.reg
                                            )
                                            .unwrap();
                                            self.stats.verified_elided_checks += 1;
                                            return Some((eptr, *elem));
                                        }
                                    }
                                }
                            }
                            let eptr = self.emit_array_checked_gep(&bptr, &iv.reg, &elem);
                            Some((eptr, *elem))
                        } else {
                            let sz = self.opts.target.size_ty();
                            let ptr = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {ptr} = call ptr @dm_array_get_ptr(ptr {bptr}, {sz} {})",
                                iv.reg
                            )
                            .unwrap();
                            Some((ptr, *elem))
                        }
                    }
                    CgTy::DmPool(elem) => {
                        let ptr = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {ptr} = call ptr @dm_rt_pool_get_ptr(ptr {bptr}, ptr {})",
                            idx_val.reg
                        )
                        .unwrap();
                        Some((ptr, *elem))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

}
