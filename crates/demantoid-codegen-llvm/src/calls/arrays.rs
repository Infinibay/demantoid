use std::collections::HashMap;
use std::fmt::Write as _;

use demantoid_ast::*;

use crate::*;

impl LlvmCodegen {
    /// Returns true when `expr` directly constructs a fresh `DmArray` into a newly
    /// allocated `alloca %DmArray` (via `Array[T].with_capacity(...)`, `Array[T].new`,
    /// or an array literal `[...]`), so a brand-new local binding can reuse that `alloca`
    /// directly without an intermediate `llvm.memcpy` (which preserves `@llvm.assume`
    /// facts on `len`/`cap`).
    pub(crate) fn is_fresh_array_ctor(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::ArrayLit(_) => true,
            ExprKind::FieldAccess { base, field, .. }
                if matches!(field.as_str(), "new" | "with_capacity" | "filled") =>
            {
                Self::is_array_type_expr(base)
            }
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::FieldAccess { base, field, .. }
                    if matches!(field.as_str(), "new" | "with_capacity" | "filled") =>
                {
                    Self::is_array_type_expr(base)
                }
                _ => false,
            },
            _ => false,
        }
    }

    pub(crate) fn is_array_type_expr(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Ident(n) => n == "Array",
            ExprKind::Call { callee, .. } => matches!(&callee.kind, ExprKind::Ident(n) if n == "Array"),
            _ => false,
        }
    }

    pub(crate) fn can_direct_gep_array_elem(elem_ty: &CgTy) -> bool {
        elem_ty.is_int()
            || elem_ty.is_float()
            || matches!(
                elem_ty,
                CgTy::RawPtr
                    | CgTy::DmString
                    | CgTy::DmStr
                    | CgTy::DmBytes
                    | CgTy::Struct(_)
                    | CgTy::Enum(_)
                    | CgTy::PayloadEnum(_)
            )
    }

    pub(crate) fn can_direct_gep_array_elem_checked(&self, elem_ty: &CgTy) -> bool {
        if !Self::can_direct_gep_array_elem(elem_ty) {
            return false;
        }
        if let CgTy::Struct(sname) = elem_ty {
            return self.structs.contains_key(sname);
        }
        if let CgTy::PayloadEnum(ename) = elem_ty {
            return self.payload_enums.get(ename).is_some_and(|e| {
                e.total_size == e.unit_count * e.unit_bytes && e.total_align == e.llvm_align
            });
        }
        true
    }

    pub(crate) fn emit_str_checked_byte_at(&mut self, sv_ptr: &str, iv_reg: &str) -> Val {
        let sz = self.opts.target.size_ty();
        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
        let len_range = self.nonneg_size_range_md();
        let scalar_tbaa = self.tbaa_scalar_md();
        let likely_md = self.likely_branch_md();
        let len_gep = self.fresh_tmp();
        let len_val = self.fresh_tmp();
        let in_bounds = self.fresh_tmp();
        let ok_lbl = self.fresh_lbl("str_ok");
        let oob_lbl = self.fresh_lbl("str_oob");
        writeln!(
            self.body_ir,
            "  {len_gep} = getelementptr inbounds nuw %DmStr, ptr {sv_ptr}, i32 0, i32 1"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {len_val} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {in_bounds} = icmp ult {sz} {iv_reg}, {len_val}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {in_bounds}, label %{ok_lbl}, label %{oob_lbl}, !prof !{likely_md}"
        )
        .unwrap();
        writeln!(self.body_ir, "{oob_lbl}:").unwrap();
        self.emit_oob_abort_call(iv_reg, &len_val, "index");
        writeln!(self.body_ir, "  unreachable").unwrap();
        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
        let data_ptr = self.fresh_tmp();
        let bptr = self.fresh_tmp();
        let bval = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {data_ptr} = load ptr, ptr {sv_ptr}, !tbaa !{hdr_tbaa}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {bptr} = getelementptr inbounds nuw i8, ptr {data_ptr}, {sz} {iv_reg}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {bval} = load i8, ptr {bptr}, !tbaa !{scalar_tbaa}"
        )
        .unwrap();
        Val {
            reg: bval,
            ty: CgTy::U8,
        }
    }

    pub(crate) fn cgty_possible_one_bits(ty: &CgTy, bits: u32) -> u128 {
        let width_mask = if bits >= 128 {
            u128::MAX
        } else {
            (1u128 << bits) - 1
        };
        match ty {
            CgTy::I1 => 1 & width_mask,
            CgTy::U8 => 0xFF & width_mask,
            CgTy::U16 => 0xFFFF & width_mask,
            CgTy::U32 => 0xFFFF_FFFF & width_mask,
            CgTy::U64 => (u64::MAX as u128) & width_mask,
            _ => width_mask,
        }
    }

    pub(crate) fn expr_possible_one_bits(&self, expr: &Expr, bits: u32, fctx: &FnEmitCtx) -> u128 {
        let width_mask = if bits >= 128 {
            u128::MAX
        } else {
            (1u128 << bits) - 1
        };
        match &expr.kind {
            ExprKind::IntLit(raw) => {
                parse_int_literal_u128(raw).map(|v| v & width_mask).unwrap_or(width_mask)
            }
            ExprKind::CharLit(c) => (*c as u128) & width_mask,
            ExprKind::BoolLit(_) => 1 & width_mask,
            ExprKind::Ident(name) => fctx
                .locals
                .get(name)
                .map(|s| Self::cgty_possible_one_bits(&s.ty, bits))
                .unwrap_or(width_mask),
            ExprKind::Index { base, .. } => match self.infer_lvalue_cgty(base, fctx) {
                Some(CgTy::DmArray(elem) | CgTy::FixedArray(elem, _)) => {
                    Self::cgty_possible_one_bits(&elem, bits)
                }
                Some(CgTy::DmStr | CgTy::DmBytes | CgTy::DmString) => 0xFF & width_mask,
                _ => width_mask,
            },
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => match field.as_str() {
                "to_u8" => self.expr_possible_one_bits(base, bits, fctx) & 0xFF & width_mask,
                "to_u16" => self.expr_possible_one_bits(base, bits, fctx) & 0xFFFF & width_mask,
                "to_u32" => {
                    self.expr_possible_one_bits(base, bits, fctx) & 0xFFFF_FFFF & width_mask
                }
                "to_u64" | "to_i64" | "to_i32" | "to_usize" | "to_isize" => {
                    self.expr_possible_one_bits(base, bits, fctx)
                }
                _ => width_mask,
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
                    match field.as_str() {
                        "to_u8" => {
                            self.expr_possible_one_bits(base, bits, fctx) & 0xFF & width_mask
                        }
                        "to_u16" => {
                            self.expr_possible_one_bits(base, bits, fctx) & 0xFFFF & width_mask
                        }
                        "to_u32" => {
                            self.expr_possible_one_bits(base, bits, fctx)
                                & 0xFFFF_FFFF
                                & width_mask
                        }
                        "to_u64" | "to_i64" | "to_i32" | "to_usize" | "to_isize" => {
                            self.expr_possible_one_bits(base, bits, fctx)
                        }
                        _ => width_mask,
                    }
                } else {
                    width_mask
                }
            }
            ExprKind::Binary {
                op: BinOp::BitAnd,
                left,
                right,
            } => {
                self.expr_possible_one_bits(left, bits, fctx)
                    & self.expr_possible_one_bits(right, bits, fctx)
            }
            ExprKind::Binary {
                op: BinOp::BitOr | BinOp::BitXor,
                left,
                right,
            } => {
                self.expr_possible_one_bits(left, bits, fctx)
                    | self.expr_possible_one_bits(right, bits, fctx)
            }
            ExprKind::Binary {
                op: BinOp::Shl,
                left,
                right,
            } => {
                if let ExprKind::IntLit(raw) = &right.kind {
                    if let Some(k) = parse_int_literal_u128(raw) {
                        if k < bits as u128 {
                            return (self.expr_possible_one_bits(left, bits, fctx) << k)
                                & width_mask;
                        }
                    }
                }
                width_mask
            }
            ExprKind::Binary {
                op: BinOp::Shr,
                left,
                right,
            } => {
                if let ExprKind::IntLit(raw) = &right.kind {
                    if let Some(k) = parse_int_literal_u128(raw) {
                        if k < bits as u128 {
                            let lmask = self.expr_possible_one_bits(left, bits, fctx);
                            let sign_bit = 1u128 << (bits - 1);
                            if (lmask & sign_bit) == 0 {
                                return lmask >> k;
                            }
                        }
                    }
                }
                width_mask
            }
            _ => width_mask,
        }
    }

    pub(crate) fn extract_array_base_offset(expr: &Expr) -> Option<(&str, &str, u64)> {
        let ExprKind::Index { base, index } = &expr.kind else {
            return None;
        };
        let ExprKind::Ident(arr_name) = &base.kind else {
            return None;
        };
        match &index.kind {
            ExprKind::Ident(base_var) => Some((arr_name.as_str(), base_var.as_str(), 0)),
            ExprKind::Binary {
                op: BinOp::Add,
                left,
                right,
            } => match (&left.kind, &right.kind) {
                (ExprKind::Ident(base_var), ExprKind::IntLit(raw))
                | (ExprKind::IntLit(raw), ExprKind::Ident(base_var)) => {
                    let k = parse_int_literal(raw)?;
                    if (0..=1024).contains(&k) {
                        Some((arr_name.as_str(), base_var.as_str(), k as u64))
                    } else {
                        None
                    }
                }
                _ => None,
            },
            _ => None,
        }
    }

    pub(crate) fn collect_straight_line_array_offsets<'a>(
        expr: &'a Expr,
        out: &mut HashMap<(&'a str, &'a str), (usize, u64)>,
    ) -> bool {
        match &expr.kind {
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::Ident(_) => true,
            ExprKind::Unary {
                op: UnaryOp::Neg | UnaryOp::Not,
                expr: inner,
            } => Self::collect_straight_line_array_offsets(inner, out),
            ExprKind::Binary { op, left, right }
                if !matches!(
                    op,
                    BinOp::And | BinOp::Or | BinOp::Implies | BinOp::Coalesce | BinOp::In
                ) =>
            {
                Self::collect_straight_line_array_offsets(left, out)
                    && Self::collect_straight_line_array_offsets(right, out)
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } if matches!(
                field.as_str(),
                "to_u8"
                    | "to_u16"
                    | "to_u32"
                    | "to_u64"
                    | "to_i8"
                    | "to_i16"
                    | "to_i32"
                    | "to_i64"
                    | "to_usize"
                    | "to_isize"
            ) =>
            {
                Self::collect_straight_line_array_offsets(base, out)
            }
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
                    if matches!(
                        field.as_str(),
                        "to_u8"
                            | "to_u16"
                            | "to_u32"
                            | "to_u64"
                            | "to_i8"
                            | "to_i16"
                            | "to_i32"
                            | "to_i64"
                            | "to_usize"
                            | "to_isize"
                    ) {
                        Self::collect_straight_line_array_offsets(base, out)
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            ExprKind::Index { base, index } => {
                if let Some((arr, bvar, off)) = Self::extract_array_base_offset(expr) {
                    let entry = out.entry((arr, bvar)).or_insert((0, 0));
                    entry.0 += 1;
                    if off > entry.1 {
                        entry.1 = off;
                    }
                    true
                } else {
                    Self::collect_straight_line_array_offsets(base, out)
                        && Self::collect_straight_line_array_offsets(index, out)
                }
            }
            _ => false,
        }
    }

    pub(crate) fn try_precheck_coalesced_array_bounds(
        &mut self,
        expr: &Expr,
        fctx: &mut FnEmitCtx,
    ) -> bool {
        if !fctx.coalesced_array_bounds.is_empty() {
            return false;
        }
        let mut counts: HashMap<(&str, &str), (usize, u64)> = HashMap::new();
        if !Self::collect_straight_line_array_offsets(expr, &mut counts) {
            return false;
        }
        let mut candidates: Vec<(String, String, u64)> = counts
            .into_iter()
            .filter_map(|((arr, bvar), (cnt, max_k))| {
                if cnt >= 2 && max_k > 0 {
                    Some((arr.to_string(), bvar.to_string(), max_k))
                } else {
                    None
                }
            })
            .collect();
        if candidates.is_empty() {
            return false;
        }
        candidates.sort();
        let sz = self.opts.target.size_ty();
        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
        let len_range = self.nonneg_size_range_md();
        let likely_md = self.likely_branch_md();
        let mut inserted = false;
        for (arr_name, base_var, max_k) in candidates {
            if fctx.unchecked_arrays.contains_key(&arr_name) {
                continue;
            }
            let Some(arr_slot) = fctx.locals.get(&arr_name).cloned() else {
                continue;
            };
            let CgTy::DmArray(elem) = arr_slot.ty else {
                continue;
            };
            if !self.can_direct_gep_array_elem_checked(&elem) {
                continue;
            }
            let Some(base_slot) = fctx.locals.get(&base_var).cloned() else {
                continue;
            };
            if !matches!(
                base_slot.ty,
                CgTy::I64 | CgTy::U64 | CgTy::I32 | CgTy::U32
            ) {
                continue;
            }
            let base_val = self.load_slot(&base_slot);
            let base_sz = self.coerce_size(base_val);
            let len_gep = self.fresh_tmp();
            let len_val = self.fresh_tmp();
            let sum = self.fresh_tmp();
            let no_wrap = self.fresh_tmp();
            let in_bounds = self.fresh_tmp();
            let ok = self.fresh_tmp();
            let ok_lbl = self.fresh_lbl("arr_coal_ok");
            let oob_lbl = self.fresh_lbl("arr_coal_oob");
            writeln!(
                self.body_ir,
                "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {}, i32 0, i32 1",
                arr_slot.ptr
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  {len_val} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
            )
            .unwrap();
            writeln!(self.body_ir, "  {sum} = add {sz} {}, {max_k}", base_sz.reg).unwrap();
            writeln!(
                self.body_ir,
                "  {no_wrap} = icmp uge {sz} {sum}, {}",
                base_sz.reg
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  {in_bounds} = icmp ult {sz} {sum}, {len_val}"
            )
            .unwrap();
            writeln!(self.body_ir, "  {ok} = and i1 {no_wrap}, {in_bounds}").unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {ok}, label %{ok_lbl}, label %{oob_lbl}, !prof !{likely_md}"
            )
            .unwrap();
            writeln!(self.body_ir, "{oob_lbl}:").unwrap();
            self.emit_oob_abort_call(&sum, &len_val, &fctx.fn_name);
            writeln!(self.body_ir, "  unreachable").unwrap();
            writeln!(self.body_ir, "{ok_lbl}:").unwrap();
            let data_ptr = self.fresh_tmp();
            let base_elem_ptr = self.fresh_tmp();
            let elem_ll = elem.llvm_slot_name(self.opts.target);
            writeln!(
                self.body_ir,
                "  {data_ptr} = load ptr, ptr {}, !tbaa !{hdr_tbaa}",
                arr_slot.ptr
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  {base_elem_ptr} = getelementptr inbounds nuw {elem_ll}, ptr {data_ptr}, {sz} {}",
                base_sz.reg
            )
            .unwrap();
            fctx.coalesced_array_bounds.insert(
                (arr_name, base_var),
                CoalescedArrayBounds {
                    base_elem_ptr,
                    elem_ll,
                    max_k,
                },
            );
            inserted = true;
        }
        inserted
    }

    pub(crate) fn emit_array_checked_gep(&mut self, arr_ptr: &str, iv_reg: &str, elem: &CgTy) -> String {
        let sz = self.opts.target.size_ty();
        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
        let len_range = self.nonneg_size_range_md();
        let likely_md = self.likely_branch_md();
        let len_gep = self.fresh_tmp();
        let len_val = self.fresh_tmp();
        let in_bounds = self.fresh_tmp();
        let ok_lbl = self.fresh_lbl("arr_ok");
        let oob_lbl = self.fresh_lbl("arr_oob");
        writeln!(
            self.body_ir,
            "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {arr_ptr}, i32 0, i32 1"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {len_val} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {in_bounds} = icmp ult {sz} {iv_reg}, {len_val}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {in_bounds}, label %{ok_lbl}, label %{oob_lbl}, !prof !{likely_md}"
        )
        .unwrap();
        writeln!(self.body_ir, "{oob_lbl}:").unwrap();
        self.emit_oob_abort_call(iv_reg, &len_val, "index");
        writeln!(self.body_ir, "  unreachable").unwrap();
        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
        let data_ptr = self.fresh_tmp();
        let eptr = self.fresh_tmp();
        let elem_ll = elem.llvm_slot_name(self.opts.target);
        writeln!(
            self.body_ir,
            "  {data_ptr} = load ptr, ptr {arr_ptr}, !tbaa !{hdr_tbaa}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {eptr} = getelementptr inbounds nuw {elem_ll}, ptr {data_ptr}, {sz} {iv_reg}"
        )
        .unwrap();
        eptr
    }

    pub(crate) fn hoist_array_data_and_len(&mut self, arr_ptr: &str) -> (String, String) {
        let sz = self.opts.target.size_ty();
        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
        let len_range = self.nonneg_size_range_md();
        let data_gep = self.fresh_tmp();
        let data_ptr = self.fresh_tmp();
        let len_gep = self.fresh_tmp();
        let len_val = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {data_gep} = getelementptr inbounds nuw %DmArray, ptr {arr_ptr}, i32 0, i32 0"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {data_ptr} = load ptr, ptr {data_gep}, !tbaa !{hdr_tbaa}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {arr_ptr}, i32 0, i32 1"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {len_val} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
        )
        .unwrap();
        (data_ptr, len_val)
    }

    pub(crate) fn emit_array_sum(&mut self, arr_ptr: &str, elem_ty: &CgTy) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let acc_ty = if elem_ty.is_float() { CgTy::F64 } else { CgTy::I64 };
        let zero = self.zero_val(&acc_ty);
        let acc = self.alloc_and_init_slot(&zero);
        let idx = self.alloc_and_init_slot(&Val { reg: "0".to_string(), ty: CgTy::I64 });
        let cond_l = self.fresh_lbl("sum_c");
        let body_l = self.fresh_lbl("sum_b");
        let end_l = self.fresh_lbl("sum_e");
        let len64 = self.from_size_val(len);
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);
        let loop_md = self.alloc_loop_vectorize_md();
        if !loop_md.is_empty() {
            self.stats.vector_loops_annotated += 1;
        }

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
        let ev = self.load_slot(&LocalSlot { ptr: eptr, ty: elem_ty.clone() });
        let cur = self.load_slot(&acc);
        let sum = self.emit_binop(BinOp::Add, cur, ev);
        self.store_into_ptr(&acc.ptr, &sum);
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}{loop_md}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&acc)
    }

    pub(crate) fn emit_array_each(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        mode: &str,
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let idx = self.alloc_and_init_slot(&Val { reg: "0".to_string(), ty: CgTy::I64 });
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let cond_l = self.fresh_lbl("each_c");
        let body_l = self.fresh_lbl("each_b");
        let step_l = self.fresh_lbl("each_s");
        let end_l = self.fresh_lbl("each_e");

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

        let saved_p0 = blk.params.first().and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        let saved_p1 = blk.params.get(1).and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));

        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: eptr,
                    ty: elem_ty.clone(),
                },
            );
        }
        if mode == "each_with_index" {
            if let Some(p1) = blk.params.get(1) {
                fctx.locals.insert(p1.clone(), idx.clone());
            }
        }
        let drop_depth = fctx.drop_scopes.len();
        fctx.drop_scopes.push(Vec::new());
        fctx.loop_stack
            .push((end_l.clone(), drop_depth, step_l.clone(), drop_depth));
        for s in &blk.body {
            self.emit_stmt(s, fctx);
        }
        fctx.loop_stack.pop();
        let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();

        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some(p1) = blk.params.get(1) {
            fctx.locals.remove(p1);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        if let Some((p, s)) = saved_p1 {
            fctx.locals.insert(p, s);
        }

        if !fctx.terminated {
            self.emit_drop_scope_vars(&iter_drops);
            writeln!(self.body_ir, "  br label %{step_l}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{step_l}:").unwrap();
        let i2 = self.load_slot(&idx);
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i2.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        Val { reg: "0".to_string(), ty: CgTy::Void }
    }

    pub(crate) fn emit_array_map(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len.clone());
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        // Allocate %DmArray up front (LLVM struct layout is identical for all element types!),
        // emit the loop body into a staging buffer to capture the EXACT mapped element type `U`,
        // then initialize `out_arr` with `sizeof(U)` before the loop!
        let out_arr_reg = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {out_arr_reg} = alloca %DmArray").unwrap();

        let idx = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });
        let cond_l = self.fresh_lbl("map_c");
        let body_l = self.fresh_lbl("map_b");
        let end_l = self.fresh_lbl("map_e");

        let pre_loop_ir = std::mem::take(&mut self.body_ir);

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            i.reg, len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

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
        let saved_p0 = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: eptr,
                    ty: elem_ty.clone(),
                },
            );
        }
        let prev_exp = fctx.expected_ty.take();
        let mapped = self.emit_branch_stmts(&blk.body, fctx);
        fctx.expected_ty = prev_exp;
        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        let res_elem_ty = if matches!(mapped.ty, CgTy::Void) {
            elem_ty.clone()
        } else {
            mapped.ty.clone()
        };
        let mut out_data_ptr_opt: Option<String> = None;
        if !fctx.terminated {
            let mc = self.coerce_val(mapped, &res_elem_ty);
            if self.can_direct_gep_array_elem_checked(&res_elem_ty) {
                let out_data_ptr = self.fresh_tmp();
                let res_elem_ll = res_elem_ty.llvm_slot_name(self.opts.target);
                let dst_ep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {dst_ep} = getelementptr inbounds nuw {res_elem_ll}, ptr {out_data_ptr}, {sz} {}",
                    isz.reg
                )
                .unwrap();
                self.store_into_ptr(&dst_ep, &mc);
                out_data_ptr_opt = Some(out_data_ptr);
            } else {
                let ms = self.store_to_slot(&mc);
                writeln!(
                    self.body_ir,
                    "  call void @dm_array_push(ptr {out_arr_reg}, ptr {})",
                    ms.ptr
                )
                .unwrap();
            }
            let ni = self.fresh_tmp();
            writeln!(self.body_ir, "  {ni} = add nuw nsw i64 {}, 1", i.reg).unwrap();
            writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
            writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{end_l}:").unwrap();
        if out_data_ptr_opt.is_some() {
            let hdr_tbaa = self.tbaa_dm_array_hdr_md();
            let out_len_gep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {out_len_gep} = getelementptr inbounds nuw %DmArray, ptr {out_arr_reg}, i32 0, i32 1"
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  store {sz} {len}, ptr {out_len_gep}, !tbaa !{hdr_tbaa}"
            )
            .unwrap();
        }

        let loop_ir = std::mem::replace(&mut self.body_ir, pre_loop_ir);
        let esz = res_elem_ty
            .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
            .max(1);
        writeln!(
            self.body_ir,
            "  call void @dm_rt_array_with_capacity(ptr {out_arr_reg}, {sz} {esz}, {sz} {len})"
        )
        .unwrap();
        if let Some(out_data_ptr) = out_data_ptr_opt {
            let hdr_tbaa = self.tbaa_dm_array_hdr_md();
            writeln!(
                self.body_ir,
                "  {out_data_ptr} = load ptr, ptr {out_arr_reg}, !tbaa !{hdr_tbaa}"
            )
            .unwrap();
        }
        self.body_ir.push_str(&loop_ir);

        Val {
            reg: out_arr_reg,
            ty: CgTy::DmArray(Box::new(res_elem_ty)),
        }
    }

    pub(crate) fn emit_array_flat_map(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let out_arr_reg = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {out_arr_reg} = alloca %DmArray").unwrap();

        let idx = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });
        let cond_l = self.fresh_lbl("fmap_c");
        let body_l = self.fresh_lbl("fmap_b");
        let end_l = self.fresh_lbl("fmap_e");

        let pre_loop_ir = std::mem::take(&mut self.body_ir);

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            i.reg, len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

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
        let saved_p0 = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: eptr,
                    ty: elem_ty.clone(),
                },
            );
        }
        let prev_exp = fctx.expected_ty.take();
        let sub_arr = self.emit_branch_stmts(&blk.body, fctx);
        fctx.expected_ty = prev_exp;
        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        let res_elem_ty = match &sub_arr.ty {
            CgTy::DmArray(t) | CgTy::FixedArray(t, _) => (**t).clone(),
            _ => elem_ty.clone(),
        };
        if !fctx.terminated {
            self.emit_push_spread_into_array(&out_arr_reg, &res_elem_ty, &sub_arr);
            if self.is_droppable(&sub_arr.ty) {
                self.emit_drop_call(&sub_arr.reg, &sub_arr.ty);
            }

            let ni = self.fresh_tmp();
            writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
            writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
            writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{end_l}:").unwrap();

        let loop_ir = std::mem::replace(&mut self.body_ir, pre_loop_ir);
        let esz = res_elem_ty
            .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
            .max(1);
        writeln!(
            self.body_ir,
            "  call void @dm_rt_array_new(ptr {out_arr_reg}, {sz} {esz})"
        )
        .unwrap();
        self.body_ir.push_str(&loop_ir);

        Val {
            reg: out_arr_reg,
            ty: CgTy::DmArray(Box::new(res_elem_ty)),
        }
    }

    pub(crate) fn emit_array_filter(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        keep_when_true: bool,
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let out_arr = self.alloc_agg(&CgTy::DmArray(Box::new(elem_ty.clone())));
        let esz = elem_ty
            .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
            .max(1);
        writeln!(
            self.body_ir,
            "  call void @dm_rt_array_new(ptr {}, {sz} {esz})",
            out_arr.reg
        )
        .unwrap();

        let idx = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });
        let cond_l = self.fresh_lbl("sel_c");
        let body_l = self.fresh_lbl("sel_b");
        let keep_l = self.fresh_lbl("sel_k");
        let step_l = self.fresh_lbl("sel_s");
        let end_l = self.fresh_lbl("sel_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            i.reg, len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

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
        let saved_p0 = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: eptr.clone(),
                    ty: elem_ty.clone(),
                },
            );
        }
        let prev_exp = fctx.expected_ty.take();
        let cond_val = self.emit_branch_stmts(&blk.body, fctx);
        fctx.expected_ty = prev_exp;
        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        if !fctx.terminated {
            let ci1 = self.coerce_to_i1(&cond_val);
            if keep_when_true {
                writeln!(
                    self.body_ir,
                    "  br i1 {}, label %{keep_l}, label %{step_l}",
                    ci1.reg
                )
                .unwrap();
            } else {
                writeln!(
                    self.body_ir,
                    "  br i1 {}, label %{step_l}, label %{keep_l}",
                    ci1.reg
                )
                .unwrap();
            }
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{keep_l}:").unwrap();
        if matches!(elem_ty, CgTy::DmString) {
            let cloned = self.alloc_agg(&CgTy::DmString);
            self.emit_string_clone(&cloned.reg, &eptr);
            writeln!(
                self.body_ir,
                "  call void @dm_array_push(ptr {}, ptr {})",
                out_arr.reg, cloned.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  call void @dm_array_push(ptr {}, ptr {eptr})",
                out_arr.reg
            )
            .unwrap();
        }
        writeln!(self.body_ir, "  br label %{step_l}").unwrap();

        writeln!(self.body_ir, "{step_l}:").unwrap();
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        out_arr
    }

    pub(crate) fn emit_array_pred(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        op: &str,
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let acc_init = match op {
            "count" => Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            },
            "any?" => Val {
                reg: "false".to_string(),
                ty: CgTy::I1,
            },
            _ => Val {
                reg: "true".to_string(),
                ty: CgTy::I1,
            },
        };
        let acc = self.alloc_and_init_slot(&acc_init);
        let idx = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });

        let cond_l = self.fresh_lbl("pred_c");
        let body_l = self.fresh_lbl("pred_b");
        let step_l = self.fresh_lbl("pred_s");
        let end_l = self.fresh_lbl("pred_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            i.reg, len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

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
        let saved_p0 = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: eptr,
                    ty: elem_ty.clone(),
                },
            );
        }
        let prev_exp = fctx.expected_ty.take();
        let pval = self.emit_branch_stmts(&blk.body, fctx);
        fctx.expected_ty = prev_exp;
        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        if !fctx.terminated {
            let pi1 = self.coerce_to_i1(&pval);
            match op {
                "count" => {
                    let inc = self.fresh_tmp();
                    let cur = self.load_slot(&acc);
                    let nxt = self.fresh_tmp();
                    writeln!(self.body_ir, "  {inc} = zext i1 {} to i64", pi1.reg).unwrap();
                    writeln!(self.body_ir, "  {nxt} = add i64 {}, {inc}", cur.reg).unwrap();
                    writeln!(self.body_ir, "  store i64 {nxt}, ptr {}", acc.ptr).unwrap();
                    writeln!(self.body_ir, "  br label %{step_l}").unwrap();
                }
                "any?" => {
                    let hit_l = self.fresh_lbl("pred_any_hit");
                    writeln!(
                        self.body_ir,
                        "  br i1 {}, label %{hit_l}, label %{step_l}",
                        pi1.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{hit_l}:").unwrap();
                    writeln!(self.body_ir, "  store i1 true, ptr {}", acc.ptr).unwrap();
                    writeln!(self.body_ir, "  br label %{end_l}").unwrap();
                }
                "none?" => {
                    let hit_l = self.fresh_lbl("pred_none_hit");
                    writeln!(
                        self.body_ir,
                        "  br i1 {}, label %{hit_l}, label %{step_l}",
                        pi1.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{hit_l}:").unwrap();
                    writeln!(self.body_ir, "  store i1 false, ptr {}", acc.ptr).unwrap();
                    writeln!(self.body_ir, "  br label %{end_l}").unwrap();
                }
                _ => {
                    let fail_l = self.fresh_lbl("pred_all_fail");
                    writeln!(
                        self.body_ir,
                        "  br i1 {}, label %{step_l}, label %{fail_l}",
                        pi1.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{fail_l}:").unwrap();
                    writeln!(self.body_ir, "  store i1 false, ptr {}", acc.ptr).unwrap();
                    writeln!(self.body_ir, "  br label %{end_l}").unwrap();
                }
            }
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{step_l}:").unwrap();
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&acc)
    }

    pub(crate) fn emit_array_find(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let opt_ty = CgTy::Option(Box::new(elem_ty.clone()));
        let init_none = self.zero_val(&opt_ty);
        let res_slot = self.alloc_and_init_slot(&init_none);
        let idx = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });

        let cond_l = self.fresh_lbl("find_c");
        let body_l = self.fresh_lbl("find_b");
        let hit_l = self.fresh_lbl("find_h");
        let step_l = self.fresh_lbl("find_s");
        let end_l = self.fresh_lbl("find_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            i.reg, len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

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
        let saved_p0 = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: eptr.clone(),
                    ty: elem_ty.clone(),
                },
            );
        }
        let prev_exp = fctx.expected_ty.take();
        let pval = self.emit_branch_stmts(&blk.body, fctx);
        fctx.expected_ty = prev_exp;
        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        if !fctx.terminated {
            let pi1 = self.coerce_to_i1(&pval);
            writeln!(
                self.body_ir,
                "  br i1 {}, label %{hit_l}, label %{step_l}",
                pi1.reg
            )
            .unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{hit_l}:").unwrap();
        let found_val = if matches!(elem_ty, CgTy::DmString) {
            let cloned = self.alloc_agg(&CgTy::DmString);
            self.emit_string_clone(&cloned.reg, &eptr);
            cloned
        } else {
            self.load_slot(&LocalSlot {
                ptr: eptr,
                ty: elem_ty.clone(),
            })
        };
        let some_v = self.make_some(found_val);
        self.store_into_ptr(&res_slot.ptr, &some_v);
        writeln!(self.body_ir, "  br label %{end_l}").unwrap();

        writeln!(self.body_ir, "{step_l}:").unwrap();
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&res_slot)
    }

    pub(crate) fn emit_array_reduce(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        args: &[Arg],
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let (acc, start_idx) = if let Some(init_arg) = args.first() {
            let iv = self.emit_expr(&init_arg.value, fctx);
            if self.is_droppable(&iv.ty) {
                self.mark_expr_escaped(&init_arg.value, fctx);
            }
            (self.alloc_and_init_slot(&iv), "0".to_string())
        } else {
            let z = self.zero_val(elem_ty);
            let slot = self.alloc_and_init_slot(&z);
            let has_first = self.fresh_tmp();
            let init_l = self.fresh_lbl("red_init");
            let cont_l = self.fresh_lbl("red_cont");
            writeln!(self.body_ir, "  {has_first} = icmp sgt i64 {}, 0", len64.reg).unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {has_first}, label %{init_l}, label %{cont_l}"
            )
            .unwrap();
            writeln!(self.body_ir, "{init_l}:").unwrap();
            let p0 = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {p0} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} 0)"
            )
            .unwrap();
            let v0 = self.load_slot(&LocalSlot {
                ptr: p0,
                ty: elem_ty.clone(),
            });
            self.store_into_ptr(&slot.ptr, &v0);
            writeln!(self.body_ir, "  br label %{cont_l}").unwrap();
            writeln!(self.body_ir, "{cont_l}:").unwrap();
            (slot, "1".to_string())
        };

        let idx = self.alloc_and_init_slot(&Val {
            reg: start_idx,
            ty: CgTy::I64,
        });
        let cond_l = self.fresh_lbl("red_c");
        let body_l = self.fresh_lbl("red_b");
        let end_l = self.fresh_lbl("red_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            i.reg, len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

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
        let saved_p0 = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        let saved_p1 = blk
            .params
            .get(1)
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(p0.clone(), acc.clone());
        }
        if let Some(p1) = blk.params.get(1) {
            fctx.locals.insert(
                p1.clone(),
                LocalSlot {
                    ptr: eptr,
                    ty: elem_ty.clone(),
                },
            );
        }
        let prev_exp = fctx.expected_ty.replace(acc.ty.clone());
        let next_acc = self.emit_branch_stmts(&blk.body, fctx);
        fctx.expected_ty = prev_exp;
        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some(p1) = blk.params.get(1) {
            fctx.locals.remove(p1);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        if let Some((p, s)) = saved_p1 {
            fctx.locals.insert(p, s);
        }
        if !fctx.terminated {
            let coerced = self.coerce_val(next_acc, &acc.ty);
            if self.is_droppable(&acc.ty) && coerced.reg != acc.ptr {
                self.emit_drop_call(&acc.ptr, &acc.ty);
            }
            self.store_into_ptr(&acc.ptr, &coerced);

            let ni = self.fresh_tmp();
            writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
            writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
            writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&acc)
    }

    pub(crate) fn emit_array_take_drop(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        n_val: Val,
        is_take: bool,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let n64 = self.coerce_val(n_val, &CgTy::I64);
        // Clamp n to [0, len64]
        let neg_cmp = self.fresh_tmp();
        let n_pos = self.fresh_tmp();
        let hi_cmp = self.fresh_tmp();
        let n_clamped = self.fresh_tmp();
        writeln!(self.body_ir, "  {neg_cmp} = icmp slt i64 {}, 0", n64.reg).unwrap();
        writeln!(
            self.body_ir,
            "  {n_pos} = select i1 {neg_cmp}, i64 0, i64 {}",
            n64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {hi_cmp} = icmp sgt i64 {n_pos}, {}",
            len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {n_clamped} = select i1 {hi_cmp}, i64 {}, i64 {n_pos}",
            len64.reg
        )
        .unwrap();

        let (start_reg, end_reg) = if is_take {
            ("0".to_string(), n_clamped)
        } else {
            (n_clamped, len64.reg)
        };

        let out_arr = self.alloc_agg(&CgTy::DmArray(Box::new(elem_ty.clone())));
        let esz = elem_ty
            .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
            .max(1);
        writeln!(
            self.body_ir,
            "  call void @dm_rt_array_new(ptr {}, {sz} {esz})",
            out_arr.reg
        )
        .unwrap();

        let idx = self.alloc_and_init_slot(&Val {
            reg: start_reg,
            ty: CgTy::I64,
        });
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let cond_l = self.fresh_lbl("td_c");
        let body_l = self.fresh_lbl("td_b");
        let end_l = self.fresh_lbl("td_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {end_reg}",
            i.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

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
        if matches!(elem_ty, CgTy::DmString) {
            let cloned = self.alloc_agg(&CgTy::DmString);
            self.emit_string_clone(&cloned.reg, &eptr);
            writeln!(
                self.body_ir,
                "  call void @dm_array_push(ptr {}, ptr {})",
                out_arr.reg, cloned.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  call void @dm_array_push(ptr {}, ptr {eptr})",
                out_arr.reg
            )
            .unwrap();
        }
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        out_arr
    }

    pub(crate) fn emit_oob_abort_call(&mut self, idx_reg: &str, len_reg: &str, fn_name: &str) {
        let sz = self.opts.target.size_ty();
        if self.opts.debug_info {
            let (f_sym, _) = self.intern_cstring(fn_name);
            let idx_i64 = if sz == "i64" {
                idx_reg.to_string()
            } else {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = zext {sz} {idx_reg} to i64").unwrap();
                t
            };
            let len_i64 = if sz == "i64" {
                len_reg.to_string()
            } else {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = zext {sz} {len_reg} to i64").unwrap();
                t
            };
            writeln!(
                self.body_ir,
                "  call void @dm_rt_oob_abort_at(i64 {idx_i64}, i64 {len_i64}, ptr {f_sym}, i32 0)"
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  call void @dm_rt_array_oob_abort({sz} {idx_reg}, {sz} {len_reg})"
            )
            .unwrap();
        }
    }
}
