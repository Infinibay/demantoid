use std::fmt::Write as _;


use crate::*;

impl LlvmCodegen {
    // ==================== Coercions ====================

    pub(crate) fn coerce_to_i1(&mut self, v: &Val) -> Val {
        if matches!(v.ty, CgTy::I1) {
            return v.clone();
        }
        if matches!(v.ty, CgTy::Void) {
            return Val {
                reg: "false".to_string(),
                ty: CgTy::I1,
            };
        }
        if matches!(v.ty, CgTy::Option(_)) {
            return self.emit_option_is_some(v);
        }
        if matches!(v.ty, CgTy::Result(_, _)) {
            let ll = v.ty.llvm_name(self.opts.target);
            let tag = self.load_tag_i8(&ll, &v.reg);
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = icmp ne i8 {tag}, 0").unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        let t = self.fresh_tmp();
        if matches!(v.ty, CgTy::RawPtr | CgTy::DmRegion | CgTy::DmShared(_) | CgTy::Box(_)) {
            writeln!(self.body_ir, "  {t} = icmp ne ptr {}, null", v.reg).unwrap();
        } else if v.ty.is_float() {
            let lt = v.ty.llvm_name(self.opts.target);
            writeln!(self.body_ir, "  {t} = fcmp one {lt} {}, 0.0", v.reg).unwrap();
        } else {
            let lt = v.ty.llvm_name(self.opts.target);
            writeln!(self.body_ir, "  {t} = icmp ne {lt} {}, 0", v.reg).unwrap();
        }
        Val { reg: t, ty: CgTy::I1 }
    }

    pub(crate) fn coerce_size(&mut self, v: Val) -> Val {
        if self.opts.target.is_64bit() {
            self.coerce_val(v, &CgTy::U64)
        } else {
            self.coerce_val(v, &CgTy::U32)
        }
    }

    #[allow(clippy::wrong_self_convention)]
    pub(crate) fn from_size_val(&mut self, reg: String) -> Val {
        if self.opts.target.is_64bit() {
            Val { reg, ty: CgTy::U64 }
        } else {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = zext nneg i32 {reg} to i64").unwrap();
            Val { reg: t, ty: CgTy::U64 }
        }
    }

    pub(crate) fn size_val_as_i64(&mut self, reg: String) -> Val {
        if self.opts.target.is_64bit() {
            Val { reg, ty: CgTy::I64 }
        } else {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = zext nneg i32 {reg} to i64").unwrap();
            Val { reg: t, ty: CgTy::I64 }
        }
    }

    pub(crate) fn coerce_val(&mut self, v: Val, target: &CgTy) -> Val {
        if &v.ty == target {
            return v;
        }
        // FixedArray length coercion: copy min(m, n) elements into zero-initialized target
        if let (CgTy::FixedArray(src_elem, m), CgTy::FixedArray(dst_elem, n)) =
            (v.ty.clone(), target)
        {
            let out = self.zero_val(target);
            let copy_elems = m.min(*n);
            if src_elem.as_ref() == dst_elem.as_ref() && copy_elems > 0 {
                let bytes = copy_elems
                    * dst_elem.slot_size(self.opts.target_spec(), &self.structs, &self.payload_enums);
                let sz = self.opts.target.size_ty();
                writeln!(
                    self.body_ir,
                    "  call void @llvm.memcpy.p0.p0.{sz}(ptr {}, ptr {}, {sz} {bytes}, i1 false)",
                    out.reg, v.reg
                )
                .unwrap();
            }
            return out;
        }
        // Box auto-box (`T -> Box[T]`) and auto-deref (`Box[T] -> T`)
        if let CgTy::Box(dst_inner) = target {
            if !matches!(v.ty, CgTy::Box(_)) {
                let cv = self.coerce_val(v, dst_inner);
                return self.emit_box_value(cv);
            }
        }
        if let CgTy::Box(src_inner) = v.ty.clone() {
            if !matches!(target, CgTy::Box(_)) {
                let unboxed = self.emit_unbox_borrow(&v, &src_inner);
                return self.coerce_val(unboxed, target);
            }
        }
        // Option coercions: Option(A) -> Option(B), and T -> Option(T)
        if let CgTy::Option(dst_inner) = target {
            if let CgTy::Option(src_inner) = v.ty.clone() {
                if matches!(src_inner.as_ref(), CgTy::Void) {
                    return self.zero_val(target);
                }
                let out_init = self.zero_val(target);
                let out_slot = self.alloc_and_init_slot(&out_init);
                let is_some = self.emit_option_is_some(&v);
                let s_lbl = self.fresh_lbl("opt_cast_some");
                let e_lbl = self.fresh_lbl("opt_cast_end");
                writeln!(
                    self.body_ir,
                    "  br i1 {}, label %{s_lbl}, label %{e_lbl}",
                    is_some.reg
                )
                .unwrap();
                writeln!(self.body_ir, "{s_lbl}:").unwrap();
                let pv = self.emit_option_payload(&v, &src_inner);
                let cpv = self.coerce_val(pv, dst_inner);
                let some_v = self.make_some(cpv);
                self.store_into_ptr(&out_slot.ptr, &some_v);
                writeln!(self.body_ir, "  br label %{e_lbl}").unwrap();
                writeln!(self.body_ir, "{e_lbl}:").unwrap();
                return self.load_slot(&out_slot);
            } else {
                let cv = self.coerce_val(v, dst_inner);
                return self.make_some(cv);
            }
        }
        // Result coercions: Result(Ok1, Err1) -> Result(Ok2, Err2)
        if let (CgTy::Result(src_ok, src_err), CgTy::Result(dst_ok, dst_err)) =
            (v.ty.clone(), target)
        {
            self.register_nested_result_types(target);
            let out = self.zero_val(target);
            let src_ll = v.ty.llvm_name(self.opts.target);
            let dst_ll = target.llvm_name(self.opts.target);
            let tag = self.load_tag_i8(&src_ll, &v.reg);
            let is_ok = self.fresh_tmp();
            writeln!(self.body_ir, "  {is_ok} = icmp ne i8 {tag}, 0").unwrap();
            let ok_lbl = self.fresh_lbl("res_cast_ok");
            let err_lbl = self.fresh_lbl("res_cast_err");
            let end_lbl = self.fresh_lbl("res_cast_end");
            writeln!(
                self.body_ir,
                "  br i1 {is_ok}, label %{ok_lbl}, label %{err_lbl}"
            )
            .unwrap();

            writeln!(self.body_ir, "{ok_lbl}:").unwrap();
            let tgep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {tgep} = getelementptr inbounds {dst_ll}, ptr {}, i32 0, i32 0",
                out.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  store i8 1, ptr {tgep}").unwrap();
            if !matches!(src_ok.as_ref(), CgTy::Void) && !matches!(dst_ok.as_ref(), CgTy::Void) {
                let pv = self.load_agg_field(&src_ll, &v.reg, 1, &src_ok);
                let cpv = self.coerce_val(pv, dst_ok);
                let vgep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {vgep} = getelementptr inbounds {dst_ll}, ptr {}, i32 0, i32 1",
                    out.reg
                )
                .unwrap();
                self.store_into_ptr(&vgep, &cpv);
            }
            writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();

            writeln!(self.body_ir, "{err_lbl}:").unwrap();
            if !matches!(src_err.as_ref(), CgTy::Void) && !matches!(dst_err.as_ref(), CgTy::Void) {
                let ev = self.load_agg_field(&src_ll, &v.reg, 1, &src_err);
                let cev = self.coerce_val(ev, dst_err);
                let egep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {egep} = getelementptr inbounds {dst_ll}, ptr {}, i32 0, i32 1",
                    out.reg
                )
                .unwrap();
                self.store_into_ptr(&egep, &cev);
            }
            writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();

            writeln!(self.body_ir, "{end_lbl}:").unwrap();
            return out;
        }
        // Scalar -> SimdVec broadcast coercion (e.g. `v + 1_u8`, `v == 34_u8`, `u8x16.splat(x)`)
        if let CgTy::SimdVec(dst_elem, n) = target {
            if !matches!(v.ty, CgTy::SimdVec(_, _)) {
                let sv = self.coerce_val(v, dst_elem);
                let ell = dst_elem.llvm_name(self.opts.target);
                let vll = target.llvm_name(self.opts.target);
                let ins = self.fresh_tmp();
                let splat = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {ins} = insertelement {vll} poison, {ell} {}, i32 0",
                    sv.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  {splat} = shufflevector {vll} {ins}, {vll} poison, <{n} x i32> zeroinitializer"
                )
                .unwrap();
                return Val {
                    reg: splat,
                    ty: target.clone(),
                };
            }
        }
        // Float width conversion (F4E2M1 / F8E4M3 / F8E5M2 / F16 / BF16 / F32 / F64)
        if v.ty.is_float() && target.is_float() {
            if v.ty.is_sub16_float() {
                let rt_from = match v.ty {
                    CgTy::F8E4M3 => "@dm_f8e4m3_to_f32",
                    CgTy::F8E5M2 => "@dm_f8e5m2_to_f32",
                    _ => "@dm_f4e2m1_to_f32",
                };
                let f32r = self.fresh_tmp();
                writeln!(self.body_ir, "  {f32r} = call float {rt_from}(i8 {})", v.reg).unwrap();
                let mid = Val {
                    reg: f32r,
                    ty: CgTy::F32,
                };
                return self.coerce_val(mid, target);
            }
            if target.is_sub16_float() {
                let f32v = self.coerce_val(v, &CgTy::F32);
                let rt_to = match target {
                    CgTy::F8E4M3 => "@dm_f32_to_f8e4m3",
                    CgTy::F8E5M2 => "@dm_f32_to_f8e5m2",
                    _ => "@dm_f32_to_f4e2m1",
                };
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i8 {rt_to}(float {})", f32v.reg).unwrap();
                return Val {
                    reg: t,
                    ty: target.clone(),
                };
            }
            if matches!(
                (&v.ty, target),
                (CgTy::F16, CgTy::BF16) | (CgTy::BF16, CgTy::F16)
            ) {
                let mid = self.fresh_tmp();
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {mid} = fpext {} {} to float",
                    v.ty.llvm_name(self.opts.target),
                    v.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  {t} = fptrunc float {mid} to {}",
                    target.llvm_name(self.opts.target)
                )
                .unwrap();
                return Val {
                    reg: t,
                    ty: target.clone(),
                };
            }
            let t = self.fresh_tmp();
            let op = if target.float_bits() > v.ty.float_bits() {
                "fpext"
            } else {
                "fptrunc"
            };
            writeln!(
                self.body_ir,
                "  {t} = {op} {} {} to {}",
                v.ty.llvm_name(self.opts.target),
                v.reg,
                target.llvm_name(self.opts.target)
            )
            .unwrap();
            return Val {
                reg: t,
                ty: target.clone(),
            };
        }
        // Function pointer <-> RawPtr / compatible Fn coercion (all are LLVM `ptr`)
        if matches!(v.ty, CgTy::Fn { .. } | CgTy::RawPtr)
            && matches!(target, CgTy::Fn { .. } | CgTy::RawPtr)
        {
            return Val {
                reg: v.reg,
                ty: target.clone(),
            };
        }
        // Automatic String / Str / Bytes -> RawPtr coercion for C FFI!
        if matches!(target, CgTy::RawPtr) {
            match v.ty {
                CgTy::DmString => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call ptr @dm_string_as_cstr(ptr {})",
                        v.reg
                    )
                    .unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::RawPtr,
                    };
                }
                CgTy::DmStr | CgTy::DmBytes => {
                    let gep = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 0",
                        v.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {t} = load ptr, ptr {gep}").unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::RawPtr,
                    };
                }
                _ => {}
            }
        }
        // Automatic String -> StrView coercion!
        if matches!(target, CgTy::DmStr | CgTy::DmBytes)
            && matches!(v.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
        {
            let sv = self.string_to_str(&v);
            return Val {
                reg: sv.reg,
                ty: target.clone(),
            };
        }
        // Str / Bytes -> String conversion when unifying branches
        if matches!(target, CgTy::DmString) && matches!(v.ty, CgTy::DmStr | CgTy::DmBytes) {
            let out = self.alloc_agg(&CgTy::DmString);
            writeln!(
                self.body_ir,
                "  call void @dm_rt_str_to_string(ptr {}, ptr {})",
                out.reg, v.reg
            )
            .unwrap();
            return out;
        }
        // Int <-> Float
        if v.ty.is_int() && target.is_float() {
            if target.is_sub16_float() {
                let f32v = self.coerce_val(v, &CgTy::F32);
                return self.coerce_val(f32v, target);
            }
            let t = self.fresh_tmp();
            let op = if v.ty.is_unsigned() { "uitofp" } else { "sitofp" };
            writeln!(
                self.body_ir,
                "  {t} = {op} {} {} to {}",
                v.ty.llvm_name(self.opts.target),
                v.reg,
                target.llvm_name(self.opts.target)
            )
            .unwrap();
            return Val {
                reg: t,
                ty: target.clone(),
            };
        }
        if v.ty.is_float() && target.is_int() {
            if v.ty.is_sub16_float() {
                let f32v = self.coerce_val(v, &CgTy::F32);
                return self.coerce_val(f32v, target);
            }
            let t = self.fresh_tmp();
            let dst_ll = target.llvm_name(self.opts.target);
            let src_ll = v.ty.llvm_name(self.opts.target);
            if matches!(dst_ll.as_str(), "i8" | "i16" | "i32" | "i64")
                && matches!(src_ll.as_str(), "float" | "double")
            {
                let sat_fn = if target.is_unsigned() {
                    format!("@llvm.fptoui.sat.{dst_ll}.{src_ll}")
                } else {
                    format!("@llvm.fptosi.sat.{dst_ll}.{src_ll}")
                };
                writeln!(
                    self.body_ir,
                    "  {t} = call {dst_ll} {sat_fn}({src_ll} {})",
                    v.reg
                )
                .unwrap();
            } else {
                let op = if target.is_unsigned() { "fptoui" } else { "fptosi" };
                writeln!(self.body_ir, "  {t} = {op} {src_ll} {} to {dst_ll}", v.reg).unwrap();
            }
            return Val {
                reg: t,
                ty: target.clone(),
            };
        }
        // Int width conversion
        if v.ty.is_int() && target.is_int() {
            let src_b = v.ty.int_bits();
            let dst_b = target.int_bits();
            if src_b == dst_b {
                return Val {
                    reg: v.reg,
                    ty: target.clone(),
                };
            }
            let t = self.fresh_tmp();
            let op = if dst_b < src_b {
                "trunc"
            } else if v.ty.is_unsigned() || src_b == 1 {
                "zext"
            } else {
                "sext"
            };
            writeln!(
                self.body_ir,
                "  {t} = {op} {} {} to {}",
                v.ty.llvm_name(self.opts.target),
                v.reg,
                target.llvm_name(self.opts.target)
            )
            .unwrap();
            return Val {
                reg: t,
                ty: target.clone(),
            };
        }
        v
    }
}
