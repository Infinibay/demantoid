use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use demantoid_ast::*;
use demantoid_opt::IntRangeBound;

use crate::*;

impl LlvmCodegen {
    pub(crate) fn is_fresh_unowned_string_expr(&self, expr: &Expr, fctx: &FnEmitCtx) -> bool {
        match &expr.kind {
            ExprKind::InterpolatedString(_) => true,
            ExprKind::Binary { op: BinOp::Add, .. } => true,
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if matches!(field.as_str(), "first" | "last") {
                        return false;
                    }
                    if field == "unwrap_or" {
                        return self.is_fresh_unowned_string_expr(base, fctx)
                            && args
                                .first()
                                .is_some_and(|a| self.is_fresh_unowned_string_expr(&a.value, fctx));
                    }
                }
                true
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav,
            } => {
                if matches!(field.as_str(), "first" | "last") {
                    return false;
                }
                if matches!(
                    field.as_str(),
                    "new" | "to_string" | "clone" | "upcase" | "downcase" | "freeze"
                ) {
                    return true;
                }
                if !*safe_nav && self.infer_lvalue_cgty(expr, fctx).is_some() {
                    return false;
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
                        ) || self.structs.contains_key(bname)
                            || self.generic_structs.contains_key(bname)
                            || self.extern_fns.contains_key(&(bname.clone(), field.clone())))
                    {
                        return true;
                    }
                }
                !*safe_nav
            }
            ExprKind::Ident(name) => {
                !fctx.locals.contains_key(name)
                    && (self.fn_metas.contains_key(name)
                        || self
                            .module_fn_metas
                            .contains_key(&(self.current_module.clone(), name.clone()))
                        || fctx.owner.as_ref().is_some_and(|o| {
                            self.method_metas.contains_key(&(o.clone(), name.clone()))
                                || self.struct_generics_origin.contains_key(o)
                        }))
            }
            _ => false,
        }
    }

    pub(crate) fn drop_if_fresh_temp_string(&mut self, expr: &Expr, val: &Val, fctx: &FnEmitCtx) {
        if matches!(val.ty, CgTy::DmString) && self.is_fresh_unowned_string_expr(expr, fctx) {
            self.emit_string_drop(&val.reg);
        }
    }

    pub(crate) fn emit_string_push_interp_parts(
        &mut self,
        str_ptr: &str,
        parts: &[StringPart],
        fctx: &mut FnEmitCtx,
    ) {
        for part in parts {
            match part {
                StringPart::Literal(lit) => {
                    if !lit.is_empty() {
                        let s = self.make_static_str(lit);
                        writeln!(
                            self.body_ir,
                            "  call void @dm_rt_string_push_str(ptr {str_ptr}, ptr {})",
                            s.reg
                        )
                        .unwrap();
                    }
                }
                StringPart::Expr(e) => {
                    let v = self.emit_expr(e, fctx);
                    self.emit_string_push_val(str_ptr, v.clone(), fctx);
                    self.drop_if_fresh_temp_string(e, &v, fctx);
                }
            }
        }
    }

    pub(crate) fn self_ptr_for_val(&mut self, v: &Val) -> String {
        if v.ty.is_aggregate() {
            v.reg.clone()
        } else {
            self.store_to_slot(v).ptr
        }
    }

    pub(crate) fn emit_string_push_val(&mut self, str_ptr: &str, v: Val, fctx: &mut FnEmitCtx) {
        if let CgTy::Struct(sname) | CgTy::Enum(sname) | CgTy::PayloadEnum(sname) = &v.ty {
            let sname = sname.clone();
            if let Some(meta) = self
                .method_metas
                .get(&(sname.clone(), "to_s".to_string()))
                .cloned()
                .or_else(|| self.ensure_generic_method(&sname, "to_s"))
            {
                let sp = self.self_ptr_for_val(&v);
                let sv_owned =
                    self.emit_direct_call_with_vals(&meta, Some(&sp), Vec::new(), fctx);
                let sv = self.string_to_str(&sv_owned);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_str(ptr {str_ptr}, ptr {})",
                    sv.reg
                )
                .unwrap();
                if matches!(sv_owned.ty, CgTy::DmString) {
                    self.emit_string_drop(&sv_owned.reg);
                }
                return;
            }
        }
        match v.ty {
            CgTy::DmString => {
                let sv = self.string_to_str(&v);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_str(ptr {str_ptr}, ptr {})",
                    sv.reg
                )
                .unwrap();
            }
            CgTy::DmStr | CgTy::DmBytes => {
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_str(ptr {str_ptr}, ptr {})",
                    v.reg
                )
                .unwrap();
            }
            CgTy::Char => {
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_char(ptr {str_ptr}, i32 {})",
                    v.reg
                )
                .unwrap();
            }
            CgTy::I1 => {
                let z = self.fresh_tmp();
                writeln!(self.body_ir, "  {z} = zext i1 {} to i32", v.reg).unwrap();
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_bool(ptr {str_ptr}, i32 {z})"
                )
                .unwrap();
            }
            CgTy::F16
            | CgTy::BF16
            | CgTy::F8E4M3
            | CgTy::F8E5M2
            | CgTy::F4E2M1
            | CgTy::F32
            | CgTy::F64 => {
                let fv = self.coerce_val(v, &CgTy::F64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_f64(ptr {str_ptr}, double {})",
                    fv.reg
                )
                .unwrap();
            }
            CgTy::U128 => {
                let lo = self.fresh_tmp();
                let shr = self.fresh_tmp();
                let hi = self.fresh_tmp();
                writeln!(self.body_ir, "  {lo} = trunc i128 {} to i64", v.reg).unwrap();
                writeln!(self.body_ir, "  {shr} = lshr i128 {}, 64", v.reg).unwrap();
                writeln!(self.body_ir, "  {hi} = trunc i128 {shr} to i64").unwrap();
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_u128(ptr {str_ptr}, i64 {lo}, i64 {hi})"
                )
                .unwrap();
            }
            CgTy::I128 => {
                let lo = self.fresh_tmp();
                let shr = self.fresh_tmp();
                let hi = self.fresh_tmp();
                writeln!(self.body_ir, "  {lo} = trunc i128 {} to i64", v.reg).unwrap();
                writeln!(self.body_ir, "  {shr} = lshr i128 {}, 64", v.reg).unwrap();
                writeln!(self.body_ir, "  {hi} = trunc i128 {shr} to i64").unwrap();
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_i128(ptr {str_ptr}, i64 {lo}, i64 {hi})"
                )
                .unwrap();
            }
            _ if v.ty.is_unsigned() => {
                let uv = self.coerce_val(v, &CgTy::U64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_u64(ptr {str_ptr}, i64 {})",
                    uv.reg
                )
                .unwrap();
            }
            _ => {
                let iv = self.coerce_val(v, &CgTy::I64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_i64(ptr {str_ptr}, i64 {})",
                    iv.reg
                )
                .unwrap();
            }
        }
    }

    pub(crate) fn wrap_i64_index_option(&mut self, idx_reg: &str) -> Val {
        let opt_ty = CgTy::Option(Box::new(CgTy::I64));
        let opt_ll = opt_ty.llvm_name(self.opts.target);
        let out = self.alloc_agg(&opt_ty);
        let found = self.fresh_tmp();
        let tag = self.fresh_tmp();
        let tgep = self.fresh_tmp();
        let vgep = self.fresh_tmp();
        writeln!(self.body_ir, "  {found} = icmp sge i64 {idx_reg}, 0").unwrap();
        writeln!(self.body_ir, "  {tag} = zext i1 {found} to i8").unwrap();
        writeln!(
            self.body_ir,
            "  {tgep} = getelementptr inbounds {opt_ll}, ptr {}, i32 0, i32 0",
            out.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store i8 {tag}, ptr {tgep}").unwrap();
        writeln!(
            self.body_ir,
            "  {vgep} = getelementptr inbounds {opt_ll}, ptr {}, i32 0, i32 1",
            out.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store i64 {idx_reg}, ptr {vgep}").unwrap();
        out
    }

    pub(crate) fn make_static_str(&mut self, lit: &str) -> Val {
        let (gsym, len) = self.intern_cstring(lit);
        let out = self.alloc_agg(&CgTy::DmStr);
        let sz = self.opts.target.size_ty();
        let g0 = self.fresh_tmp();
        let g1 = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {g0} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 0",
            out.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store ptr {gsym}, ptr {g0}").unwrap();
        writeln!(
            self.body_ir,
            "  {g1} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 1",
            out.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store {sz} {len}, ptr {g1}").unwrap();
        out
    }

    pub(crate) fn emit_string_to_str_into(&mut self, dst_str_ptr: &str, src_string_ptr: &str) {
        let sz = self.opts.target.size_ty();
        let sso_max = self.opts.target.ptr_bytes() * 3 - 1;
        let tag_gep = self.fresh_tmp();
        let tag = self.fresh_tmp();
        let is_sso = self.fresh_tmp();
        let sso_lbl = self.fresh_lbl("str_sso");
        let ext_lbl = self.fresh_lbl("str_ext");
        let done_lbl = self.fresh_lbl("str_view_done");
        writeln!(
            self.body_ir,
            "  {tag_gep} = getelementptr inbounds i8, ptr {src_string_ptr}, {sz} {sso_max}"
        )
        .unwrap();
        writeln!(self.body_ir, "  {tag} = load i8, ptr {tag_gep}").unwrap();
        writeln!(self.body_ir, "  {is_sso} = icmp ule i8 {tag}, {sso_max}").unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {is_sso}, label %{sso_lbl}, label %{ext_lbl}"
        )
        .unwrap();
        writeln!(self.body_ir, "{sso_lbl}:").unwrap();
        let tag_z = self.fresh_tmp();
        let sso_len = self.fresh_tmp();
        writeln!(self.body_ir, "  {tag_z} = zext i8 {tag} to {sz}").unwrap();
        writeln!(
            self.body_ir,
            "  {sso_len} = sub nuw nsw {sz} {sso_max}, {tag_z}"
        )
        .unwrap();
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
        writeln!(self.body_ir, "{ext_lbl}:").unwrap();
        let ext_ptr = self.fresh_tmp();
        let ext_len_gep = self.fresh_tmp();
        let ext_len = self.fresh_tmp();
        writeln!(self.body_ir, "  {ext_ptr} = load ptr, ptr {src_string_ptr}").unwrap();
        writeln!(
            self.body_ir,
            "  {ext_len_gep} = getelementptr inbounds %DmString, ptr {src_string_ptr}, i32 0, i32 0, i32 1"
        )
        .unwrap();
        writeln!(self.body_ir, "  {ext_len} = load {sz}, ptr {ext_len_gep}").unwrap();
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
        writeln!(self.body_ir, "{done_lbl}:").unwrap();
        let res_ptr = self.fresh_tmp();
        let res_len = self.fresh_tmp();
        let out_p0 = self.fresh_tmp();
        let out_p1 = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {res_ptr} = phi ptr [ {src_string_ptr}, %{sso_lbl} ], [ {ext_ptr}, %{ext_lbl} ]"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {res_len} = phi {sz} [ {sso_len}, %{sso_lbl} ], [ {ext_len}, %{ext_lbl} ]"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {out_p0} = getelementptr inbounds %DmStr, ptr {dst_str_ptr}, i32 0, i32 0"
        )
        .unwrap();
        writeln!(self.body_ir, "  store ptr {res_ptr}, ptr {out_p0}").unwrap();
        writeln!(
            self.body_ir,
            "  {out_p1} = getelementptr inbounds %DmStr, ptr {dst_str_ptr}, i32 0, i32 1"
        )
        .unwrap();
        writeln!(self.body_ir, "  store {sz} {res_len}, ptr {out_p1}").unwrap();
    }

    pub(crate) fn string_to_str(&mut self, v: &Val) -> Val {
        match v.ty {
            CgTy::DmStr | CgTy::DmBytes => v.clone(),
            CgTy::DmString => {
                let out = self.alloc_agg(&CgTy::DmStr);
                self.emit_string_to_str_into(&out.reg, &v.reg);
                out
            }
            _ => self.make_static_str(""),
        }
    }

    pub(crate) fn common_int_ty(op: BinOp, l_ty: &CgTy, r_ty: &CgTy) -> CgTy {
        if matches!(op, BinOp::Shl | BinOp::Shr) || l_ty.int_bits() > r_ty.int_bits() {
            l_ty.clone()
        } else if r_ty.int_bits() > l_ty.int_bits() || (r_ty.is_unsigned() && !l_ty.is_unsigned()) {
            r_ty.clone()
        } else {
            l_ty.clone()
        }
    }

    pub(crate) fn emit_verified_div_assumes(&mut self, lv: &Val, rv: &Val, fctx: &FnEmitCtx) {
        if self.opts.runtime_contracts
            || !fctx.is_verified
            || fctx.in_trusted_block
            || self.opts.opt_level.llvm_numeric() < 2
            || lv.ty.is_float()
            || rv.ty.is_float()
            || !lv.ty.is_int()
            || !rv.ty.is_int()
        {
            return;
        }
        let common = Self::common_int_ty(BinOp::Div, &lv.ty, &rv.ty);
        let bits = common.int_bits();
        if !matches!(bits, 8 | 16 | 32 | 64) {
            return;
        }
        let l = self.coerce_val(lv.clone(), &common);
        let r = self.coerce_val(rv.clone(), &common);
        let lt = common.llvm_name(self.opts.target);

        let r_const = r.reg.parse::<i128>().ok();
        let l_const = l.reg.parse::<i128>().ok();

        // 1. Divisor != 0 (skip if divisor is already a non-zero constant)
        if !r_const.is_some_and(|c| c != 0) {
            let nz = self.fresh_tmp();
            writeln!(self.body_ir, "  {nz} = icmp ne {lt} {}, 0", r.reg).unwrap();
            writeln!(self.body_ir, "  call void @llvm.assume(i1 {nz})").unwrap();
            self.stats.assumes_emitted += 1;
        }

        // 2. For signed division/remainder: !(lhs == MIN && rhs == -1)
        if !common.is_unsigned() {
            let min_val: i128 = -(1i128 << (bits - 1));
            let already_safe =
                r_const.is_some_and(|c| c != -1) || l_const.is_some_and(|c| c != min_val);
            if !already_safe {
                let is_min = self.fresh_tmp();
                let is_m1 = self.fresh_tmp();
                let both = self.fresh_tmp();
                let safe = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {is_min} = icmp eq {lt} {}, {min_val}",
                    l.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {is_m1} = icmp eq {lt} {}, -1", r.reg).unwrap();
                writeln!(self.body_ir, "  {both} = and i1 {is_min}, {is_m1}").unwrap();
                writeln!(self.body_ir, "  {safe} = xor i1 {both}, true").unwrap();
                writeln!(self.body_ir, "  call void @llvm.assume(i1 {safe})").unwrap();
                self.stats.assumes_emitted += 1;
            }
        }
    }

    pub(crate) fn expr_range_bound(
        &self,
        expr: &Expr,
        target_ty: &CgTy,
        fctx: &FnEmitCtx,
    ) -> Option<IntRangeBound> {
        let bits = target_ty.int_bits();
        if !matches!(bits, 8 | 16 | 32 | 64) {
            return None;
        }
        let is_unsigned = target_ty.is_unsigned();
        match &expr.kind {
            ExprKind::IntLit(raw) => {
                let v = parse_int_literal(raw)? as i128;
                let v_adj = if is_unsigned && v < 0 {
                    (v as i64 as u64) as i128
                } else {
                    v
                };
                let b = IntRangeBound::exact(bits, is_unsigned, v_adj);
                if b.is_empty() { None } else { Some(b) }
            }
            ExprKind::Unary {
                op: UnaryOp::Neg,
                expr: inner,
            } if !is_unsigned => {
                if let ExprKind::IntLit(raw) = &inner.kind {
                    let v = (parse_int_literal(raw)? as i128).checked_neg()?;
                    let b = IntRangeBound::exact(bits, false, v);
                    if b.is_empty() { None } else { Some(b) }
                } else {
                    None
                }
            }
            ExprKind::Ident(name) => {
                if let Some(b) = fctx.immutable_param_bounds.get(name) {
                    if b.bits == bits && b.is_unsigned == is_unsigned && !b.is_empty() {
                        return Some(b.clone());
                    }
                }
                if let Some(&cv) = self.consts.get(name) {
                    let b = IntRangeBound::exact(bits, is_unsigned, cv as i128);
                    if !b.is_empty() {
                        return Some(b);
                    }
                }
                None
            }
            _ => None,
        }
    }

    pub(crate) fn proven_int_op_nowrap(
        &self,
        op: BinOp,
        left: &Expr,
        right: &Expr,
        l_ty: &CgTy,
        r_ty: &CgTy,
        fctx: &FnEmitCtx,
    ) -> (bool, bool) {
        let common = Self::common_int_ty(op, l_ty, r_ty);
        let Some(lb) = self.expr_range_bound(left, &common, fctx) else {
            return (false, false);
        };
        let Some(rb) = self.expr_range_bound(right, &common, fctx) else {
            return (false, false);
        };
        match op {
            BinOp::Add => lb.add_no_overflow(&rb),
            BinOp::Sub => lb.sub_no_overflow(&rb),
            BinOp::Mul => lb.mul_no_overflow(&rb),
            _ => (false, false),
        }
    }

    pub(crate) fn emit_binop(&mut self, op: BinOp, lv: Val, rv: Val) -> Val {
        self.emit_binop_with_flags(op, lv, rv, false, false)
    }

    pub(crate) fn emit_binop_with_flags(&mut self, op: BinOp, lv: Val, rv: Val, nsw: bool, nuw: bool) -> Val {
        // Option == Option / Option != Option
        if matches!(op, BinOp::Eq | BinOp::Ne) {
            if let (CgTy::DmHandle(_), CgTy::DmHandle(_)) = (&lv.ty, &rv.ty) {
                let l_idx_p = self.fresh_tmp();
                let r_idx_p = self.fresh_tmp();
                let l_gen_p = self.fresh_tmp();
                let r_gen_p = self.fresh_tmp();
                let l_idx = self.fresh_tmp();
                let r_idx = self.fresh_tmp();
                let l_gen = self.fresh_tmp();
                let r_gen = self.fresh_tmp();
                let eq_idx = self.fresh_tmp();
                let eq_gen = self.fresh_tmp();
                let both_eq = self.fresh_tmp();
                writeln!(self.body_ir, "  {l_idx_p} = getelementptr inbounds nuw %DmHandle, ptr {}, i32 0, i32 0", lv.reg).unwrap();
                writeln!(self.body_ir, "  {r_idx_p} = getelementptr inbounds nuw %DmHandle, ptr {}, i32 0, i32 0", rv.reg).unwrap();
                writeln!(self.body_ir, "  {l_gen_p} = getelementptr inbounds nuw %DmHandle, ptr {}, i32 0, i32 1", lv.reg).unwrap();
                writeln!(self.body_ir, "  {r_gen_p} = getelementptr inbounds nuw %DmHandle, ptr {}, i32 0, i32 1", rv.reg).unwrap();
                writeln!(self.body_ir, "  {l_idx} = load i32, ptr {l_idx_p}").unwrap();
                writeln!(self.body_ir, "  {r_idx} = load i32, ptr {r_idx_p}").unwrap();
                writeln!(self.body_ir, "  {l_gen} = load i32, ptr {l_gen_p}").unwrap();
                writeln!(self.body_ir, "  {r_gen} = load i32, ptr {r_gen_p}").unwrap();
                writeln!(self.body_ir, "  {eq_idx} = icmp eq i32 {l_idx}, {r_idx}").unwrap();
                writeln!(self.body_ir, "  {eq_gen} = icmp eq i32 {l_gen}, {r_gen}").unwrap();
                writeln!(self.body_ir, "  {both_eq} = and i1 {eq_idx}, {eq_gen}").unwrap();
                if op == BinOp::Eq {
                    return Val { reg: both_eq, ty: CgTy::I1 };
                } else {
                    let ne = self.fresh_tmp();
                    writeln!(self.body_ir, "  {ne} = xor i1 {both_eq}, true").unwrap();
                    return Val { reg: ne, ty: CgTy::I1 };
                }
            }
            if let (CgTy::Box(li), CgTy::Box(ri)) = (lv.ty.clone(), rv.ty.clone()) {
                let lu = self.emit_unbox_borrow(&lv, &li);
                let ru = self.emit_unbox_borrow(&rv, &ri);
                return self.emit_binop_with_flags(op, lu, ru, nsw, nuw);
            }
            if let (CgTy::Option(li), CgTy::Option(ri)) = (lv.ty.clone(), rv.ty.clone()) {
                if (lv.ty.is_niche_option_bool() || lv.ty.is_niche_option_enum()) && lv.ty == rv.ty {
                    let lt = lv.ty.llvm_name(self.opts.target);
                    let pred = if op == BinOp::Eq { "eq" } else { "ne" };
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = icmp {pred} {lt} {}, {}",
                        lv.reg, rv.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                let l_some = self.emit_option_is_some(&lv);
                let r_some = self.emit_option_is_some(&rv);
                let tags_eq = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {tags_eq} = icmp eq i1 {}, {}",
                    l_some.reg, r_some.reg
                )
                .unwrap();
                let res = self.alloc_and_init_slot(&Val {
                    reg: "false".to_string(),
                    ty: CgTy::I1,
                });
                let same_tag_lbl = self.fresh_lbl("opt_eq_tag");
                let both_some_lbl = self.fresh_lbl("opt_eq_some");
                let both_none_lbl = self.fresh_lbl("opt_eq_none");
                let end_lbl = self.fresh_lbl("opt_eq_end");
                writeln!(
                    self.body_ir,
                    "  br i1 {tags_eq}, label %{same_tag_lbl}, label %{end_lbl}"
                )
                .unwrap();
                writeln!(self.body_ir, "{same_tag_lbl}:").unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {}, label %{both_some_lbl}, label %{both_none_lbl}",
                    l_some.reg
                )
                .unwrap();
                writeln!(self.body_ir, "{both_none_lbl}:").unwrap();
                writeln!(self.body_ir, "  store i1 true, ptr {}", res.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
                writeln!(self.body_ir, "{both_some_lbl}:").unwrap();
                if matches!(li.as_ref(), CgTy::Void) || matches!(ri.as_ref(), CgTy::Void) {
                    writeln!(self.body_ir, "  store i1 true, ptr {}", res.ptr).unwrap();
                } else {
                    let lpay = self.emit_option_payload(&lv, &li);
                    let rpay = self.emit_option_payload(&rv, &ri);
                    let peq = self.emit_binop(BinOp::Eq, lpay, rpay);
                    self.store_into_ptr(&res.ptr, &peq);
                }
                writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
                writeln!(self.body_ir, "{end_lbl}:").unwrap();
                let eq_v = self.load_slot(&res);
                if op == BinOp::Ne {
                    let ne = self.fresh_tmp();
                    writeln!(self.body_ir, "  {ne} = xor i1 {}, true", eq_v.reg).unwrap();
                    return Val { reg: ne, ty: CgTy::I1 };
                }
                return eq_v;
            }
        }
        // String/Str/Bytes equality & concatenation
        if matches!(lv.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
            && matches!(rv.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
        {
            let ls = self.string_to_str(&lv);
            let rs = self.string_to_str(&rv);
            match op {
                BinOp::Eq | BinOp::Ne => {
                    // Inline length & pointer fast path before calling `@dm_rt_str_eq`:
                    // rejects mismatched lengths and accepts empty / pointer-identical strings
                    // with zero runtime call.
                    let sz = self.opts.target.size_ty();
                    let ll_gep = self.fresh_tmp();
                    let rl_gep = self.fresh_tmp();
                    let llen = self.fresh_tmp();
                    let rlen = self.fresh_tmp();
                    let len_eq = self.fresh_tmp();
                    let len_fail_lbl = self.fresh_lbl("streq_len_ne");
                    let chk_ptr_lbl = self.fresh_lbl("streq_chk_ptr");
                    let cmp_lbl = self.fresh_lbl("streq_cmp");
                    let done_lbl = self.fresh_lbl("streq_done");
                    writeln!(
                        self.body_ir,
                        "  {ll_gep} = getelementptr inbounds nuw %DmStr, ptr {}, i32 0, i32 1",
                        ls.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {rl_gep} = getelementptr inbounds nuw %DmStr, ptr {}, i32 0, i32 1",
                        rs.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {llen} = load {sz}, ptr {ll_gep}").unwrap();
                    writeln!(self.body_ir, "  {rlen} = load {sz}, ptr {rl_gep}").unwrap();
                    writeln!(self.body_ir, "  {len_eq} = icmp eq {sz} {llen}, {rlen}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {len_eq}, label %{chk_ptr_lbl}, label %{len_fail_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{len_fail_lbl}:").unwrap();
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{chk_ptr_lbl}:").unwrap();
                    let is_zero = self.fresh_tmp();
                    let lptr = self.fresh_tmp();
                    let rptr = self.fresh_tmp();
                    let ptr_eq = self.fresh_tmp();
                    let trivial = self.fresh_tmp();
                    writeln!(self.body_ir, "  {is_zero} = icmp eq {sz} {llen}, 0").unwrap();
                    writeln!(self.body_ir, "  {lptr} = load ptr, ptr {}", ls.reg).unwrap();
                    writeln!(self.body_ir, "  {rptr} = load ptr, ptr {}", rs.reg).unwrap();
                    writeln!(self.body_ir, "  {ptr_eq} = icmp eq ptr {lptr}, {rptr}").unwrap();
                    writeln!(self.body_ir, "  {trivial} = or i1 {is_zero}, {ptr_eq}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {trivial}, label %{done_lbl}, label %{cmp_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{cmp_lbl}:").unwrap();
                    let cmp_res = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {cmp_res} = call i1 @dm_rt_str_eq(ptr {}, ptr {})",
                        ls.reg, rs.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    let eq = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {eq} = phi i1 [ false, %{len_fail_lbl} ], [ true, %{chk_ptr_lbl} ], [ {cmp_res}, %{cmp_lbl} ]"
                    )
                    .unwrap();
                    if op == BinOp::Ne {
                        let ne = self.fresh_tmp();
                        writeln!(self.body_ir, "  {ne} = xor i1 {eq}, true").unwrap();
                        return Val { reg: ne, ty: CgTy::I1 };
                    }
                    return Val { reg: eq, ty: CgTy::I1 };
                }
                BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    // Lexicographical byte comparison with UB-safe `min_len != 0` guard before `@memcmp`.
                    let sz = self.opts.target.size_ty();
                    let lp_gep = self.fresh_tmp();
                    let lp = self.fresh_tmp();
                    let ll_gep = self.fresh_tmp();
                    let ll = self.fresh_tmp();
                    let rp_gep = self.fresh_tmp();
                    let rp = self.fresh_tmp();
                    let rl_gep = self.fresh_tmp();
                    let rl = self.fresh_tmp();
                    writeln!(self.body_ir, "  {lp_gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 0", ls.reg).unwrap();
                    writeln!(self.body_ir, "  {lp} = load ptr, ptr {lp_gep}").unwrap();
                    writeln!(self.body_ir, "  {ll_gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 1", ls.reg).unwrap();
                    writeln!(self.body_ir, "  {ll} = load {sz}, ptr {ll_gep}").unwrap();
                    writeln!(self.body_ir, "  {rp_gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 0", rs.reg).unwrap();
                    writeln!(self.body_ir, "  {rp} = load ptr, ptr {rp_gep}").unwrap();
                    writeln!(self.body_ir, "  {rl_gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 1", rs.reg).unwrap();
                    writeln!(self.body_ir, "  {rl} = load {sz}, ptr {rl_gep}").unwrap();

                    let l_lt_r = self.fresh_tmp();
                    let min_len = self.fresh_tmp();
                    let has_bytes = self.fresh_tmp();
                    writeln!(self.body_ir, "  {l_lt_r} = icmp ult {sz} {ll}, {rl}").unwrap();
                    writeln!(self.body_ir, "  {min_len} = select i1 {l_lt_r}, {sz} {ll}, {sz} {rl}").unwrap();
                    writeln!(self.body_ir, "  {has_bytes} = icmp ne {sz} {min_len}, 0").unwrap();

                    let cmp_slot = self.alloc_and_init_slot(&Val {
                        reg: "0".to_string(),
                        ty: CgTy::I32,
                    });
                    let mc_lbl = self.fresh_lbl("strcmp_mc");
                    let done_lbl = self.fresh_lbl("strcmp_done");
                    writeln!(self.body_ir, "  br i1 {has_bytes}, label %{mc_lbl}, label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{mc_lbl}:").unwrap();
                    let mc = self.fresh_tmp();
                    writeln!(self.body_ir, "  {mc} = call i32 @memcmp(ptr {lp}, ptr {rp}, {sz} {min_len})").unwrap();
                    writeln!(self.body_ir, "  store i32 {mc}, ptr {}", cmp_slot.ptr).unwrap();
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();

                    let cv = self.load_slot(&cmp_slot);
                    let mc_eq = self.fresh_tmp();
                    let (mc_pred, len_pred) = match op {
                        BinOp::Lt => ("slt", "ult"),
                        BinOp::Le => ("slt", "ule"),
                        BinOp::Gt => ("sgt", "ugt"),
                        BinOp::Ge => ("sgt", "uge"),
                        _ => unreachable!(),
                    };
                    let mc_res = self.fresh_tmp();
                    let len_res = self.fresh_tmp();
                    let final_res = self.fresh_tmp();
                    writeln!(self.body_ir, "  {mc_eq} = icmp eq i32 {}, 0", cv.reg).unwrap();
                    writeln!(self.body_ir, "  {mc_res} = icmp {mc_pred} i32 {}, 0", cv.reg).unwrap();
                    writeln!(self.body_ir, "  {len_res} = icmp {len_pred} {sz} {ll}, {rl}").unwrap();
                    writeln!(self.body_ir, "  {final_res} = select i1 {mc_eq}, i1 {len_res}, i1 {mc_res}").unwrap();
                    return Val {
                        reg: final_res,
                        ty: CgTy::I1,
                    };
                }
                BinOp::Add => {
                    let out = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_concat(ptr {}, ptr {}, ptr {})",
                        out.reg, ls.reg, rs.reg
                    )
                    .unwrap();
                    return out;
                }
                _ => {}
            }
        }

        // Pointer equality (`RawPtr == RawPtr`, `p == Ffi.null`, `p != Ffi.null`)
        if matches!(lv.ty, CgTy::RawPtr) || matches!(rv.ty, CgTy::RawPtr) {
            let l = self.coerce_val(lv, &CgTy::RawPtr);
            let r = self.coerce_val(rv, &CgTy::RawPtr);
            let t = self.fresh_tmp();
            let pred = match op {
                BinOp::Eq => "eq",
                BinOp::Ne => "ne",
                _ => "eq",
            };
            writeln!(self.body_ir, "  {t} = icmp {pred} ptr {}, {}", l.reg, r.reg).unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }

        // Logical operators
        if matches!(op, BinOp::And | BinOp::Or | BinOp::Implies) {
            let l = self.coerce_to_i1(&lv);
            let r = self.coerce_to_i1(&rv);
            let t = self.fresh_tmp();
            match op {
                BinOp::And => writeln!(self.body_ir, "  {t} = and i1 {}, {}", l.reg, r.reg).unwrap(),
                BinOp::Or => writeln!(self.body_ir, "  {t} = or i1 {}, {}", l.reg, r.reg).unwrap(),
                BinOp::Implies => {
                    let nl = self.fresh_tmp();
                    writeln!(self.body_ir, "  {nl} = xor i1 {}, true", l.reg).unwrap();
                    writeln!(self.body_ir, "  {t} = or i1 {nl}, {}", r.reg).unwrap();
                }
                _ => unreachable!(),
            }
            return Val { reg: t, ty: CgTy::I1 };
        }

        // SIMD vector arithmetic, bitwise, and lane-wise comparisons (supports scalar broadcast!)
        if matches!(lv.ty, CgTy::SimdVec(_, _)) || matches!(rv.ty, CgTy::SimdVec(_, _)) {
            let (elem, n) = match (&lv.ty, &rv.ty) {
                (CgTy::SimdVec(e, n), _) => ((**e).clone(), *n),
                (_, CgTy::SimdVec(e, n)) => ((**e).clone(), *n),
                _ => unreachable!(),
            };
            let vty = CgTy::SimdVec(Box::new(elem.clone()), n);
            let l = self.coerce_val(lv, &vty);
            let r = self.coerce_val(rv, &vty);
            let vll = vty.llvm_name(self.opts.target);
            let t = self.fresh_tmp();
            if elem.is_float() {
                let fmf = self.fmf();
                let (instr, res_ty) = match op {
                    BinOp::Add => (format!("fadd {fmf}{vll}"), vty),
                    BinOp::Sub => (format!("fsub {fmf}{vll}"), vty),
                    BinOp::Mul => (format!("fmul {fmf}{vll}"), vty),
                    BinOp::Div => (format!("fdiv {fmf}{vll}"), vty),
                    BinOp::Eq => (format!("fcmp {fmf}oeq {vll}"), CgTy::SimdVec(Box::new(CgTy::I1), n)),
                    BinOp::Ne => (format!("fcmp {fmf}une {vll}"), CgTy::SimdVec(Box::new(CgTy::I1), n)),
                    BinOp::Lt => (format!("fcmp {fmf}olt {vll}"), CgTy::SimdVec(Box::new(CgTy::I1), n)),
                    BinOp::Le => (format!("fcmp {fmf}ole {vll}"), CgTy::SimdVec(Box::new(CgTy::I1), n)),
                    BinOp::Gt => (format!("fcmp {fmf}ogt {vll}"), CgTy::SimdVec(Box::new(CgTy::I1), n)),
                    BinOp::Ge => (format!("fcmp {fmf}oge {vll}"), CgTy::SimdVec(Box::new(CgTy::I1), n)),
                    _ => (format!("fadd {fmf}{vll}"), vty),
                };
                writeln!(self.body_ir, "  {t} = {instr} {}, {}", l.reg, r.reg).unwrap();
                return Val { reg: t, ty: res_ty };
            } else {
                let u = elem.is_unsigned();
                let mask_ty = CgTy::SimdVec(Box::new(CgTy::I1), n);
                let (instr, res_ty) = match op {
                    BinOp::Add => ("add", vty),
                    BinOp::Sub => ("sub", vty),
                    BinOp::Mul => ("mul", vty),
                    BinOp::Div => (if u { "udiv" } else { "sdiv" }, vty),
                    BinOp::Rem => (if u { "urem" } else { "srem" }, vty),
                    BinOp::BitAnd => ("and", vty),
                    BinOp::BitOr => ("or", vty),
                    BinOp::BitXor => ("xor", vty),
                    BinOp::Shl => ("shl", vty),
                    BinOp::Shr => (if u { "lshr" } else { "ashr" }, vty),
                    BinOp::Eq => ("icmp eq", mask_ty),
                    BinOp::Ne => ("icmp ne", mask_ty),
                    BinOp::Lt => (if u { "icmp ult" } else { "icmp slt" }, mask_ty),
                    BinOp::Le => (if u { "icmp ule" } else { "icmp sle" }, mask_ty),
                    BinOp::Gt => (if u { "icmp ugt" } else { "icmp sgt" }, mask_ty),
                    BinOp::Ge => (if u { "icmp uge" } else { "icmp sge" }, mask_ty),
                    _ => ("add", vty),
                };
                writeln!(self.body_ir, "  {t} = {instr} {vll} {}, {}", l.reg, r.reg).unwrap();
                return Val { reg: t, ty: res_ty };
            }
        }

        // Float arithmetic & comparisons
        if lv.ty.is_float() || rv.ty.is_float() {
            let orig_target = if lv.ty == rv.ty && lv.ty.is_float() {
                lv.ty.clone()
            } else if lv.ty.is_float() && rv.ty.is_float() {
                if lv.ty.float_bits() >= rv.ty.float_bits()
                    && !matches!(
                        (&lv.ty, &rv.ty),
                        (CgTy::F16, CgTy::BF16)
                            | (CgTy::BF16, CgTy::F16)
                            | (CgTy::F8E4M3, CgTy::F8E5M2)
                            | (CgTy::F8E5M2, CgTy::F8E4M3)
                    )
                {
                    lv.ty.clone()
                } else if rv.ty.float_bits() > lv.ty.float_bits() {
                    rv.ty.clone()
                } else {
                    CgTy::F32
                }
            } else if lv.ty.is_float() {
                lv.ty.clone()
            } else {
                rv.ty.clone()
            };
            // Sub-16-bit floats (FP8 / FP4) compute in F32 register and round back
            let compute_ty = if orig_target.is_sub16_float() {
                CgTy::F32
            } else {
                orig_target.clone()
            };
            let f_ll = compute_ty.llvm_name(self.opts.target);
            let l = self.coerce_val(lv, &compute_ty);
            let r = self.coerce_val(rv, &compute_ty);
            let t = self.fresh_tmp();
            let fmf = self.fmf();
            let (instr, res_ty) = match op {
                BinOp::Add => (format!("fadd {fmf}{f_ll}"), compute_ty.clone()),
                BinOp::Sub => (format!("fsub {fmf}{f_ll}"), compute_ty.clone()),
                BinOp::Mul => (format!("fmul {fmf}{f_ll}"), compute_ty.clone()),
                BinOp::Div => (format!("fdiv {fmf}{f_ll}"), compute_ty.clone()),
                BinOp::Rem => (format!("frem {fmf}{f_ll}"), compute_ty.clone()),
                BinOp::Eq => (format!("fcmp {fmf}oeq {f_ll}"), CgTy::I1),
                BinOp::Ne => (format!("fcmp {fmf}une {f_ll}"), CgTy::I1),
                BinOp::Lt => (format!("fcmp {fmf}olt {f_ll}"), CgTy::I1),
                BinOp::Le => (format!("fcmp {fmf}ole {f_ll}"), CgTy::I1),
                BinOp::Gt => (format!("fcmp {fmf}ogt {f_ll}"), CgTy::I1),
                BinOp::Ge => (format!("fcmp {fmf}oge {f_ll}"), CgTy::I1),
                _ => (format!("fadd {fmf}{f_ll}"), compute_ty.clone()),
            };
            writeln!(self.body_ir, "  {t} = {instr} {}, {}", l.reg, r.reg).unwrap();
            let out = Val { reg: t, ty: res_ty };
            if orig_target.is_sub16_float() && out.ty.is_float() {
                return self.coerce_val(out, &orig_target);
            }
            return out;
        }

        // Integer arithmetic & comparisons
        let common = Self::common_int_ty(op, &lv.ty, &rv.ty);
        let l = self.coerce_val(lv, &common);
        let r = self.coerce_val(rv, &common);
        let lt = common.llvm_name(self.opts.target);
        let u = common.is_unsigned();
        let t = self.fresh_tmp();

        let (instr, res_ty) = match op {
            BinOp::Add => (
                match (nsw, nuw) {
                    (true, true) => "add nuw nsw",
                    (true, false) => "add nsw",
                    (false, true) => "add nuw",
                    (false, false) => "add",
                },
                common,
            ),
            BinOp::Sub => (
                match (nsw, nuw) {
                    (true, true) => "sub nuw nsw",
                    (true, false) => "sub nsw",
                    (false, true) => "sub nuw",
                    (false, false) => "sub",
                },
                common,
            ),
            BinOp::Mul => (
                match (nsw, nuw) {
                    (true, true) => "mul nuw nsw",
                    (true, false) => "mul nsw",
                    (false, true) => "mul nuw",
                    (false, false) => "mul",
                },
                common,
            ),
            BinOp::Div => (if u { "udiv" } else { "sdiv" }, common),
            BinOp::Rem => (if u { "urem" } else { "srem" }, common),
            BinOp::BitAnd => ("and", common),
            BinOp::BitOr => ("or", common),
            BinOp::BitXor => ("xor", common),
            BinOp::Shl => ("shl", common),
            BinOp::Shr => (if u { "lshr" } else { "ashr" }, common),
            BinOp::Eq => ("icmp eq", CgTy::I1),
            BinOp::Ne => ("icmp ne", CgTy::I1),
            BinOp::Lt => (if u { "icmp ult" } else { "icmp slt" }, CgTy::I1),
            BinOp::Le => (if u { "icmp ule" } else { "icmp sle" }, CgTy::I1),
            BinOp::Gt => (if u { "icmp ugt" } else { "icmp sgt" }, CgTy::I1),
            BinOp::Ge => (if u { "icmp uge" } else { "icmp sge" }, CgTy::I1),
            _ => ("add", common),
        };
        writeln!(self.body_ir, "  {t} = {instr} {lt} {}, {}", l.reg, r.reg).unwrap();
        Val { reg: t, ty: res_ty }
    }

    pub(crate) fn emit_push_spread_into_array(&mut self, dst_arr_ptr: &str, dst_elem_ty: &CgTy, src: &Val) {
        let sz = self.opts.target.size_ty();
        match src.ty.clone() {
            CgTy::DmArray(src_elem) => {
                let (data_ptr, len) = self.hoist_array_data_and_len(&src.reg);
                let len64 = self.from_size_val(len);
                let idx = self.alloc_and_init_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
                let elem_slot_ll = src_elem.llvm_slot_name(self.opts.target);
                let direct_gep = Self::can_direct_gep_array_elem(&src_elem);

                let cond_l = self.fresh_lbl("sp_c");
                let body_l = self.fresh_lbl("sp_b");
                let end_l = self.fresh_lbl("sp_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let i = self.load_slot(&idx);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {}", i.reg, len64.reg).unwrap();
                writeln!(self.body_ir, "  br i1 {cmp}, label %{body_l}, label %{end_l}").unwrap();

                writeln!(self.body_ir, "{body_l}:").unwrap();
                let isz = self.coerce_size(i.clone());
                let eptr = self.fresh_tmp();
                if direct_gep {
                    writeln!(
                        self.body_ir,
                        "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                        isz.reg
                    )
                    .unwrap();
                } else {
                    writeln!(
                        self.body_ir,
                        "  {eptr} = call ptr @dm_array_get_ptr(ptr {}, {sz} {})",
                        src.reg, isz.reg
                    )
                    .unwrap();
                }
                if self.is_droppable(dst_elem_ty) && src_elem.as_ref() == dst_elem_ty {
                    let cloned = self.alloc_agg(dst_elem_ty);
                    self.emit_clone_into_ptr(&cloned.reg, &eptr, dst_elem_ty);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst_arr_ptr}, ptr {})",
                        cloned.reg
                    )
                    .unwrap();
                } else if src_elem.as_ref() == dst_elem_ty {
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst_arr_ptr}, ptr {eptr})"
                    )
                    .unwrap();
                } else {
                    let ev = self.load_slot(&LocalSlot {
                        ptr: eptr,
                        ty: *src_elem,
                    });
                    let cv = self.coerce_val(ev, dst_elem_ty);
                    let s = self.store_to_slot(&cv);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst_arr_ptr}, ptr {})",
                        s.ptr
                    )
                    .unwrap();
                }
                let ni = self.fresh_tmp();
                writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{end_l}:").unwrap();
            }
            CgTy::FixedArray(src_elem, n) => {
                let idx = self.alloc_and_init_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
                let elem_slot_ll = src_elem.llvm_slot_name(self.opts.target);
                let cond_l = self.fresh_lbl("spfa_c");
                let body_l = self.fresh_lbl("spfa_b");
                let end_l = self.fresh_lbl("spfa_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let i = self.load_slot(&idx);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {n}", i.reg).unwrap();
                writeln!(self.body_ir, "  br i1 {cmp}, label %{body_l}, label %{end_l}").unwrap();

                writeln!(self.body_ir, "{body_l}:").unwrap();
                let eptr = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {eptr} = getelementptr inbounds [{n} x {elem_slot_ll}], ptr {}, i64 0, i64 {}",
                    src.reg, i.reg
                )
                .unwrap();
                if self.is_droppable(dst_elem_ty) && src_elem.as_ref() == dst_elem_ty {
                    let cloned = self.alloc_agg(dst_elem_ty);
                    self.emit_clone_into_ptr(&cloned.reg, &eptr, dst_elem_ty);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst_arr_ptr}, ptr {})",
                        cloned.reg
                    )
                    .unwrap();
                } else if src_elem.as_ref() == dst_elem_ty {
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst_arr_ptr}, ptr {eptr})"
                    )
                    .unwrap();
                } else {
                    let ev = self.load_slot(&LocalSlot {
                        ptr: eptr,
                        ty: *src_elem,
                    });
                    let cv = self.coerce_val(ev, dst_elem_ty);
                    let s = self.store_to_slot(&cv);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst_arr_ptr}, ptr {})",
                        s.ptr
                    )
                    .unwrap();
                }
                let ni = self.fresh_tmp();
                writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{end_l}:").unwrap();
            }
            _ => {}
        }
    }

    pub(crate) fn emit_in_op(&mut self, left: &Expr, right: &Expr, fctx: &mut FnEmitCtx) -> Val {
        let prev = fctx.expected_ty.take();
        let lv = self.emit_expr(left, fctx);
        fctx.expected_ty = prev;

        // 1. Range literal: `x in a..b` / `a..=b` / `a...b` -> tight icmp bounds check
        if let ExprKind::Range {
            start,
            end,
            inclusive,
        } = &right.kind
        {
            match (start.as_deref(), end.as_deref()) {
                (Some(s), Some(e)) => {
                    let lo = self.emit_expr(s, fctx);
                    let hi = self.emit_expr(e, fctx);
                    let c1 = self.emit_binop(BinOp::Ge, lv.clone(), lo);
                    let c2 = self.emit_binop(if *inclusive { BinOp::Le } else { BinOp::Lt }, lv, hi);
                    return self.emit_binop(BinOp::And, c1, c2);
                }
                (Some(s), None) => {
                    let lo = self.emit_expr(s, fctx);
                    return self.emit_binop(BinOp::Ge, lv, lo);
                }
                (None, Some(e)) => {
                    let hi = self.emit_expr(e, fctx);
                    return self.emit_binop(if *inclusive { BinOp::Le } else { BinOp::Lt }, lv, hi);
                }
                (None, None) => {
                    return Val {
                        reg: "true".to_string(),
                        ty: CgTy::I1,
                    };
                }
            }
        }

        // 2. Tuple literal: `x in (a, b, c)` -> short-circuit OR equality chain
        if let ExprKind::Tuple(elems) = &right.kind {
            if elems.is_empty() {
                return Val {
                    reg: "false".to_string(),
                    ty: CgTy::I1,
                };
            }
            let res = self.alloc_and_init_slot(&Val {
                reg: "false".to_string(),
                ty: CgTy::I1,
            });
            let end_l = self.fresh_lbl("in_tup_e");
            for (idx, e) in elems.iter().enumerate() {
                let ev = self.emit_expr(e, fctx);
                let eq = self.emit_val_eq(lv.clone(), ev, fctx);
                let hit_l = self.fresh_lbl(&format!("in_tup_h{idx}"));
                let nxt_l = self.fresh_lbl(&format!("in_tup_n{idx}"));
                writeln!(
                    self.body_ir,
                    "  br i1 {}, label %{hit_l}, label %{nxt_l}",
                    eq.reg
                )
                .unwrap();
                writeln!(self.body_ir, "{hit_l}:").unwrap();
                writeln!(self.body_ir, "  store i1 true, ptr {}", res.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{end_l}").unwrap();
                writeln!(self.body_ir, "{nxt_l}:").unwrap();
            }
            writeln!(self.body_ir, "  br label %{end_l}").unwrap();
            writeln!(self.body_ir, "{end_l}:").unwrap();
            return self.load_slot(&res);
        }

        // 3. Runtime container: Str/String, Array, FixedArray, or Struct (`contains?` / `has_key?` / `has?`)
        let rv = if let Some((ptr, ty)) = self.emit_lvalue_ptr(right, fctx) {
            if ty.is_aggregate() {
                Val { reg: ptr, ty }
            } else {
                self.load_slot(&LocalSlot { ptr, ty })
            }
        } else {
            self.emit_expr(right, fctx)
        };

        match rv.ty.clone() {
            CgTy::DmStr | CgTy::DmString | CgTy::DmBytes => {
                let hay = self.string_to_str(&rv);
                let idx_r = self.fresh_tmp();
                if matches!(lv.ty, CgTy::DmStr | CgTy::DmString | CgTy::DmBytes) {
                    let needle = self.string_to_str(&lv);
                    writeln!(
                        self.body_ir,
                        "  {idx_r} = call i64 @dm_rt_str_index_of_str(ptr {}, ptr {})",
                        hay.reg, needle.reg
                    )
                    .unwrap();
                } else {
                    let ch = self.coerce_val(lv, &CgTy::I32);
                    writeln!(
                        self.body_ir,
                        "  {idx_r} = call i64 @dm_rt_str_index_of_char(ptr {}, i32 {})",
                        hay.reg, ch.reg
                    )
                    .unwrap();
                }
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp sge i64 {idx_r}, 0").unwrap();
                Val {
                    reg: cmp,
                    ty: CgTy::I1,
                }
            }
            CgTy::DmArray(elem_ty) => self.emit_array_contains(&rv.reg, &elem_ty, lv, fctx),
            CgTy::FixedArray(elem_ty, n) => {
                let res = self.alloc_and_init_slot(&Val {
                    reg: "false".to_string(),
                    ty: CgTy::I1,
                });
                let idx = self.alloc_and_init_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
                let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
                let cond_l = self.fresh_lbl("in_fa_c");
                let body_l = self.fresh_lbl("in_fa_b");
                let hit_l = self.fresh_lbl("in_fa_h");
                let step_l = self.fresh_lbl("in_fa_s");
                let end_l = self.fresh_lbl("in_fa_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let i = self.load_slot(&idx);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {n}", i.reg).unwrap();
                writeln!(self.body_ir, "  br i1 {cmp}, label %{body_l}, label %{end_l}").unwrap();

                writeln!(self.body_ir, "{body_l}:").unwrap();
                let eptr = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {eptr} = getelementptr inbounds [{n} x {elem_slot_ll}], ptr {}, i64 0, i64 {}",
                    rv.reg, i.reg
                )
                .unwrap();
                let ev = self.load_slot(&LocalSlot {
                    ptr: eptr,
                    ty: *elem_ty,
                });
                let eq = self.emit_val_eq(ev, lv, fctx);
                writeln!(
                    self.body_ir,
                    "  br i1 {}, label %{hit_l}, label %{step_l}",
                    eq.reg
                )
                .unwrap();
                writeln!(self.body_ir, "{hit_l}:").unwrap();
                writeln!(self.body_ir, "  store i1 true, ptr {}", res.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{end_l}").unwrap();

                writeln!(self.body_ir, "{step_l}:").unwrap();
                let ni = self.fresh_tmp();
                writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

                writeln!(self.body_ir, "{end_l}:").unwrap();
                self.load_slot(&res)
            }
            CgTy::Struct(sname) => {
                for mname in ["contains?", "has_key?", "has?", "includes?"] {
                    if let Some(meta) = self
                        .method_metas
                        .get(&(sname.clone(), mname.to_string()))
                        .cloned()
                        .or_else(|| self.ensure_generic_method(&sname, mname))
                    {
                        return self.emit_direct_call_with_vals(
                            &meta,
                            Some(&rv.reg),
                            vec![lv],
                            fctx,
                        );
                    }
                }
                Val {
                    reg: "false".to_string(),
                    ty: CgTy::I1,
                }
            }
            _ => Val {
                reg: "false".to_string(),
                ty: CgTy::I1,
            },
        }
    }

    pub(crate) fn emit_val_eq(&mut self, a: Val, b: Val, fctx: &FnEmitCtx) -> Val {
        if let CgTy::Struct(sname) | CgTy::Enum(sname) | CgTy::PayloadEnum(sname) = &a.ty {
            let sname = sname.clone();
            if let Some(meta) = self
                .method_metas
                .get(&(sname.clone(), "equals?".to_string()))
                .cloned()
                .or_else(|| self.ensure_generic_method(&sname, "equals?"))
            {
                let sp = self.self_ptr_for_val(&a);
                return self.emit_direct_call_with_vals(&meta, Some(&sp), vec![b], fctx);
            }
        }
        self.emit_binop(BinOp::Eq, a, b)
    }

    pub(crate) fn emit_array_contains(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        needle: Val,
        fctx: &FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let res = self.alloc_and_init_slot(&Val {
            reg: "false".to_string(),
            ty: CgTy::I1,
        });
        let idx = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let cond_l = self.fresh_lbl("in_arr_c");
        let body_l = self.fresh_lbl("in_arr_b");
        let hit_l = self.fresh_lbl("in_arr_h");
        let step_l = self.fresh_lbl("in_arr_s");
        let end_l = self.fresh_lbl("in_arr_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {}", i.reg, len64.reg).unwrap();
        writeln!(self.body_ir, "  br i1 {cmp}, label %{body_l}, label %{end_l}").unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let isz = self.coerce_size(i.clone());
        let eptr = self.fresh_tmp();
        if direct_gep {
            writeln!(
                self.body_ir,
                "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                isz.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  {eptr} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} {})",
                isz.reg
            )
            .unwrap();
        }
        let ev = self.load_slot(&LocalSlot {
            ptr: eptr,
            ty: elem_ty.clone(),
        });
        let eq = self.emit_val_eq(ev, needle, fctx);
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{hit_l}, label %{step_l}",
            eq.reg
        )
        .unwrap();

        writeln!(self.body_ir, "{hit_l}:").unwrap();
        writeln!(self.body_ir, "  store i1 true, ptr {}", res.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{end_l}").unwrap();

        writeln!(self.body_ir, "{step_l}:").unwrap();
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&res)
    }

    pub(crate) fn emit_struct_update(
        &mut self,
        base: &Expr,
        updates: &[(String, Expr)],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let prev_exp = fctx.expected_ty.take();
        let base_val = self.emit_expr(base, fctx);
        fctx.expected_ty = prev_exp;
        let CgTy::Struct(sname) = base_val.ty.clone() else {
            return base_val;
        };
        let Some(layout) = self.structs.get(&sname).cloned() else {
            return base_val;
        };
        let out = self.alloc_agg(&CgTy::Struct(sname.clone()));
        self.emit_memcpy(&out.reg, &base_val.reg, &CgTy::Struct(sname.clone()));
        let updated_names: HashSet<&str> = updates.iter().map(|(n, _)| n.as_str()).collect();
        for (idx, (fname, fty)) in layout.fields.iter().enumerate() {
            if !updated_names.contains(fname.as_str())
                && self.is_droppable(fty)
                && !self.contains_custom_drop(fty)
            {
                let lidx = layout.llvm_field_idx(idx);
                let src_gep = self.fresh_tmp();
                let dst_gep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {src_gep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {lidx}",
                    base_val.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  {dst_gep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {lidx}",
                    out.reg
                )
                .unwrap();
                self.emit_clone_into_ptr(&dst_gep, &src_gep, fty);
            }
        }
        for (uname, uexpr) in updates {
            if let Some((idx, (_, fty))) = layout
                .fields
                .iter()
                .enumerate()
                .find(|(_, (n, _))| n == uname)
            {
                let prev = fctx.expected_ty.replace(fty.clone());
                let uv = self.emit_expr(uexpr, fctx);
                fctx.expected_ty = prev;
                if self.is_droppable(fty) {
                    self.mark_expr_escaped(uexpr, fctx);
                }
                let cv = self.coerce_val(uv, fty);
                let lidx = layout.llvm_field_idx(idx);
                let gep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {gep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {lidx}",
                    out.reg
                )
                .unwrap();
                self.store_into_ptr(&gep, &cv);
            }
        }
        out
    }

    pub(crate) fn emit_map_lit(&mut self, entries: &[(Expr, Expr)], fctx: &mut FnEmitCtx) -> Val {
        if !self.generic_structs.contains_key("Map") {
            self.errors.push(
                Diagnostic::new(
                    "map literal requires `Map[K, V]` to be in scope",
                    Span::default(),
                )
                .with_code("G0008")
                .with_help("add `import std.col.map` at the top of this file"),
            );
            return Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            };
        }
        let exp_kv: Option<(CgTy, CgTy)> = match &fctx.expected_ty {
            Some(CgTy::Struct(mangled)) => self
                .struct_generics_origin
                .get(mangled)
                .and_then(|(base, subst)| {
                    if base == "Map" {
                        Some((
                            subst.get("K").cloned().unwrap_or(CgTy::DmString),
                            subst.get("V").cloned().unwrap_or(CgTy::I64),
                        ))
                    } else {
                        None
                    }
                }),
            _ => None,
        };
        let mut eval_pairs: Vec<(Val, Val)> = Vec::with_capacity(entries.len());
        for (ke, ve) in entries {
            let prev = fctx.expected_ty.take();
            if let Some((ref kt, _)) = exp_kv {
                fctx.expected_ty = Some(kt.clone());
            }
            let kv = self.emit_expr(ke, fctx);
            if let Some((_, ref vt)) = exp_kv {
                fctx.expected_ty = Some(vt.clone());
            } else {
                fctx.expected_ty = None;
            }
            let vv = self.emit_expr(ve, fctx);
            fctx.expected_ty = prev;
            if self.is_droppable(&kv.ty) {
                self.mark_expr_escaped(ke, fctx);
            }
            if self.is_droppable(&vv.ty) {
                self.mark_expr_escaped(ve, fctx);
            }
            eval_pairs.push((kv, vv));
        }
        let (k_ty, v_ty) = if let Some((kt, vt)) = exp_kv {
            (kt, vt)
        } else if let Some((k0, v0)) = eval_pairs.first() {
            (k0.ty.clone(), v0.ty.clone())
        } else {
            (CgTy::DmString, CgTy::I64)
        };
        let mangled = self.instantiate_struct("Map", &[k_ty, v_ty]);
        let map_val = if let Some(wc_meta) = self.ensure_generic_method(&mangled, "with_capacity") {
            let cap = Val {
                reg: entries.len().max(8).to_string(),
                ty: CgTy::I64,
            };
            self.emit_direct_call_with_vals(&wc_meta, Some("null"), vec![cap], fctx)
        } else if let Some(new_meta) = self.ensure_generic_method(&mangled, "new") {
            self.emit_direct_call_with_vals(&new_meta, Some("null"), Vec::new(), fctx)
        } else {
            self.zero_val(&CgTy::Struct(mangled.clone()))
        };
        if let Some(set_meta) = self.ensure_generic_method(&mangled, "set!") {
            for (kv, vv) in eval_pairs {
                let _ = self.emit_direct_call_with_vals(
                    &set_meta,
                    Some(&map_val.reg),
                    vec![kv, vv],
                    fctx,
                );
            }
        }
        map_val
    }

    #[allow(clippy::only_used_in_recursion)]
    pub(crate) fn infer_expr_cgty(
        &mut self,
        expr: &Expr,
        env: &HashMap<String, CgTy>,
        subst: &HashMap<String, CgTy>,
        owner: Option<&str>,
    ) -> Option<CgTy> {
        match &expr.kind {
            ExprKind::IntLit(raw) => Some(if raw.ends_with("_u8") {
                CgTy::U8
            } else if raw.ends_with("_u16") {
                CgTy::U16
            } else if raw.ends_with("_u32") {
                CgTy::U32
            } else if raw.ends_with("_u64") {
                CgTy::U64
            } else if raw.ends_with("_i8") {
                CgTy::I8
            } else if raw.ends_with("_i16") {
                CgTy::I16
            } else if raw.ends_with("_i32") {
                CgTy::I32
            } else {
                CgTy::I64
            }),
            ExprKind::FloatLit(raw) => Some(if raw.ends_with("_f32") {
                CgTy::F32
            } else {
                CgTy::F64
            }),
            ExprKind::CharLit(_) => Some(CgTy::Char),
            ExprKind::BoolLit(_) => Some(CgTy::I1),
            ExprKind::StringLit(_) | ExprKind::InterpolatedString(_) => Some(CgTy::DmString),
            ExprKind::Ident(n) => env.get(n).cloned().or_else(|| {
                if let Some((cty_ast, _)) = self.const_decls.get(n).cloned() {
                    Some(self.lower_type(&cty_ast, &HashMap::new()))
                } else if self.consts.contains_key(n) {
                    Some(CgTy::I64)
                } else {
                    None
                }
            }),
            ExprKind::FieldRef(field) => owner.and_then(|sname| {
                self.structs
                    .get(sname)
                    .and_then(|layout| layout.fields.iter().find(|(n, _)| n == field))
                    .map(|(_, fty)| fty.clone())
            }),
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Not => Some(CgTy::I1),
                _ => self.infer_expr_cgty(inner, env, subst, owner),
            },
            ExprKind::Binary { op, left, right } => match op {
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge => {
                    if let Some(CgTy::SimdVec(_, n)) = self.infer_expr_cgty(left, env, subst, owner)
                    {
                        Some(CgTy::SimdVec(Box::new(CgTy::I1), n))
                    } else {
                        Some(CgTy::I1)
                    }
                }
                BinOp::And
                | BinOp::Or
                | BinOp::Implies
                | BinOp::In => Some(CgTy::I1),
                _ => {
                    let lt = self.infer_expr_cgty(left, env, subst, owner);
                    let rt = self.infer_expr_cgty(right, env, subst, owner);
                    match (lt, rt) {
                        (Some(CgTy::DmString | CgTy::DmStr), _) if *op == BinOp::Add => {
                            Some(CgTy::DmString)
                        }
                        (Some(CgTy::F64), _) | (_, Some(CgTy::F64)) => Some(CgTy::F64),
                        (Some(t), _) => Some(t),
                        (None, r) => r,
                    }
                }
            },
            ExprKind::Forall { .. } => Some(CgTy::I1),
            ExprKind::Tuple(es) => {
                let mut ts = Vec::with_capacity(es.len());
                for e in es {
                    ts.push(self.infer_expr_cgty(e, env, subst, owner)?);
                }
                Some(CgTy::Tuple(ts))
            }
            ExprKind::ArrayLit(es) => {
                let et = es
                    .first()
                    .and_then(|e| self.infer_expr_cgty(e, env, subst, owner))
                    .unwrap_or(CgTy::I64);
                Some(CgTy::DmArray(Box::new(et)))
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if let Some(target_mod) = self.resolve_module_expr(base, None) {
                    if let Some((cty_ast, _)) = self
                        .module_const_decls
                        .get(&(target_mod.clone(), field.clone()))
                        .cloned()
                    {
                        return Some(self.lower_type(&cty_ast, &HashMap::new()));
                    }
                    if let Some(m) = self
                        .module_fn_metas
                        .get(&(target_mod, field.clone()))
                    {
                        return Some(m.ret.clone());
                    }
                }
                if let Some(tname) = self.resolve_type_expr_ident(base, None) {
                    if !env.contains_key(&tname) {
                        if let Some(sv) = Self::simd_vec_alias_cgty(&tname) {
                            return Some(sv);
                        }
                        if let Some(m) = self.method_metas.get(&(tname.clone(), field.clone())) {
                            return Some(m.ret.clone());
                        }
                        if field == "new" && self.structs.contains_key(&tname) {
                            return Some(CgTy::Struct(tname));
                        }
                    }
                }
                let bt = self.infer_expr_cgty(base, env, subst, owner)?;
                match (&bt, field.as_str()) {
                    (CgTy::SimdVec(elem, n), _) => match field.as_str() {
                        "len" | "lanes" | "bitmask" => Some(CgTy::U64),
                        "sum" | "hsum" | "dot" | "get" => Some(elem.as_ref().clone()),
                        "dot_i8x16" => Some(CgTy::I32),
                        "min" | "max" | "fma" | "shuffle" | "sat_add" | "sat_sub" => {
                            Some(CgTy::SimdVec(elem.clone(), *n))
                        }
                        "store" | "store_aligned" | "stream_store" => Some(CgTy::Void),
                        "to_array" => Some(CgTy::FixedArray(elem.clone(), *n)),
                        _ => None,
                    },
                    (_, "to_s" | "to_string") => Some(CgTy::DmString),
                    (_, "to_f64" | "to_float") => Some(CgTy::F64),
                    (_, "to_i64" | "to_int") => Some(CgTy::I64),
                    (_, "to_u64") => Some(CgTy::U64),
                    (_, "size" | "len") => Some(CgTy::U64),
                    (_, "empty?" | "some?" | "none?" | "ok?" | "err?") => Some(CgTy::I1),
                    (CgTy::Struct(sname), _) => {
                        if let Some(m) = self.method_metas.get(&(sname.clone(), field.clone())) {
                            return Some(m.ret.clone());
                        }
                        if let Some(layout) = self.structs.get(sname) {
                            if let Some((_, fty)) = layout.fields.iter().find(|(n, _)| n == field) {
                                return Some(fty.clone());
                            }
                        }
                        None
                    }
                    _ => {
                        if let Some(prim) = Self::cgty_builtin_name(&bt) {
                            if let Some(m) = self.method_metas.get(&(prim.to_string(), field.clone())) {
                                return Some(m.ret.clone());
                            }
                        }
                        None
                    }
                }
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::Ident(n) = &callee.kind {
                    if n == "Some" {
                        let inner = args
                            .first()
                            .and_then(|a| self.infer_expr_cgty(&a.value, env, subst, owner))
                            .unwrap_or(CgTy::I64);
                        return Some(CgTy::Option(Box::new(inner)));
                    }
                    if self.structs.contains_key(n) {
                        return Some(CgTy::Struct(n.clone()));
                    }
                    if let Some(m) = self.fn_metas.get(n) {
                        return Some(m.ret.clone());
                    }
                }
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if let Some(bname) = self.resolve_type_expr_ident(base, None) {
                        if !env.contains_key(&bname) {
                            if let Some(m) = self.method_metas.get(&(bname.clone(), field.clone()))
                            {
                                return Some(m.ret.clone());
                            }
                            if field == "new" && self.structs.contains_key(&bname) {
                                return Some(CgTy::Struct(bname));
                            }
                        }
                    }
                    return self.infer_expr_cgty(callee, env, subst, owner);
                }
                None
            }
            ExprKind::If {
                then_branch,
                else_branch,
                ..
            } => then_branch
                .last()
                .and_then(|s| match &s.kind {
                    StmtKind::Expr(e) => self.infer_expr_cgty(e, env, subst, owner),
                    _ => None,
                })
                .or_else(|| {
                    else_branch.as_ref().and_then(|eb| {
                        eb.last().and_then(|s| match &s.kind {
                            StmtKind::Expr(e) => self.infer_expr_cgty(e, env, subst, owner),
                            _ => None,
                        })
                    })
                }),
            _ => None,
        }
    }

    pub(crate) fn infer_block_ret_ty(
        &mut self,
        blk: &Block,
        param_tys: &[CgTy],
        fctx: &FnEmitCtx,
    ) -> Option<CgTy> {
        let mut env: HashMap<String, CgTy> = fctx
            .locals
            .iter()
            .map(|(k, v)| (k.clone(), v.ty.clone()))
            .collect();
        if param_tys.len() == 1 && blk.params.len() > 1 {
            if let CgTy::Tuple(elems) = &param_tys[0] {
                for (p, t) in blk.params.iter().zip(elems.iter()) {
                    env.insert(p.clone(), t.clone());
                }
            }
        } else {
            for (p, t) in blk.params.iter().zip(param_tys.iter()) {
                env.insert(p.clone(), t.clone());
            }
        }
        // Simple local binding scan for multi-statement blocks
        for s in &blk.body {
            match &s.kind {
                StmtKind::TypedLet { name, ty, .. } => {
                    let cty = self.lower_type(ty, &fctx.subst);
                    env.insert(name.clone(), cty);
                }
                StmtKind::Assign {
                    target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
                    value,
                    ..
                } => {
                    if let Some(t) =
                        self.infer_expr_cgty(value, &env, &fctx.subst, fctx.owner.as_deref())
                    {
                        env.insert(n.clone(), t);
                    }
                }
                _ => {}
            }
        }
        blk.body.last().and_then(|s| match &s.kind {
            StmtKind::Expr(e) => {
                self.infer_expr_cgty(e, &env, &fctx.subst, fctx.owner.as_deref())
            }
            _ => None,
        })
    }

}
