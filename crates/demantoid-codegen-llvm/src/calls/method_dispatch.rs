use std::fmt::Write as _;

use demantoid_ast::*;

use crate::*;

impl LlvmCodegen {
    pub(crate) fn emit_field_or_method(
        &mut self,
        bval: Val,
        field: &str,
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        // 0. Native test mock handles & unified RSpec expectations
        if let CgTy::MockHandle(info) = bval.ty.clone() {
            return self.emit_mock_handle_method(bval, *info, field, args, block, fctx);
        }
        if let CgTy::Expectation(inner) = bval.ty.clone() {
            return self.emit_expectation_method(bval, *inner, field, args, block, fctx);
        }

        // 1. Ruby `n.times do |i| ... end`
        if field == "times" && bval.ty.is_int() {
            if let Some(blk) = block {
                return self.emit_times_loop(bval, blk, fctx);
            }
        }

        // 1b. Native SIMD vector methods (`u8x16`, `f32x8`, `f64x4`, `Vec[T, N]`, `<N x i1>`)
        if let CgTy::SimdVec(elem, n) = bval.ty.clone() {
            return self.emit_simd_vec_method(bval, *elem, n, field, args, fctx);
        }

        // 2. Integer numeric conversions, bit-ops & widening/carrying arithmetic
        if bval.ty.is_int() {
            match field {
                "to_i8" => return self.coerce_val(bval, &CgTy::I8),
                "to_i16" => return self.coerce_val(bval, &CgTy::I16),
                "to_i32" => return self.coerce_val(bval, &CgTy::I32),
                "to_i64" | "to_int" => return self.coerce_val(bval, &CgTy::I64),
                "to_i64_exact" => return self.emit_exact_int_cast(bval, &CgTy::I64, fctx),
                "to_i128" => return self.coerce_val(bval, &CgTy::I128),
                "to_u8" => return self.coerce_val(bval, &CgTy::U8),
                "to_u16" => return self.coerce_val(bval, &CgTy::U16),
                "to_u32" => return self.coerce_val(bval, &CgTy::U32),
                "to_u64" | "to_size" => return self.coerce_val(bval, &CgTy::U64),
                "to_u64_exact" => return self.emit_exact_int_cast(bval, &CgTy::U64, fctx),
                "to_u128" => return self.coerce_val(bval, &CgTy::U128),
                "to_f16" => return self.coerce_val(bval, &CgTy::F16),
                "to_bf16" => return self.coerce_val(bval, &CgTy::BF16),
                "to_f8e4m3" | "to_f8" => return self.coerce_val(bval, &CgTy::F8E4M3),
                "to_f8e5m2" => return self.coerce_val(bval, &CgTy::F8E5M2),
                "to_f4" | "to_f4e2m1" => return self.coerce_val(bval, &CgTy::F4E2M1),
                "to_f32" => return self.coerce_val(bval, &CgTy::F32),
                "to_f64" => return self.coerce_val(bval, &CgTy::F64),
                "ones" => {
                    let uv = self.coerce_val(bval, &CgTy::U64);
                    return Val {
                        reg: uv.reg,
                        ty: CgTy::BitOnesIter,
                    };
                }
                "rotl" | "rotr" if !args.is_empty() => {
                    let n = self.emit_expr(&args[0].value, fctx);
                    let ty = bval.ty.clone();
                    return self.emit_int_rotate(bval, n, ty, field == "rotl");
                }
                "bit_reverse" => {
                    let ty = bval.ty.clone();
                    return self.emit_bit_reverse(bval, ty);
                }
                "bswap" => {
                    let bits = bval.ty.int_bits();
                    if matches!(bits, 16 | 32 | 64 | 128) {
                        let lt = bval.ty.llvm_name(self.opts.target);
                        let intr = format!("llvm.bswap.i{bits}");
                        self.declare_intrinsic(&format!("declare {lt} @{intr}({lt})"));
                        let t = self.fresh_tmp();
                        writeln!(self.body_ir, "  {t} = call {lt} @{intr}({lt} {})", bval.reg)
                            .unwrap();
                        self.stats.intrinsics_lowered += 1;
                        return Val {
                            reg: t,
                            ty: bval.ty,
                        };
                    }
                    return bval;
                }
                "popcount" | "clz" | "ctz" => {
                    let bits = bval.ty.int_bits();
                    let lt = bval.ty.llvm_name(self.opts.target);
                    let t = self.fresh_tmp();
                    match field {
                        "popcount" => {
                            let intr = format!("llvm.ctpop.i{bits}");
                            self.declare_intrinsic(&format!("declare {lt} @{intr}({lt})"));
                            writeln!(self.body_ir, "  {t} = call {lt} @{intr}({lt} {})", bval.reg)
                                .unwrap();
                        }
                        "clz" => {
                            let intr = format!("llvm.ctlz.i{bits}");
                            self.declare_intrinsic(&format!(
                                "declare {lt} @{intr}({lt}, i1 immarg)"
                            ));
                            writeln!(
                                self.body_ir,
                                "  {t} = call {lt} @{intr}({lt} {}, i1 false)",
                                bval.reg
                            )
                            .unwrap();
                        }
                        _ => {
                            let intr = format!("llvm.cttz.i{bits}");
                            self.declare_intrinsic(&format!(
                                "declare {lt} @{intr}({lt}, i1 immarg)"
                            ));
                            writeln!(
                                self.body_ir,
                                "  {t} = call {lt} @{intr}({lt} {}, i1 false)",
                                bval.reg
                            )
                            .unwrap();
                        }
                    }
                    self.stats.intrinsics_lowered += 1;
                    return self.coerce_val(Val { reg: t, ty: bval.ty }, &CgTy::U64);
                }
                "sat_add" | "sat_sub" | "saturating_add" | "saturating_sub" if !args.is_empty() => {
                    let ty = bval.ty.clone();
                    let prev_exp = fctx.expected_ty.take();
                    fctx.expected_ty = Some(ty.clone());
                    let rv_raw = self.emit_expr(&args[0].value, fctx);
                    fctx.expected_ty = prev_exp;
                    let rv = self.coerce_val(rv_raw, &ty);
                    let op = if matches!(field, "sat_add" | "saturating_add") {
                        BinOp::Add
                    } else {
                        BinOp::Sub
                    };
                    if let Some(sv) = self.try_emit_saturating_binop(op, &bval, &rv) {
                        return sv;
                    }
                }
                "wrapping_add" | "wrapping_sub" | "wrapping_mul" if !args.is_empty() => {
                    let ty = bval.ty.clone();
                    let prev_exp = fctx.expected_ty.take();
                    fctx.expected_ty = Some(ty.clone());
                    let rv_raw = self.emit_expr(&args[0].value, fctx);
                    fctx.expected_ty = prev_exp;
                    let rv = self.coerce_val(rv_raw, &ty);
                    let lt = ty.llvm_name(self.opts.target);
                    let op = match field {
                        "wrapping_add" => "add",
                        "wrapping_sub" => "sub",
                        _ => "mul",
                    };
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = {op} {lt} {}, {}", bval.reg, rv.reg).unwrap();
                    return Val { reg: t, ty };
                }
                "wrapping_neg" => {
                    let ty = bval.ty.clone();
                    let lt = ty.llvm_name(self.opts.target);
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = sub {lt} 0, {}", bval.reg).unwrap();
                    return Val { reg: t, ty };
                }
                "checked_add" | "checked_sub" | "checked_mul" | "checked_div"
                    if !args.is_empty() =>
                {
                    let ty = bval.ty.clone();
                    let prev_exp = fctx.expected_ty.take();
                    fctx.expected_ty = Some(ty.clone());
                    let rv_raw = self.emit_expr(&args[0].value, fctx);
                    fctx.expected_ty = prev_exp;
                    let rv = self.coerce_val(rv_raw, &ty);
                    let bits = ty.int_bits();
                    let lt = ty.llvm_name(self.opts.target);
                    let opt_ty = CgTy::Option(Box::new(ty.clone()));
                    let opt_ll = opt_ty.llvm_name(self.opts.target);
                    let out = self.zero_val(&opt_ty);
                    if field == "checked_div" {
                        let ok_lbl = self.fresh_lbl("cdiv_ok");
                        let done_lbl = self.fresh_lbl("cdiv_done");
                        let is_zero = self.fresh_tmp();
                        writeln!(self.body_ir, "  {is_zero} = icmp eq {lt} {}, 0", rv.reg)
                            .unwrap();
                        let bad = if ty.is_unsigned() {
                            is_zero
                        } else {
                            let min_str = match bits {
                                8 => i8::MIN.to_string(),
                                16 => i16::MIN.to_string(),
                                32 => i32::MIN.to_string(),
                                128 => i128::MIN.to_string(),
                                _ => i64::MIN.to_string(),
                            };
                            let is_min = self.fresh_tmp();
                            let is_neg1 = self.fresh_tmp();
                            let is_ovf = self.fresh_tmp();
                            let is_bad = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {is_min} = icmp eq {lt} {}, {min_str}",
                                bval.reg
                            )
                            .unwrap();
                            writeln!(self.body_ir, "  {is_neg1} = icmp eq {lt} {}, -1", rv.reg)
                                .unwrap();
                            writeln!(self.body_ir, "  {is_ovf} = and i1 {is_min}, {is_neg1}")
                                .unwrap();
                            writeln!(self.body_ir, "  {is_bad} = or i1 {is_zero}, {is_ovf}")
                                .unwrap();
                            is_bad
                        };
                        writeln!(
                            self.body_ir,
                            "  br i1 {bad}, label %{done_lbl}, label %{ok_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                        let div_op = if ty.is_unsigned() { "udiv" } else { "sdiv" };
                        let q = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {q} = {div_op} {lt} {}, {}",
                            bval.reg, rv.reg
                        )
                        .unwrap();
                        let tgep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {tgep} = getelementptr inbounds {opt_ll}, ptr {}, i32 0, i32 0",
                            out.reg
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  store i8 1, ptr {tgep}").unwrap();
                        let vgep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {vgep} = getelementptr inbounds {opt_ll}, ptr {}, i32 0, i32 1",
                            out.reg
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  store {lt} {q}, ptr {vgep}").unwrap();
                        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                        writeln!(self.body_ir, "{done_lbl}:").unwrap();
                        return out;
                    } else {
                        let prefix = if ty.is_unsigned() { "u" } else { "s" };
                        let op_name = match field {
                            "checked_add" => "add",
                            "checked_sub" => "sub",
                            _ => "mul",
                        };
                        let intr = format!("llvm.{prefix}{op_name}.with.overflow.i{bits}");
                        self.declare_intrinsic(&format!(
                            "declare {{ {lt}, i1 }} @{intr}({lt}, {lt})"
                        ));
                        let pair = self.fresh_tmp();
                        let val_r = self.fresh_tmp();
                        let ovf_r = self.fresh_tmp();
                        let ok_r = self.fresh_tmp();
                        let tag_r = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {pair} = call {{ {lt}, i1 }} @{intr}({lt} {}, {lt} {})",
                            bval.reg, rv.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {val_r} = extractvalue {{ {lt}, i1 }} {pair}, 0"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {ovf_r} = extractvalue {{ {lt}, i1 }} {pair}, 1"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  {ok_r} = xor i1 {ovf_r}, true").unwrap();
                        writeln!(self.body_ir, "  {tag_r} = zext i1 {ok_r} to i8").unwrap();
                        let tgep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {tgep} = getelementptr inbounds {opt_ll}, ptr {}, i32 0, i32 0",
                            out.reg
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  store i8 {tag_r}, ptr {tgep}").unwrap();
                        let vgep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {vgep} = getelementptr inbounds {opt_ll}, ptr {}, i32 0, i32 1",
                            out.reg
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  store {lt} {val_r}, ptr {vgep}").unwrap();
                        self.stats.intrinsics_lowered += 1;
                        return out;
                    }
                }
                "pext" | "pdep" if !args.is_empty() => {
                    let mv = self.emit_expr(&args[0].value, fctx);
                    let ty = bval.ty.clone();
                    return self.emit_bmi2_pext_pdep(bval, mv, ty, field == "pext", fctx);
                }
                "clmul" if !args.is_empty() => {
                    let rv = self.emit_expr(&args[0].value, fctx);
                    return self.emit_clmul64(bval, rv, fctx);
                }
                "widening_mul" if !args.is_empty() => {
                    // `(lo, hi) = a.widening_mul(b)` -> single MULQ/MULX on x86_64, MUL+UMULH on ARM64!
                    let bv = self.emit_expr(&args[0].value, fctx);
                    let a64 = self.coerce_val(bval, &CgTy::U64);
                    let a128 = self.coerce_val(a64, &CgTy::U128);
                    let b64 = self.coerce_val(bv, &CgTy::U64);
                    let b128 = self.coerce_val(b64, &CgTy::U128);
                    let prod = self.fresh_tmp();
                    let lo = self.fresh_tmp();
                    let shr = self.fresh_tmp();
                    let hi = self.fresh_tmp();
                    writeln!(self.body_ir, "  {prod} = mul i128 {}, {}", a128.reg, b128.reg)
                        .unwrap();
                    writeln!(self.body_ir, "  {lo} = trunc i128 {prod} to i64").unwrap();
                    writeln!(self.body_ir, "  {shr} = lshr i128 {prod}, 64").unwrap();
                    writeln!(self.body_ir, "  {hi} = trunc i128 {shr} to i64").unwrap();
                    let tup_ty = CgTy::Tuple(vec![CgTy::U64, CgTy::U64]);
                    let out = self.alloc_agg(&tup_ty);
                    let tll = tup_ty.llvm_name(self.opts.target);
                    let g0 = self.fresh_tmp();
                    let g1 = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {g0} = getelementptr inbounds {tll}, ptr {}, i32 0, i32 0",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store i64 {lo}, ptr {g0}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {g1} = getelementptr inbounds {tll}, ptr {}, i32 0, i32 1",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store i64 {hi}, ptr {g1}").unwrap();
                    return out;
                }
                "carrying_add" | "borrowing_sub" if args.len() >= 2 => {
                    let bv = self.emit_expr(&args[0].value, fctx);
                    let cv = self.emit_expr(&args[1].value, fctx);
                    let a64 = self.coerce_val(bval, &CgTy::U64);
                    let a128 = self.coerce_val(a64, &CgTy::U128);
                    let b64 = self.coerce_val(bv, &CgTy::U64);
                    let b128 = self.coerce_val(b64, &CgTy::U128);
                    let c1 = self.coerce_to_i1(&cv);
                    let c128 = self.fresh_tmp();
                    writeln!(self.body_ir, "  {c128} = zext i1 {} to i128", c1.reg).unwrap();
                    let s1 = self.fresh_tmp();
                    let s2 = self.fresh_tmp();
                    let lo = self.fresh_tmp();
                    let shr = self.fresh_tmp();
                    let flag = self.fresh_tmp();
                    if field == "carrying_add" {
                        writeln!(self.body_ir, "  {s1} = add i128 {}, {}", a128.reg, b128.reg)
                            .unwrap();
                        writeln!(self.body_ir, "  {s2} = add i128 {s1}, {c128}").unwrap();
                    } else {
                        writeln!(self.body_ir, "  {s1} = sub i128 {}, {}", a128.reg, b128.reg)
                            .unwrap();
                        writeln!(self.body_ir, "  {s2} = sub i128 {s1}, {c128}").unwrap();
                    }
                    writeln!(self.body_ir, "  {lo} = trunc i128 {s2} to i64").unwrap();
                    writeln!(self.body_ir, "  {shr} = lshr i128 {s2}, 64").unwrap();
                    writeln!(self.body_ir, "  {flag} = icmp ne i128 {shr}, 0").unwrap();
                    let tup_ty = CgTy::Tuple(vec![CgTy::U64, CgTy::I1]);
                    let out = self.alloc_agg(&tup_ty);
                    let tll = tup_ty.llvm_name(self.opts.target);
                    let g0 = self.fresh_tmp();
                    let g1 = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {g0} = getelementptr inbounds {tll}, ptr {}, i32 0, i32 0",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store i64 {lo}, ptr {g0}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {g1} = getelementptr inbounds {tll}, ptr {}, i32 0, i32 1",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store i1 {flag}, ptr {g1}").unwrap();
                    return out;
                }
                "div_rem_u64" if !args.is_empty() => {
                    let dv = self.emit_expr(&args[0].value, fctx);
                    let num = self.coerce_val(bval, &CgTy::U128);
                    let d64 = self.coerce_val(dv, &CgTy::U64);
                    let den = self.coerce_val(d64, &CgTy::U128);
                    let q128 = self.fresh_tmp();
                    let r128 = self.fresh_tmp();
                    let q64 = self.fresh_tmp();
                    let r64 = self.fresh_tmp();
                    writeln!(self.body_ir, "  {q128} = udiv i128 {}, {}", num.reg, den.reg)
                        .unwrap();
                    writeln!(self.body_ir, "  {r128} = urem i128 {}, {}", num.reg, den.reg)
                        .unwrap();
                    writeln!(self.body_ir, "  {q64} = trunc i128 {q128} to i64").unwrap();
                    writeln!(self.body_ir, "  {r64} = trunc i128 {r128} to i64").unwrap();
                    let tup_ty = CgTy::Tuple(vec![CgTy::U64, CgTy::U64]);
                    let out = self.alloc_agg(&tup_ty);
                    let tll = tup_ty.llvm_name(self.opts.target);
                    let g0 = self.fresh_tmp();
                    let g1 = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {g0} = getelementptr inbounds {tll}, ptr {}, i32 0, i32 0",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store i64 {q64}, ptr {g0}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {g1} = getelementptr inbounds {tll}, ptr {}, i32 0, i32 1",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store i64 {r64}, ptr {g1}").unwrap();
                    return out;
                }
                "abs" => {
                    if bval.ty.is_unsigned() {
                        return bval;
                    }
                    let target_ty = match bval.ty {
                        CgTy::I8 | CgTy::I16 | CgTy::I32 | CgTy::I64 | CgTy::I128 => {
                            bval.ty.clone()
                        }
                        _ => CgTy::I64,
                    };
                    let iv = self.coerce_val(bval, &target_ty);
                    let lt = target_ty.llvm_name(self.opts.target);
                    let is_neg = self.fresh_tmp();
                    let neg = self.fresh_tmp();
                    let res = self.fresh_tmp();
                    writeln!(self.body_ir, "  {is_neg} = icmp slt {lt} {}, 0", iv.reg).unwrap();
                    writeln!(self.body_ir, "  {neg} = sub {lt} 0, {}", iv.reg).unwrap();
                    writeln!(
                        self.body_ir,
                        "  {res} = select i1 {is_neg}, {lt} {neg}, {lt} {}",
                        iv.reg
                    )
                    .unwrap();
                    return Val {
                        reg: res,
                        ty: target_ty,
                    };
                }
                _ => {}
            }
        }

        // 2b. Float64/Float32 methods (`.abs`, `.floor`, `.ceil`, `.round`, `.sqrt`, `.to_bits`, `.to_i64`, etc.)
        if bval.ty.is_float() {
            if field == "to_bits" {
                match bval.ty {
                    CgTy::F32 => {
                        let t = self.fresh_tmp();
                        writeln!(self.body_ir, "  {t} = bitcast float {} to i32", bval.reg)
                            .unwrap();
                        self.stats.intrinsics_lowered += 1;
                        return Val {
                            reg: t,
                            ty: CgTy::U32,
                        };
                    }
                    CgTy::F64 => {
                        let t = self.fresh_tmp();
                        writeln!(self.body_ir, "  {t} = bitcast double {} to i64", bval.reg)
                            .unwrap();
                        self.stats.intrinsics_lowered += 1;
                        return Val {
                            reg: t,
                            ty: CgTy::U64,
                        };
                    }
                    CgTy::F16 => {
                        let t = self.fresh_tmp();
                        writeln!(self.body_ir, "  {t} = bitcast half {} to i16", bval.reg)
                            .unwrap();
                        self.stats.intrinsics_lowered += 1;
                        return Val {
                            reg: t,
                            ty: CgTy::U16,
                        };
                    }
                    CgTy::BF16 => {
                        let t = self.fresh_tmp();
                        writeln!(self.body_ir, "  {t} = bitcast bfloat {} to i16", bval.reg)
                            .unwrap();
                        self.stats.intrinsics_lowered += 1;
                        return Val {
                            reg: t,
                            ty: CgTy::U16,
                        };
                    }
                    CgTy::F8E4M3 | CgTy::F8E5M2 | CgTy::F4E2M1 => {
                        self.stats.intrinsics_lowered += 1;
                        return Val {
                            reg: bval.reg,
                            ty: CgTy::U8,
                        };
                    }
                    _ => {}
                }
            }
            let fv = self.coerce_val(bval.clone(), &CgTy::F64);
            match field {
                "sqrt" => {
                    let t = self.fresh_tmp();
                    let fmf = self.fmf();
                    writeln!(
                        self.body_ir,
                        "  {t} = call {fmf}double @llvm.sqrt.f64(double {})",
                        fv.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::F64,
                    };
                }
                "abs" => {
                    let t = self.fresh_tmp();
                    let fmf = self.fmf();
                    writeln!(
                        self.body_ir,
                        "  {t} = call {fmf}double @llvm.fabs.f64(double {})",
                        fv.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::F64,
                    };
                }
                "floor" | "ceil" | "round" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call double @llvm.{field}.f64(double {})",
                        fv.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::F64,
                    };
                }
                "cbrt" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call double @dm_f64_cbrt(double {})",
                        fv.reg
                    )
                    .unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::F64,
                    };
                }
                "nan?" | "is_nan?" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = fcmp uno double {}, {}",
                        fv.reg, fv.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::I1,
                    };
                }
                "finite?" | "is_finite?" => {
                    let a = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {a} = call double @llvm.fabs.f64(double {})",
                        fv.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {t} = fcmp olt double {a}, 0x7FF0000000000000"
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::I1,
                    };
                }
                "to_i8" => return self.coerce_val(fv, &CgTy::I8),
                "to_i16" => return self.coerce_val(fv, &CgTy::I16),
                "to_i32" => return self.coerce_val(fv, &CgTy::I32),
                "to_i64" | "to_int" => return self.coerce_val(fv, &CgTy::I64),
                "to_i128" => return self.coerce_val(fv, &CgTy::I128),
                "to_u8" => return self.coerce_val(fv, &CgTy::U8),
                "to_u16" => return self.coerce_val(fv, &CgTy::U16),
                "to_u32" => return self.coerce_val(fv, &CgTy::U32),
                "to_u64" | "to_size" => return self.coerce_val(fv, &CgTy::U64),
                "to_u128" => return self.coerce_val(fv, &CgTy::U128),
                "to_f16" => return self.coerce_val(fv, &CgTy::F16),
                "to_bf16" => return self.coerce_val(fv, &CgTy::BF16),
                "to_f8e4m3" | "to_f8" => return self.coerce_val(fv, &CgTy::F8E4M3),
                "to_f8e5m2" => return self.coerce_val(fv, &CgTy::F8E5M2),
                "to_f4" | "to_f4e2m1" => return self.coerce_val(fv, &CgTy::F4E2M1),
                "to_f32" => return self.coerce_val(fv, &CgTy::F32),
                "to_f64" => return fv,
                "exp" | "ln" | "log2" | "sin" | "cos" | "rsqrt" | "tanh" | "min" | "max"
                | "fma" | "powf" => {
                    let keep_f32 = matches!(bval.ty, CgTy::F32);
                    let fmf = self.fmf();
                    let res64 = match field {
                        "exp" => {
                            let t = self.fresh_tmp();
                            writeln!(self.body_ir, "  {t} = call double @dm_f64_exp(double {})", fv.reg).unwrap();
                            t
                        }
                        "ln" => {
                            let t = self.fresh_tmp();
                            writeln!(self.body_ir, "  {t} = call double @dm_f64_ln(double {})", fv.reg).unwrap();
                            t
                        }
                        "log2" => {
                            let t = self.fresh_tmp();
                            writeln!(self.body_ir, "  {t} = call double @dm_f64_log2(double {})", fv.reg).unwrap();
                            t
                        }
                        "sin" => {
                            let t = self.fresh_tmp();
                            writeln!(self.body_ir, "  {t} = call double @dm_f64_sin(double {})", fv.reg).unwrap();
                            t
                        }
                        "cos" => {
                            let t = self.fresh_tmp();
                            writeln!(self.body_ir, "  {t} = call double @dm_f64_cos(double {})", fv.reg).unwrap();
                            t
                        }
                        "rsqrt" => {
                            let s = self.fresh_tmp();
                            let t = self.fresh_tmp();
                            writeln!(self.body_ir, "  {s} = call {fmf}double @llvm.sqrt.f64(double {})", fv.reg).unwrap();
                            writeln!(self.body_ir, "  {t} = fdiv {fmf}double 1.0, {s}").unwrap();
                            t
                        }
                        "tanh" => {
                            let abs_v = self.fresh_tmp();
                            let neg2 = self.fresh_tmp();
                            let e = self.fresh_tmp();
                            let num = self.fresh_tmp();
                            let den = self.fresh_tmp();
                            let mag = self.fresh_tmp();
                            let is_neg = self.fresh_tmp();
                            let neg_mag = self.fresh_tmp();
                            let t = self.fresh_tmp();
                            writeln!(self.body_ir, "  {abs_v} = call double @llvm.fabs.f64(double {})", fv.reg).unwrap();
                            writeln!(self.body_ir, "  {neg2} = fmul {fmf}double {abs_v}, -2.0").unwrap();
                            writeln!(self.body_ir, "  {e} = call double @dm_f64_exp(double {neg2})").unwrap();
                            writeln!(self.body_ir, "  {num} = fsub {fmf}double 1.0, {e}").unwrap();
                            writeln!(self.body_ir, "  {den} = fadd {fmf}double 1.0, {e}").unwrap();
                            writeln!(self.body_ir, "  {mag} = fdiv {fmf}double {num}, {den}").unwrap();
                            writeln!(self.body_ir, "  {is_neg} = fcmp olt double {}, 0.0", fv.reg).unwrap();
                            writeln!(self.body_ir, "  {neg_mag} = fneg double {mag}").unwrap();
                            writeln!(self.body_ir, "  {t} = select i1 {is_neg}, double {neg_mag}, double {mag}").unwrap();
                            t
                        }
                        "min" | "max" if !args.is_empty() => {
                            let av = self.emit_expr(&args[0].value, fctx);
                            let av64 = self.coerce_val(av, &CgTy::F64);
                            let cmp = self.fresh_tmp();
                            let t = self.fresh_tmp();
                            let pred = if field == "min" { "olt" } else { "ogt" };
                            writeln!(self.body_ir, "  {cmp} = fcmp {pred} double {}, {}", fv.reg, av64.reg).unwrap();
                            writeln!(self.body_ir, "  {t} = select i1 {cmp}, double {}, double {}", fv.reg, av64.reg).unwrap();
                            t
                        }
                        "fma" if args.len() >= 2 => {
                            let bv = self.emit_expr(&args[0].value, fctx);
                            let cv = self.emit_expr(&args[1].value, fctx);
                            let bv64 = self.coerce_val(bv, &CgTy::F64);
                            let cv64 = self.coerce_val(cv, &CgTy::F64);
                            let p = self.fresh_tmp();
                            let t = self.fresh_tmp();
                            writeln!(self.body_ir, "  {p} = fmul {fmf}double {}, {}", fv.reg, bv64.reg).unwrap();
                            writeln!(self.body_ir, "  {t} = fadd {fmf}double {p}, {}", cv64.reg).unwrap();
                            t
                        }
                        "powf" if !args.is_empty() => {
                            let ev = self.emit_expr(&args[0].value, fctx);
                            let ev64 = self.coerce_val(ev, &CgTy::F64);
                            let t = self.fresh_tmp();
                            writeln!(self.body_ir, "  {t} = call double @dm_f64_pow(double {}, double {})", fv.reg, ev64.reg).unwrap();
                            t
                        }
                        _ => fv.reg.clone(),
                    };
                    let out64 = Val { reg: res64, ty: CgTy::F64 };
                    return if keep_f32 {
                        self.coerce_val(out64, &CgTy::F32)
                    } else {
                        out64
                    };
                }
                _ => {}
            }
        }

        // 2b. Packed Float4x2 methods (`.lo`, `.hi`, `.to_u8`)
        if matches!(bval.ty, CgTy::F4x2) {
            match field {
                "lo" => {
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = call i8 @dm_fp4x2_lo(i8 {})", bval.reg).unwrap();
                    return Val { reg: t, ty: CgTy::F4E2M1 };
                }
                "hi" => {
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = call i8 @dm_fp4x2_hi(i8 {})", bval.reg).unwrap();
                    return Val { reg: t, ty: CgTy::F4E2M1 };
                }
                "to_u8" | "bits" => {
                    return Val { reg: bval.reg, ty: CgTy::U8 };
                }
                _ => {}
            }
        }

        // 2c. RawPtr methods (`.null?`)
        if matches!(bval.ty, CgTy::RawPtr) && matches!(field, "null?" | "is_null?") {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = icmp eq ptr {}, null", bval.reg).unwrap();
            return Val {
                reg: t,
                ty: CgTy::I1,
            };
        }

        // 3. String / StrView / Bytes methods (Ruby-style + COW MVS mutators on String!)
        if matches!(bval.ty, CgTy::DmString) {
            match field {
                "clone" => {
                    let out = self.alloc_agg(&CgTy::DmString);
                    self.emit_string_clone(&out.reg, &bval.reg);
                    return out;
                }
                "push!" if !args.is_empty() => {
                    if let ExprKind::InterpolatedString(parts) = &args[0].value.kind {
                        self.emit_string_push_interp_parts(&bval.reg, parts, fctx);
                    } else {
                        let v = self.emit_expr(&args[0].value, fctx);
                        self.emit_string_push_val(&bval.reg, v.clone(), fctx);
                        self.drop_if_fresh_temp_string(&args[0].value, &v, fctx);
                    }
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                "push_str!" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_string_push_str(ptr {}, ptr {})",
                        bval.reg, as_.reg
                    )
                    .unwrap();
                    self.drop_if_fresh_temp_string(&args[0].value, &av, fctx);
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                "push_byte!" if !args.is_empty() => {
                    let v = self.emit_expr(&args[0].value, fctx);
                    let b = self.coerce_val(v, &CgTy::U8);
                    let sz = self.opts.target.size_ty();
                    let sso_max = self.opts.target.ptr_bytes() * 3 - 1;
                    let likely_md = self.likely_branch_md();
                    let tag_p = self.fresh_tmp();
                    let tag = self.fresh_tmp();
                    let le_max = self.fresh_tmp();
                    let gt_zero = self.fresh_tmp();
                    let sso_room = self.fresh_tmp();
                    let fast_lbl = self.fresh_lbl("str_pb_sso");
                    let slow_lbl = self.fresh_lbl("str_pb_slow");
                    let done_lbl = self.fresh_lbl("str_pb_done");
                    writeln!(
                        self.body_ir,
                        "  {tag_p} = getelementptr inbounds nuw i8, ptr {}, {sz} {sso_max}",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {tag} = load i8, ptr {tag_p}").unwrap();
                    writeln!(self.body_ir, "  {le_max} = icmp ule i8 {tag}, {sso_max}").unwrap();
                    writeln!(self.body_ir, "  {gt_zero} = icmp ne i8 {tag}, 0").unwrap();
                    writeln!(self.body_ir, "  {sso_room} = and i1 {le_max}, {gt_zero}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {sso_room}, label %{fast_lbl}, label %{slow_lbl}, !prof !{likely_md}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{fast_lbl}:").unwrap();
                    let tag_z = self.fresh_tmp();
                    let cur_len = self.fresh_tmp();
                    let next_len = self.fresh_tmp();
                    let new_tag = self.fresh_tmp();
                    let dst_p = self.fresh_tmp();
                    let nul_p = self.fresh_tmp();
                    writeln!(self.body_ir, "  {tag_z} = zext i8 {tag} to {sz}").unwrap();
                    writeln!(self.body_ir, "  {cur_len} = sub nuw nsw {sz} {sso_max}, {tag_z}").unwrap();
                    writeln!(self.body_ir, "  {dst_p} = getelementptr inbounds nuw i8, ptr {}, {sz} {cur_len}", bval.reg).unwrap();
                    writeln!(self.body_ir, "  store i8 {}, ptr {dst_p}", b.reg).unwrap();
                    writeln!(self.body_ir, "  {next_len} = add nuw nsw {sz} {cur_len}, 1").unwrap();
                    writeln!(self.body_ir, "  {nul_p} = getelementptr inbounds nuw i8, ptr {}, {sz} {next_len}", bval.reg).unwrap();
                    writeln!(self.body_ir, "  store i8 0, ptr {nul_p}").unwrap();
                    writeln!(self.body_ir, "  {new_tag} = sub nuw i8 {tag}, 1").unwrap();
                    writeln!(self.body_ir, "  store i8 {new_tag}, ptr {tag_p}").unwrap();
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{slow_lbl}:").unwrap();
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_string_push_byte(ptr {}, i8 {})",
                        bval.reg, b.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                "push_char!" if !args.is_empty() => {
                    let v = self.emit_expr(&args[0].value, fctx);
                    let ch = self.coerce_val(v, &CgTy::I32);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_string_push_char(ptr {}, i32 {})",
                        bval.reg, ch.reg
                    )
                    .unwrap();
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                "clear!" => {
                    let sz = self.opts.target.size_ty();
                    let sso_max = self.opts.target.ptr_bytes() * 3 - 1;
                    let tag_p = self.fresh_tmp();
                    let tag = self.fresh_tmp();
                    let is_heap = self.fresh_tmp();
                    let heap_lbl = self.fresh_lbl("str_clr_heap");
                    let fast_lbl = self.fresh_lbl("str_clr_fast");
                    let done_lbl = self.fresh_lbl("str_clr_done");
                    writeln!(
                        self.body_ir,
                        "  {tag_p} = getelementptr inbounds nuw i8, ptr {}, {sz} {sso_max}",
                        bval.reg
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
                        "  call void @dm_rt_string_clear(ptr {})",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{fast_lbl}:").unwrap();
                    writeln!(self.body_ir, "  store i8 0, ptr {}", bval.reg).unwrap();
                    writeln!(self.body_ir, "  store i8 {sso_max}, ptr {tag_p}").unwrap();
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                "reserve!" if !args.is_empty() => {
                    let v = self.emit_expr(&args[0].value, fctx);
                    let n = self.coerce_val(v, &CgTy::I64);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_string_reserve(ptr {}, i64 {})",
                        bval.reg, n.reg
                    )
                    .unwrap();
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                "truncate!" if !args.is_empty() => {
                    let v = self.emit_expr(&args[0].value, fctx);
                    let n = self.coerce_val(v, &CgTy::I64);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_string_truncate(ptr {}, i64 {})",
                        bval.reg, n.reg
                    )
                    .unwrap();
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                _ => {}
            }
        }
        if matches!(bval.ty, CgTy::DmString)
            && matches!(
                field,
                "size" | "len" | "byte_len" | "bytesize" | "empty?"
            )
        {
            // Branchless inline length on `%DmString` (zero `%DmStr` stack alloca).
            let sz = self.opts.target.size_ty();
            let sso_max = self.opts.target.ptr_bytes() * 3 - 1;
            let tag_p = self.fresh_tmp();
            let tag = self.fresh_tmp();
            let is_sso = self.fresh_tmp();
            let tag_z = self.fresh_tmp();
            let sso_len = self.fresh_tmp();
            let ext_len_gep = self.fresh_tmp();
            let ext_len = self.fresh_tmp();
            let len_val = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {tag_p} = getelementptr inbounds nuw i8, ptr {}, {sz} {sso_max}",
                bval.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  {tag} = load i8, ptr {tag_p}").unwrap();
            writeln!(self.body_ir, "  {is_sso} = icmp ule i8 {tag}, {sso_max}").unwrap();
            writeln!(self.body_ir, "  {tag_z} = zext i8 {tag} to {sz}").unwrap();
            writeln!(self.body_ir, "  {sso_len} = sub nuw nsw {sz} {sso_max}, {tag_z}").unwrap();
            writeln!(
                self.body_ir,
                "  {ext_len_gep} = getelementptr inbounds nuw %DmString, ptr {}, i32 0, i32 0, i32 1",
                bval.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  {ext_len} = load {sz}, ptr {ext_len_gep}").unwrap();
            writeln!(
                self.body_ir,
                "  {len_val} = select i1 {is_sso}, {sz} {sso_len}, {sz} {ext_len}"
            )
            .unwrap();
            if field == "empty?" {
                let is_empty = self.fresh_tmp();
                writeln!(self.body_ir, "  {is_empty} = icmp eq {sz} {len_val}, 0").unwrap();
                return Val {
                    reg: is_empty,
                    ty: CgTy::I1,
                };
            }
            return self.size_val_as_i64(len_val);
        }
        if matches!(bval.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes) {
            let sv = self.string_to_str(&bval);
            let sz = self.opts.target.size_ty();
            match field {
                "size" | "len" | "byte_len" | "bytesize" => {
                    let gep = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 1",
                        sv.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {t} = load {sz}, ptr {gep}").unwrap();
                    if matches!(bval.ty, CgTy::DmBytes) {
                        return self.from_size_val(t);
                    } else {
                        return self.size_val_as_i64(t);
                    }
                }
                "empty?" => {
                    let gep = self.fresh_tmp();
                    let l = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 1",
                        sv.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {l} = load {sz}, ptr {gep}").unwrap();
                    writeln!(self.body_ir, "  {t} = icmp eq {sz} {l}, 0").unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "blank?" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_str_is_blank(ptr {})",
                        sv.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "as_str" => return sv,
                "bytes" | "as_bytes" => {
                    return Val {
                        reg: sv.reg,
                        ty: CgTy::DmBytes,
                    };
                }
                "to_array" => {
                    let out = self.alloc_agg(&CgTy::DmArray(Box::new(CgTy::U8)));
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_bytes_to_array(ptr {}, ptr {})",
                        out.reg, sv.reg
                    )
                    .unwrap();
                    return out;
                }
                "as_cstr" if matches!(bval.ty, CgTy::DmString) => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call ptr @dm_string_as_cstr(ptr {})",
                        bval.reg
                    )
                    .unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::RawPtr,
                    };
                }
                "as_ptr" => {
                    let t = self.fresh_tmp();
                    if matches!(bval.ty, CgTy::DmString) {
                        writeln!(
                            self.body_ir,
                            "  {t} = call ptr @dm_string_as_cstr(ptr {})",
                            bval.reg
                        )
                        .unwrap();
                    } else {
                        let gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 0",
                            sv.reg
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  {t} = load ptr, ptr {gep}").unwrap();
                    }
                    return Val {
                        reg: t,
                        ty: CgTy::RawPtr,
                    };
                }
                "trim" => {
                    let out = self.alloc_agg(&CgTy::DmStr);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_trim(ptr {}, ptr {})",
                        out.reg, sv.reg
                    )
                    .unwrap();
                    return out;
                }
                "upcase" => {
                    let out = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_upcase(ptr {}, ptr {})",
                        out.reg, sv.reg
                    )
                    .unwrap();
                    return out;
                }
                "downcase" => {
                    let out = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_downcase(ptr {}, ptr {})",
                        out.reg, sv.reg
                    )
                    .unwrap();
                    return out;
                }
                "to_string" | "clone" => {
                    let out = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_to_string(ptr {}, ptr {})",
                        out.reg, sv.reg
                    )
                    .unwrap();
                    return out;
                }
                "to_i64" | "to_int" | "parse_i64" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i64 @dm_rt_str_parse_i64(ptr {})",
                        sv.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I64 };
                }
                "to_f64" | "parse_f64" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call double @dm_rt_str_parse_f64(ptr {})",
                        sv.reg
                    )
                    .unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::F64,
                    };
                }
                "casecmp?" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_str_eq_ci(ptr {}, ptr {})",
                        sv.reg, as_.reg
                    )
                    .unwrap();
                    self.drop_if_fresh_temp_string(&args[0].value, &av, fctx);
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "starts_with?" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_str_starts_with(ptr {}, ptr {})",
                        sv.reg, as_.reg
                    )
                    .unwrap();
                    self.drop_if_fresh_temp_string(&args[0].value, &av, fctx);
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "ends_with?" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_str_ends_with(ptr {}, ptr {})",
                        sv.reg, as_.reg
                    )
                    .unwrap();
                    self.drop_if_fresh_temp_string(&args[0].value, &av, fctx);
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "contains?" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_str_contains(ptr {}, ptr {})",
                        sv.reg, as_.reg
                    )
                    .unwrap();
                    self.drop_if_fresh_temp_string(&args[0].value, &av, fctx);
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "find" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i64 @dm_rt_str_index_of_str(ptr {}, ptr {})",
                        sv.reg, as_.reg
                    )
                    .unwrap();
                    self.drop_if_fresh_temp_string(&args[0].value, &av, fctx);
                    return self.wrap_i64_index_option(&t);
                }
                "rfind" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i64 @dm_rt_str_rindex_of_str(ptr {}, ptr {})",
                        sv.reg, as_.reg
                    )
                    .unwrap();
                    self.drop_if_fresh_temp_string(&args[0].value, &av, fctx);
                    return self.wrap_i64_index_option(&t);
                }
                "find_char" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let ch = self.coerce_val(av, &CgTy::I32);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i64 @dm_rt_str_index_of_char(ptr {}, i32 {})",
                        sv.reg, ch.reg
                    )
                    .unwrap();
                    return self.wrap_i64_index_option(&t);
                }
                "rfind_char" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let ch = self.coerce_val(av, &CgTy::I32);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i64 @dm_rt_str_rindex_of_char(ptr {}, i32 {})",
                        sv.reg, ch.reg
                    )
                    .unwrap();
                    return self.wrap_i64_index_option(&t);
                }
                "index_of" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    if matches!(av.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes) {
                        let as_ = self.string_to_str(&av);
                        let t = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {t} = call i64 @dm_rt_str_index_of_str(ptr {}, ptr {})",
                            sv.reg, as_.reg
                        )
                        .unwrap();
                        self.drop_if_fresh_temp_string(&args[0].value, &av, fctx);
                        return Val { reg: t, ty: CgTy::I64 };
                    }
                    let ch = self.coerce_val(av, &CgTy::I32);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i64 @dm_rt_str_index_of_char(ptr {}, i32 {})",
                        sv.reg, ch.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I64 };
                }
                "index_of_str" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i64 @dm_rt_str_index_of_str(ptr {}, ptr {})",
                        sv.reg, as_.reg
                    )
                    .unwrap();
                    self.drop_if_fresh_temp_string(&args[0].value, &av, fctx);
                    return Val { reg: t, ty: CgTy::I64 };
                }
                "rindex_of" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    if matches!(av.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes) {
                        let as_ = self.string_to_str(&av);
                        let t = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {t} = call i64 @dm_rt_str_rindex_of_str(ptr {}, ptr {})",
                            sv.reg, as_.reg
                        )
                        .unwrap();
                        self.drop_if_fresh_temp_string(&args[0].value, &av, fctx);
                        return Val { reg: t, ty: CgTy::I64 };
                    }
                    let ch = self.coerce_val(av, &CgTy::I32);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i64 @dm_rt_str_rindex_of_char(ptr {}, i32 {})",
                        sv.reg, ch.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I64 };
                }
                "strip_prefix" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let out = self.alloc_agg(&CgTy::DmStr);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_strip_prefix(ptr {}, ptr {}, ptr {})",
                        out.reg, sv.reg, as_.reg
                    )
                    .unwrap();
                    self.drop_if_fresh_temp_string(&args[0].value, &av, fctx);
                    return out;
                }
                "strip_suffix" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let out = self.alloc_agg(&CgTy::DmStr);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_strip_suffix(ptr {}, ptr {}, ptr {})",
                        out.reg, sv.reg, as_.reg
                    )
                    .unwrap();
                    self.drop_if_fresh_temp_string(&args[0].value, &av, fctx);
                    return out;
                }
                "slice" | "slice_bytes" if args.len() >= 2 => {
                    let s0 = self.emit_expr(&args[0].value, fctx);
                    let s1 = self.emit_expr(&args[1].value, fctx);
                    let a = self.coerce_size(s0);
                    let b = self.coerce_size(s1);
                    let out = self.alloc_agg(&CgTy::DmStr);
                    let len_gep = self.fresh_tmp();
                    let cur_len = self.fresh_tmp();
                    let s_gt = self.fresh_tmp();
                    let start_v = self.fresh_tmp();
                    let e_gt = self.fresh_tmp();
                    let end0 = self.fresh_tmp();
                    let e_lt = self.fresh_tmp();
                    let end_v = self.fresh_tmp();
                    let base_ptr = self.fresh_tmp();
                    let is_null = self.fresh_tmp();
                    let raw_ptr = self.fresh_tmp();
                    let sl_ptr = self.fresh_tmp();
                    let sl_len = self.fresh_tmp();
                    let out_p1 = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {len_gep} = getelementptr inbounds nuw %DmStr, ptr {}, i32 0, i32 1",
                        sv.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {cur_len} = load {sz}, ptr {len_gep}").unwrap();
                    writeln!(self.body_ir, "  {s_gt} = icmp ugt {sz} {}, {cur_len}", a.reg).unwrap();
                    writeln!(
                        self.body_ir,
                        "  {start_v} = select i1 {s_gt}, {sz} {cur_len}, {sz} {}",
                        a.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {e_gt} = icmp ugt {sz} {}, {cur_len}", b.reg).unwrap();
                    writeln!(
                        self.body_ir,
                        "  {end0} = select i1 {e_gt}, {sz} {cur_len}, {sz} {}",
                        b.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {e_lt} = icmp ult {sz} {end0}, {start_v}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {end_v} = select i1 {e_lt}, {sz} {start_v}, {sz} {end0}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {base_ptr} = load ptr, ptr {}", sv.reg).unwrap();
                    writeln!(self.body_ir, "  {is_null} = icmp eq ptr {base_ptr}, null").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {raw_ptr} = getelementptr inbounds nuw i8, ptr {base_ptr}, {sz} {start_v}"
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {sl_ptr} = select i1 {is_null}, ptr {base_ptr}, ptr {raw_ptr}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {sl_len} = sub nuw {sz} {end_v}, {start_v}").unwrap();
                    writeln!(self.body_ir, "  store ptr {sl_ptr}, ptr {}", out.reg).unwrap();
                    writeln!(
                        self.body_ir,
                        "  {out_p1} = getelementptr inbounds nuw %DmStr, ptr {}, i32 0, i32 1",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store {sz} {sl_len}, ptr {out_p1}").unwrap();
                    return out;
                }
                "take_chars" if !args.is_empty() => {
                    let n = self.emit_expr(&args[0].value, fctx);
                    let ns = self.coerce_size(n);
                    let out = self.alloc_agg(&CgTy::DmStr);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_take_chars(ptr {}, ptr {}, {sz} {})",
                        out.reg, sv.reg, ns.reg
                    )
                    .unwrap();
                    return out;
                }
                "byte_at" if !args.is_empty() => {
                    let i = self.emit_expr(&args[0].value, fctx);
                    let is = self.coerce_size(i);
                    return self.emit_str_checked_byte_at(&sv.reg, &is.reg);
                }
                _ => {}
            }
        }

        // 5. Array[T] methods & Ruby-style inlined blocks!
        if let CgTy::DmArray(elem_ty) = bval.ty.clone() {
            let sz = self.opts.target.size_ty();
            match field {
                "size" | "len" => {
                    let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                    let len_range = self.nonneg_size_range_md();
                    let gep = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {t} = load {sz}, ptr {gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
                    )
                    .unwrap();
                    return self.from_size_val(t);
                }
                "empty?" => {
                    let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                    let len_range = self.nonneg_size_range_md();
                    let gep = self.fresh_tmp();
                    let l = self.fresh_tmp();
                    let b = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {l} = load {sz}, ptr {gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {b} = icmp eq {sz} {l}, 0").unwrap();
                    return Val { reg: b, ty: CgTy::I1 };
                }
                "push!" if !args.is_empty() => {
                    let v = self.emit_expr(&args[0].value, fctx);
                    let cv = self.coerce_val(v, &elem_ty);
                    let cv = self.materialize_owned_sink(&args[0].value, cv, fctx);
                    let is_stack_promoted = fctx.active_stack_promoted_arrays.iter().any(|n| {
                        fctx.locals
                            .get(n)
                            .is_some_and(|s| s.ptr == bval.reg)
                    });
                    if is_stack_promoted && self.can_direct_gep_array_elem_checked(&elem_ty) {
                        // Stack-promoted array with statically proven `len < cap`: emit direct
                        // inline store with ZERO `@dm_array_push` call so LLVM can SROA the buffer!
                        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                        let len_range = self.nonneg_size_range_md();
                        let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
                        let len_gep = self.fresh_tmp();
                        let len_val = self.fresh_tmp();
                        let data_ptr = self.fresh_tmp();
                        let eptr = self.fresh_tmp();
                        let next_len = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {}, i32 0, i32 1",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {len_val} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {data_ptr} = load ptr, ptr {}, !tbaa !{hdr_tbaa}",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {eptr} = getelementptr inbounds nuw {elem_ll}, ptr {data_ptr}, {sz} {len_val}"
                        )
                        .unwrap();
                        let esz = elem_ty.byte_size(
                            self.opts.target_spec(),
                            &self.structs,
                            &self.payload_enums,
                        );
                        if elem_ty.is_aggregate() && esz > 0 && esz <= 16 {
                            let lv = self.fresh_tmp();
                            writeln!(self.body_ir, "  {lv} = load {elem_ll}, ptr {}", cv.reg)
                                .unwrap();
                            writeln!(self.body_ir, "  store {elem_ll} {lv}, ptr {eptr}").unwrap();
                        } else {
                            self.store_into_ptr(&eptr, &cv);
                        }
                        writeln!(
                            self.body_ir,
                            "  {next_len} = add nuw nsw {sz} {len_val}, 1"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  store {sz} {next_len}, ptr {len_gep}, !tbaa !{hdr_tbaa}"
                        )
                        .unwrap();
                        return Val {
                            reg: "0".to_string(),
                            ty: CgTy::Void,
                        };
                    }
                    if !elem_ty.is_aggregate() && self.can_direct_gep_array_elem_checked(&elem_ty) {
                        // AOT pre-loop capacity-versioned `push!` fast path:
                        // `data_ptr` is hoisted and `len + iters * max_pushes <= cap` is already
                        // proven before the loop, so we emit a direct store into `data[len]`
                        // with zero `len < cap` branch, zero `grow_one`, and zero header traffic!
                        let unchecked_push = fctx.unchecked_push_arrays.iter().find_map(|(n, info)| {
                            fctx.locals
                                .get(n)
                                .filter(|s| s.ptr == bval.reg)
                                .map(|_| info.clone())
                        });
                        if let Some(pinfo) = unchecked_push {
                            let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
                            let scalar_tbaa = self.tbaa_scalar_md();
                            let cur_len = self.fresh_tmp();
                            let eptr = self.fresh_tmp();
                            let next_len = self.fresh_tmp();
                            let store_ll = if cv.ty == CgTy::I1 {
                                "i8".to_string()
                            } else {
                                elem_ll.clone()
                            };
                            writeln!(
                                self.body_ir,
                                "  {cur_len} = load {sz}, ptr {}",
                                pinfo.len_slot_ptr
                            )
                            .unwrap();
                            writeln!(
                                self.body_ir,
                                "  {eptr} = getelementptr inbounds nuw {store_ll}, ptr {}, {sz} {cur_len}",
                                pinfo.data_ptr
                            )
                            .unwrap();
                            let alias_suffix = if let Some((scope_md, noalias_md)) = pinfo.alias_mds
                            {
                                format!(", !alias.scope !{scope_md}, !noalias !{noalias_md}")
                            } else {
                                String::new()
                            };
                            let sv = if cv.ty == CgTy::I1 {
                                let z = self.fresh_tmp();
                                writeln!(self.body_ir, "  {z} = zext i1 {} to i8", cv.reg).unwrap();
                                z
                            } else {
                                cv.reg.clone()
                            };
                            writeln!(
                                self.body_ir,
                                "  store {store_ll} {sv}, ptr {eptr}, !tbaa !{scalar_tbaa}{alias_suffix}"
                            )
                            .unwrap();
                            writeln!(
                                self.body_ir,
                                "  {next_len} = add nuw nsw {sz} {cur_len}, 1"
                            )
                            .unwrap();
                            writeln!(
                                self.body_ir,
                                "  store {sz} {next_len}, ptr {}",
                                pinfo.len_slot_ptr
                            )
                            .unwrap();
                            return Val {
                                reg: "0".to_string(),
                                ty: CgTy::Void,
                            };
                        }
                        // Scalar fast-path with cold out-of-line `@dm_rt_array_grow_one`:
                        // `cv` is already in an SSA register (immune to self-aliasing on realloc),
                        // so both paths converge to a single inline store + `len += 1` with zero
                        // stack staging and LLVM LICM/register promotion of `(data, len, cap)`.
                        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                        let len_range = self.nonneg_size_range_md();
                        let likely_md = self.likely_branch_md();
                        let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
                        let len_gep = self.fresh_tmp();
                        let len_val = self.fresh_tmp();
                        let cap_gep = self.fresh_tmp();
                        let cap_val = self.fresh_tmp();
                        let has_cap = self.fresh_tmp();
                        let grow_lbl = self.fresh_lbl("arr_push_slow");
                        let store_lbl = self.fresh_lbl("arr_push_fast");
                        writeln!(
                            self.body_ir,
                            "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {}, i32 0, i32 1",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {len_val} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {cap_gep} = getelementptr inbounds nuw %DmArray, ptr {}, i32 0, i32 2",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {cap_val} = load {sz}, ptr {cap_gep}, !tbaa !{hdr_tbaa}"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {has_cap} = icmp ult {sz} {len_val}, {cap_val}"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {has_cap}, label %{store_lbl}, label %{grow_lbl}, !prof !{likely_md}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{grow_lbl}:").unwrap();
                        writeln!(
                            self.body_ir,
                            "  call void @dm_rt_array_grow_one(ptr {})",
                            bval.reg
                        )
                        .unwrap();
                        if !matches!(self.opts.opt_level, OptLevel::O0) {
                            // `dm_rt_array_grow_one` never shrinks `cap` and always ensures
                            // `cap > len` (or aborts on OOM). Exposing `new_cap >= old_cap`
                            // lets LLVM prove `cap >= N` is loop-invariant across `with_capacity(N)`
                            // + `push!` loops and eliminate `arr_push_slow` completely.
                            let grown_cap = self.fresh_tmp();
                            let cap_mono = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {grown_cap} = load {sz}, ptr {cap_gep}, !tbaa !{hdr_tbaa}"
                            )
                            .unwrap();
                            writeln!(
                                self.body_ir,
                                "  {cap_mono} = icmp uge {sz} {grown_cap}, {cap_val}"
                            )
                            .unwrap();
                            writeln!(self.body_ir, "  call void @llvm.assume(i1 {cap_mono})")
                                .unwrap();
                            self.stats.assumes_emitted += 1;
                        }
                        writeln!(self.body_ir, "  br label %{store_lbl}").unwrap();
                        writeln!(self.body_ir, "{store_lbl}:").unwrap();
                        let data_ptr = self.fresh_tmp();
                        let eptr = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {data_ptr} = load ptr, ptr {}, !tbaa !{hdr_tbaa}",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {eptr} = getelementptr inbounds nuw {elem_ll}, ptr {data_ptr}, {sz} {len_val}"
                        )
                        .unwrap();
                        self.store_into_ptr(&eptr, &cv);
                        let next_len = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {next_len} = add nuw nsw {sz} {len_val}, 1"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  store {sz} {next_len}, ptr {len_gep}, !tbaa !{hdr_tbaa}"
                        )
                        .unwrap();
                    } else if self.can_direct_gep_array_elem_checked(&elem_ty) {
                        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                        let len_range = self.nonneg_size_range_md();
                        let likely_md = self.likely_branch_md();
                        let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
                        let len_gep = self.fresh_tmp();
                        let len_val = self.fresh_tmp();
                        let cap_gep = self.fresh_tmp();
                        let cap_val = self.fresh_tmp();
                        let has_cap = self.fresh_tmp();
                        let fast_lbl = self.fresh_lbl("arr_push_fast");
                        let slow_lbl = self.fresh_lbl("arr_push_slow");
                        let done_lbl = self.fresh_lbl("arr_push_done");
                        writeln!(
                            self.body_ir,
                            "  {len_gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {len_val} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {cap_gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 2",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {cap_val} = load {sz}, ptr {cap_gep}, !tbaa !{hdr_tbaa}"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {has_cap} = icmp ult {sz} {len_val}, {cap_val}"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {has_cap}, label %{fast_lbl}, label %{slow_lbl}, !prof !{likely_md}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{fast_lbl}:").unwrap();
                        let data_ptr = self.fresh_tmp();
                        let eptr = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {data_ptr} = load ptr, ptr {}, !tbaa !{hdr_tbaa}",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {eptr} = getelementptr inbounds {elem_ll}, ptr {data_ptr}, {sz} {len_val}"
                        )
                        .unwrap();
                        // Direct-store fast path for small register-sized structs (<= 16 bytes):
                        // typed load+store lets LLVM SROA/GVN forward constructor fields directly
                        // into `data[len]` instead of staging through `llvm.memcpy`.
                        let small_struct_bytes = if matches!(cv.ty, CgTy::Struct(_)) {
                            cv.ty.byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
                        } else {
                            usize::MAX
                        };
                        if small_struct_bytes > 0 && small_struct_bytes <= 16 && eptr != cv.reg {
                            let lt = cv.ty.llvm_name(self.opts.target);
                            let al = cv
                                .ty
                                .llvm_align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
                                .clamp(1, self.opts.target.ptr_bytes());
                            let loaded = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {loaded} = load {lt}, ptr {}, align {al}",
                                cv.reg
                            )
                            .unwrap();
                            writeln!(
                                self.body_ir,
                                "  store {lt} {loaded}, ptr {eptr}, align {al}"
                            )
                            .unwrap();
                        } else {
                            self.store_into_ptr(&eptr, &cv);
                        }
                        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                        writeln!(self.body_ir, "{slow_lbl}:").unwrap();
                        let s = self.store_to_slot(&cv);
                        writeln!(
                            self.body_ir,
                            "  call void @dm_array_push(ptr {}, ptr {})",
                            bval.reg, s.ptr
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                        writeln!(self.body_ir, "{done_lbl}:").unwrap();
                        // `dm_array_push` always sets `arr.len = len + 1` (or aborts on OOM),
                        // so writing `len + 1` in the merge block lets LLVM track `arr.len` as an
                        // SSA induction variable across `with_capacity` + `push!` loops.
                        let next_len = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {next_len} = add nuw nsw {sz} {len_val}, 1"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  store {sz} {next_len}, ptr {len_gep}, !tbaa !{hdr_tbaa}"
                        )
                        .unwrap();
                    } else {
                        let s = self.store_to_slot(&cv);
                        writeln!(
                            self.body_ir,
                            "  call void @dm_array_push(ptr {}, ptr {})",
                            bval.reg, s.ptr
                        )
                        .unwrap();
                    }
                    return Val { reg: "0".to_string(), ty: CgTy::Void };
                }
                "as_mut_ptr" | "as_ptr" => {
                    let gep = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 0",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {t} = load ptr, ptr {gep}").unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::RawPtr,
                    };
                }
                "as_bytes" => {
                    let out = self.alloc_agg(&CgTy::DmBytes);
                    let d_gep = self.fresh_tmp();
                    let d_ptr = self.fresh_tmp();
                    let l_gep = self.fresh_tmp();
                    let l_val = self.fresh_tmp();
                    let out_p = self.fresh_tmp();
                    let out_l = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {d_gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 0",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {d_ptr} = load ptr, ptr {d_gep}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {l_gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {l_val} = load {sz}, ptr {l_gep}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {out_p} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 0",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store ptr {d_ptr}, ptr {out_p}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {out_l} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 1",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store {sz} {l_val}, ptr {out_l}").unwrap();
                    return out;
                }
                "resize!" if !args.is_empty() => {
                    let n = self.emit_expr(&args[0].value, fctx);
                    let ns = self.coerce_size(n);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_array_resize_u8(ptr {}, {sz} {})",
                        bval.reg, ns.reg
                    )
                    .unwrap();
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                "extend_bytes!" if !args.is_empty() => {
                    let src = self.emit_expr(&args[0].value, fctx);
                    let sv = self.string_to_str(&src);
                    let ptr_gep = self.fresh_tmp();
                    let src_ptr = self.fresh_tmp();
                    let len_gep = self.fresh_tmp();
                    let src_len = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {ptr_gep} = getelementptr inbounds nuw %DmStr, ptr {}, i32 0, i32 0",
                        sv.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {src_ptr} = load ptr, ptr {ptr_gep}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {len_gep} = getelementptr inbounds nuw %DmStr, ptr {}, i32 0, i32 1",
                        sv.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {src_len} = load {sz}, ptr {len_gep}").unwrap();
                    let pre_len = if self.opts.opt_level.llvm_numeric() >= 2 {
                        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                        let len_range = self.nonneg_size_range_md();
                        let al_gep = self.fresh_tmp();
                        let al_val = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {al_gep} = getelementptr inbounds nuw %DmArray, ptr {}, i32 0, i32 1",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {al_val} = load {sz}, ptr {al_gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
                        )
                        .unwrap();
                        Some((al_gep, al_val))
                    } else {
                        None
                    };
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_array_extend_bytes(ptr {}, ptr {src_ptr}, {sz} {src_len})",
                        bval.reg
                    )
                    .unwrap();
                    if let Some((al_gep, old_len)) = pre_len {
                        // Postcondition: when `src_ptr != null || src_len == 0`, `arr.len == old_len + src_len`.
                        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                        let new_len = self.fresh_tmp();
                        let exp_len = self.fresh_tmp();
                        let len_eq = self.fresh_tmp();
                        let ptr_nn = self.fresh_tmp();
                        let len_z = self.fresh_tmp();
                        let valid_src = self.fresh_tmp();
                        let not_valid = self.fresh_tmp();
                        let ok = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {new_len} = load {sz}, ptr {al_gep}, !tbaa !{hdr_tbaa}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  {exp_len} = add nuw {sz} {old_len}, {src_len}")
                            .unwrap();
                        writeln!(self.body_ir, "  {len_eq} = icmp eq {sz} {new_len}, {exp_len}")
                            .unwrap();
                        writeln!(self.body_ir, "  {ptr_nn} = icmp ne ptr {src_ptr}, null").unwrap();
                        writeln!(self.body_ir, "  {len_z} = icmp eq {sz} {src_len}, 0").unwrap();
                        writeln!(self.body_ir, "  {valid_src} = or i1 {ptr_nn}, {len_z}").unwrap();
                        writeln!(self.body_ir, "  {not_valid} = xor i1 {valid_src}, true").unwrap();
                        writeln!(self.body_ir, "  {ok} = or i1 {not_valid}, {len_eq}").unwrap();
                        writeln!(self.body_ir, "  call void @llvm.assume(i1 {ok})").unwrap();
                        self.stats.assumes_emitted += 1;
                    }
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                "pop!" => {
                    if self.can_direct_gep_array_elem_checked(&elem_ty) {
                        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                        let len_range = self.nonneg_size_range_md();
                        let likely_md = self.likely_branch_md();
                        let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
                        let len_gep = self.fresh_tmp();
                        let len_val = self.fresh_tmp();
                        let non_empty = self.fresh_tmp();
                        let ok_lbl = self.fresh_lbl("pop_ok");
                        let empty_lbl = self.fresh_lbl("pop_empty");
                        writeln!(
                            self.body_ir,
                            "  {len_gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {len_val} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  {non_empty} = icmp ne {sz} {len_val}, 0")
                            .unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {non_empty}, label %{ok_lbl}, label %{empty_lbl}, !prof !{likely_md}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{empty_lbl}:").unwrap();
                        let (k_sym, _) = self.intern_cstring("bounds");
                        let (f_sym, _) = self.intern_cstring("Array.pop!");
                        let (m_sym, _) = self.intern_cstring("pop! called on empty array");
                        writeln!(
                            self.body_ir,
                            "  call void @dm_contract_fail(ptr {k_sym}, ptr {f_sym}, ptr {m_sym})"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  unreachable").unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                        let new_len = self.fresh_tmp();
                        let data_ptr = self.fresh_tmp();
                        let eptr = self.fresh_tmp();
                        writeln!(self.body_ir, "  {new_len} = sub nuw nsw {sz} {len_val}, 1")
                            .unwrap();
                        writeln!(
                            self.body_ir,
                            "  store {sz} {new_len}, ptr {len_gep}, !tbaa !{hdr_tbaa}"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {data_ptr} = load ptr, ptr {}, !tbaa !{hdr_tbaa}",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {eptr} = getelementptr inbounds {elem_ll}, ptr {data_ptr}, {sz} {new_len}"
                        )
                        .unwrap();
                        if elem_ty.is_aggregate() {
                            let out = self.alloc_agg(&elem_ty);
                            self.emit_memcpy(&out.reg, &eptr, &elem_ty);
                            return out;
                        }
                        return self.load_slot(&LocalSlot {
                            ptr: eptr,
                            ty: *elem_ty,
                        });
                    }
                    let out = self.alloc_agg(&elem_ty);
                    let elem_ll = elem_ty.llvm_name(self.opts.target);
                    writeln!(
                        self.body_ir,
                        "  store {elem_ll} zeroinitializer, ptr {}",
                        out.reg
                    )
                    .unwrap();
                    let pop_ok = self.fresh_tmp();
                    let ok_lbl = self.fresh_lbl("pop_ok");
                    let empty_lbl = self.fresh_lbl("pop_empty");
                    writeln!(
                        self.body_ir,
                        "  {pop_ok} = call i1 @dm_array_pop(ptr {}, ptr {})",
                        bval.reg, out.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {pop_ok}, label %{ok_lbl}, label %{empty_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{empty_lbl}:").unwrap();
                    let (k_sym, _) = self.intern_cstring("bounds");
                    let (f_sym, _) = self.intern_cstring("Array.pop!");
                    let (m_sym, _) = self.intern_cstring("pop! called on empty array");
                    writeln!(
                        self.body_ir,
                        "  call void @dm_contract_fail(ptr {k_sym}, ptr {f_sym}, ptr {m_sym})"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  unreachable").unwrap();
                    writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    return self.load_slot(&LocalSlot {
                        ptr: out.reg,
                        ty: *elem_ty,
                    });
                }
                "reverse!" => {
                    writeln!(self.body_ir, "  call void @dm_array_reverse(ptr {})", bval.reg)
                        .unwrap();
                    return Val { reg: "0".to_string(), ty: CgTy::Void };
                }
                "clear!" => {
                    if self.is_droppable(&elem_ty) {
                        let (data_ptr, len_val) = self.hoist_array_data_and_len(&bval.reg);
                        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
                        let idx_ptr = self.fresh_tmp();
                        writeln!(self.entry_allocas, "  {idx_ptr} = alloca {sz}").unwrap();
                        writeln!(self.body_ir, "  store {sz} 0, ptr {idx_ptr}").unwrap();
                        let cond_lbl = self.fresh_lbl("arr_clr_c");
                        let body_lbl = self.fresh_lbl("arr_clr_b");
                        let done_lbl = self.fresh_lbl("arr_clr_d");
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
                        self.emit_drop_call(&egep, &elem_ty);
                        let next = self.fresh_tmp();
                        writeln!(self.body_ir, "  {next} = add {sz} {iv}, 1").unwrap();
                        writeln!(self.body_ir, "  store {sz} {next}, ptr {idx_ptr}").unwrap();
                        writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                        writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    }
                    let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                    let len_gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  store {sz} 0, ptr {len_gep}, !tbaa !{hdr_tbaa}"
                    )
                    .unwrap();
                    return Val { reg: "0".to_string(), ty: CgTy::Void };
                }
                "first" => {
                    let ptr = if self.can_direct_gep_array_elem_checked(&elem_ty) {
                        self.emit_array_checked_gep(&bval.reg, "0", &elem_ty)
                    } else {
                        let p = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {p} = call ptr @dm_array_get_ptr(ptr {}, {sz} 0)",
                            bval.reg
                        )
                        .unwrap();
                        p
                    };
                    return self.load_slot(&LocalSlot {
                        ptr,
                        ty: *elem_ty,
                    });
                }
                "last" => {
                    let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                    let len_range = self.nonneg_size_range_md();
                    let len_gep = self.fresh_tmp();
                    let len = self.fresh_tmp();
                    let idx = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {len} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {idx} = sub {sz} {len}, 1").unwrap();
                    let ptr = if self.can_direct_gep_array_elem_checked(&elem_ty) {
                        self.emit_array_checked_gep(&bval.reg, &idx, &elem_ty)
                    } else {
                        let p = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {p} = call ptr @dm_array_get_ptr(ptr {}, {sz} {idx})",
                            bval.reg
                        )
                        .unwrap();
                        p
                    };
                    return self.load_slot(&LocalSlot {
                        ptr,
                        ty: *elem_ty,
                    });
                }
                "sum" => {
                    return self.emit_array_sum(&bval.reg, &elem_ty);
                }
                "each" | "each_with_index" | "each_mut" => {
                    if let Some(blk) = Self::block_or_lambda_arg(block, args, 0) {
                        return self.emit_array_each(&bval.reg, &elem_ty, field, &blk, fctx);
                    }
                }
                "map" => {
                    if let Some(blk) = Self::block_or_lambda_arg(block, args, 0) {
                        return self.emit_array_map(&bval.reg, &elem_ty, &blk, fctx);
                    }
                }
                "flat_map" => {
                    if let Some(blk) = Self::block_or_lambda_arg(block, args, 0) {
                        return self.emit_array_flat_map(&bval.reg, &elem_ty, &blk, fctx);
                    }
                }
                "select" | "filter" => {
                    if let Some(blk) = Self::block_or_lambda_arg(block, args, 0) {
                        return self.emit_array_filter(&bval.reg, &elem_ty, true, &blk, fctx);
                    }
                }
                "reject" => {
                    if let Some(blk) = Self::block_or_lambda_arg(block, args, 0) {
                        return self.emit_array_filter(&bval.reg, &elem_ty, false, &blk, fctx);
                    }
                }
                "count" => {
                    if let Some(blk) = Self::block_or_lambda_arg(block, args, 0) {
                        return self.emit_array_pred(&bval.reg, &elem_ty, "count", &blk, fctx);
                    } else {
                        let len_gep = self.fresh_tmp();
                        let len = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {len_gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  {len} = load {sz}, ptr {len_gep}").unwrap();
                        let u64v = self.from_size_val(len);
                        return self.coerce_val(u64v, &CgTy::I64);
                    }
                }
                "any?" | "all?" | "none?" => {
                    if let Some(blk) = Self::block_or_lambda_arg(block, args, 0) {
                        return self.emit_array_pred(&bval.reg, &elem_ty, field, &blk, fctx);
                    }
                }
                "find" => {
                    if let Some(blk) = Self::block_or_lambda_arg(block, args, 0) {
                        return self.emit_array_find(&bval.reg, &elem_ty, &blk, fctx);
                    }
                }
                "reduce" | "inject" => {
                    if let Some(blk) = Self::block_or_lambda_arg(block, args, 1) {
                        let reduce_args = if block.is_none() && args.len() > 1 {
                            &args[..1]
                        } else {
                            args
                        };
                        return self.emit_array_reduce(&bval.reg, &elem_ty, reduce_args, &blk, fctx);
                    }
                }
                "take" if !args.is_empty() => {
                    let n = self.emit_expr(&args[0].value, fctx);
                    return self.emit_array_take_drop(&bval.reg, &elem_ty, n, true);
                }
                "drop" if !args.is_empty() => {
                    let n = self.emit_expr(&args[0].value, fctx);
                    return self.emit_array_take_drop(&bval.reg, &elem_ty, n, false);
                }
                "to_a" => {
                    return self.emit_array_take_drop(
                        &bval.reg,
                        &elem_ty,
                        Val {
                            reg: "0".to_string(),
                            ty: CgTy::I64,
                        },
                        false,
                    );
                }
                "contains?" if !args.is_empty() => {
                    let needle = self.emit_expr(&args[0].value, fctx);
                    return self.emit_array_contains(&bval.reg, &elem_ty, needle, fctx);
                }
                _ => {}
            }
        }

        // 5b. FixedArray[T, N] methods (`as_mut_ptr`, `as_ptr`, `size`, `len`)
        if let CgTy::FixedArray(_, n) = bval.ty.clone() {
            match field {
                "as_mut_ptr" | "as_ptr" => {
                    return Val {
                        reg: bval.reg,
                        ty: CgTy::RawPtr,
                    };
                }
                "size" | "len" => {
                    return Val {
                        reg: n.to_string(),
                        ty: CgTy::U64,
                    };
                }
                _ => {}
            }
        }

        // 5b. Shared[T] methods (immutable ARC)
        if let CgTy::DmShared(elem_ty) = bval.ty.clone() {
            match field {
                "get" => {
                    let payload_ptr = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {payload_ptr} = call ptr @dm_shared_get_ptr(ptr {})",
                        bval.reg
                    )
                    .unwrap();
                    if self.is_droppable(&elem_ty) {
                        if elem_ty.is_aggregate() {
                            let out = self.alloc_agg(&elem_ty);
                            self.emit_clone_into_ptr(&out.reg, &payload_ptr, &elem_ty);
                            return out;
                        } else {
                            let slot = self.fresh_tmp();
                            let ll = elem_ty.llvm_name(self.opts.target);
                            writeln!(self.entry_allocas, "  {slot} = alloca {ll}").unwrap();
                            self.emit_clone_into_ptr(&slot, &payload_ptr, &elem_ty);
                            let loaded = self.fresh_tmp();
                            writeln!(self.body_ir, "  {loaded} = load {ll}, ptr {slot}").unwrap();
                            return Val {
                                reg: loaded,
                                ty: *elem_ty,
                            };
                        }
                    } else if elem_ty.is_aggregate() {
                        let out = self.alloc_agg(&elem_ty);
                        self.emit_memcpy(&out.reg, &payload_ptr, &elem_ty);
                        return out;
                    } else if matches!(elem_ty.as_ref(), CgTy::Void) {
                        return Val {
                            reg: "0".to_string(),
                            ty: CgTy::Void,
                        };
                    } else {
                        let ll = elem_ty.llvm_name(self.opts.target);
                        let loaded = self.fresh_tmp();
                        writeln!(self.body_ir, "  {loaded} = load {ll}, ptr {payload_ptr}")
                            .unwrap();
                        return Val {
                            reg: loaded,
                            ty: *elem_ty,
                        };
                    }
                }
                "clone" => {
                    let r = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {r} = call ptr @dm_shared_retain(ptr {})",
                        bval.reg
                    )
                    .unwrap();
                    return Val {
                        reg: r,
                        ty: CgTy::DmShared(elem_ty),
                    };
                }
                "strong_count" => {
                    let c = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {c} = call i64 @dm_shared_strong_count(ptr {})",
                        bval.reg
                    )
                    .unwrap();
                    return Val {
                        reg: c,
                        ty: CgTy::I64,
                    };
                }
                "ptr_eq?" if !args.is_empty() => {
                    let other = self.emit_expr(&args[0].value, fctx);
                    let eq = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {eq} = call i1 @dm_shared_ptr_eq(ptr {}, ptr {})",
                        bval.reg, other.reg
                    )
                    .unwrap();
                    return Val {
                        reg: eq,
                        ty: CgTy::I1,
                    };
                }
                _ => {
                    let payload_ptr = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {payload_ptr} = call ptr @dm_shared_get_ptr(ptr {})",
                        bval.reg
                    )
                    .unwrap();
                    let inner_val = self.emit_unbox_borrow(
                        &Val {
                            reg: payload_ptr,
                            ty: CgTy::RawPtr,
                        },
                        &elem_ty,
                    );
                    return self.emit_field_or_method(inner_val, field, args, block, fctx);
                }
            }
        }

        // 5c. Box[T] methods & auto-deref (owned unique heap allocation)
        if let CgTy::Box(elem_ty) = bval.ty.clone() {
            match field {
                "value" | "unbox" | "into_inner" => {
                    return self.emit_unbox_borrow(&bval, &elem_ty);
                }
                "clone" => {
                    let clone_fn = self.ensure_box_clone_fn(&elem_ty);
                    let r = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {r} = call ptr @{clone_fn}(ptr {})",
                        bval.reg
                    )
                    .unwrap();
                    return Val {
                        reg: r,
                        ty: CgTy::Box(elem_ty),
                    };
                }
                _ => {
                    let inner_val = self.emit_unbox_borrow(&bval, &elem_ty);
                    return self.emit_field_or_method(inner_val, field, args, block, fctx);
                }
            }
        }

        // 6. Pool[T] methods
        if let CgTy::DmPool(elem_ty) = bval.ty.clone() {
            let sz = self.opts.target.size_ty();
            match field {
                "size" | "len" => {
                    let gep = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds nuw %DmPool, ptr {}, i32 0, i32 3",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {t} = load {sz}, ptr {gep}").unwrap();
                    return self.from_size_val(t);
                }
                "insert!" if !args.is_empty() => {
                    let prev_exp = fctx.expected_ty.replace((*elem_ty).clone());
                    let v = self.emit_expr(&args[0].value, fctx);
                    fctx.expected_ty = prev_exp;
                    let cv = self.coerce_and_materialize_sink(&args[0].value, v, &elem_ty, fctx);
                    let s = self.store_to_slot(&cv);
                    let h = self.alloc_agg(&CgTy::DmHandle(elem_ty));
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_pool_insert(ptr {}, ptr {}, ptr {})",
                        h.reg, bval.reg, s.ptr
                    )
                    .unwrap();
                    return h;
                }
                "contains?" if !args.is_empty() => {
                    let h = self.emit_expr(&args[0].value, fctx);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_pool_contains(ptr {}, ptr {})",
                        bval.reg, h.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "remove!" if !args.is_empty() => {
                    let h = self.emit_expr(&args[0].value, fctx);
                    if self.is_droppable(&elem_ty) {
                        let ep = self.fresh_tmp();
                        let live = self.fresh_tmp();
                        let drop_lbl = self.fresh_lbl("pool_rm_drop");
                        let done_lbl = self.fresh_lbl("pool_rm_done");
                        writeln!(
                            self.body_ir,
                            "  {ep} = call ptr @dm_rt_pool_try_get_ptr(ptr {}, ptr {})",
                            bval.reg, h.reg
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  {live} = icmp ne ptr {ep}, null").unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {live}, label %{drop_lbl}, label %{done_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{drop_lbl}:").unwrap();
                        self.emit_drop_call(&ep, &elem_ty);
                        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                        writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    }
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_pool_remove(ptr {}, ptr {})",
                        bval.reg, h.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "empty?" | "is_empty?" => {
                    let gep = self.fresh_tmp();
                    let len = self.fresh_tmp();
                    let cmp = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds nuw %DmPool, ptr {}, i32 0, i32 3",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {len} = load {sz}, ptr {gep}").unwrap();
                    writeln!(self.body_ir, "  {cmp} = icmp eq {sz} {len}, 0").unwrap();
                    return Val { reg: cmp, ty: CgTy::I1 };
                }
                "get" if !args.is_empty() => {
                    let h = self.emit_expr(&args[0].value, fctx);
                    let opt_ty = CgTy::Option(elem_ty.clone());
                    let out_init = self.zero_val(&opt_ty);
                    let out_slot = self.alloc_and_init_slot(&out_init);
                    let ep = self.fresh_tmp();
                    let live = self.fresh_tmp();
                    let live_lbl = self.fresh_lbl("pool_get_live");
                    let done_lbl = self.fresh_lbl("pool_get_done");
                    writeln!(
                        self.body_ir,
                        "  {ep} = call ptr @dm_rt_pool_try_get_ptr(ptr {}, ptr {})",
                        bval.reg, h.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {live} = icmp ne ptr {ep}, null").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {live}, label %{live_lbl}, label %{done_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{live_lbl}:").unwrap();
                    let val = if self.is_droppable(&elem_ty) {
                        if elem_ty.is_aggregate() {
                            let cloned = self.alloc_agg(&elem_ty);
                            self.emit_clone_into_ptr(&cloned.reg, &ep, &elem_ty);
                            cloned
                        } else {
                            let tmp_slot = self.alloc_agg(&elem_ty);
                            self.emit_clone_into_ptr(&tmp_slot.reg, &ep, &elem_ty);
                            self.load_slot(&LocalSlot {
                                ptr: tmp_slot.reg,
                                ty: (*elem_ty).clone(),
                            })
                        }
                    } else if elem_ty.is_aggregate() {
                        let copy = self.alloc_agg(&elem_ty);
                        self.emit_memcpy(&copy.reg, &ep, &elem_ty);
                        copy
                    } else {
                        self.load_slot(&LocalSlot {
                            ptr: ep,
                            ty: (*elem_ty).clone(),
                        })
                    };
                    let some_v = self.make_some(val);
                    self.store_into_ptr(&out_slot.ptr, &some_v);
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    return self.load_slot(&out_slot);
                }
                "take!" if !args.is_empty() => {
                    let h = self.emit_expr(&args[0].value, fctx);
                    let opt_ty = CgTy::Option(elem_ty.clone());
                    let out_init = self.zero_val(&opt_ty);
                    let out_slot = self.alloc_and_init_slot(&out_init);
                    let tmp_elem = self.alloc_agg(&elem_ty);
                    let ok = self.fresh_tmp();
                    let ok_lbl = self.fresh_lbl("pool_take_ok");
                    let done_lbl = self.fresh_lbl("pool_take_done");
                    writeln!(
                        self.body_ir,
                        "  {ok} = call i1 @dm_rt_pool_take(ptr {}, ptr {}, ptr {})",
                        bval.reg, h.reg, tmp_elem.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {ok}, label %{ok_lbl}, label %{done_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    let elem_v = self.load_slot(&LocalSlot {
                        ptr: tmp_elem.reg,
                        ty: (*elem_ty).clone(),
                    });
                    let some_v = self.make_some(elem_v);
                    self.store_into_ptr(&out_slot.ptr, &some_v);
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    return self.load_slot(&out_slot);
                }
                "at" if !args.is_empty() => {
                    let h = self.emit_expr(&args[0].value, fctx);
                    let cur_opt_ty = CgTy::Option(Box::new(CgTy::PoolCursor(elem_ty.clone())));
                    let out = self.zero_val(&cur_opt_ty);
                    let live = self.fresh_tmp();
                    let ok_lbl = self.fresh_lbl("pool_at_ok");
                    let done_lbl = self.fresh_lbl("pool_at_done");
                    writeln!(
                        self.body_ir,
                        "  {live} = call i1 @dm_rt_pool_contains(ptr {}, ptr {})",
                        bval.reg, h.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {live}, label %{ok_lbl}, label %{done_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    let p_gep = self.fresh_tmp();
                    let h_gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {p_gep} = getelementptr inbounds nuw %DmPoolCursor, ptr {}, i32 0, i32 0",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store ptr {}, ptr {p_gep}", bval.reg).unwrap();
                    writeln!(
                        self.body_ir,
                        "  {h_gep} = getelementptr inbounds nuw %DmPoolCursor, ptr {}, i32 0, i32 1",
                        out.reg
                    )
                    .unwrap();
                    self.emit_memcpy(&h_gep, &h.reg, &CgTy::DmHandle(elem_ty));
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    return out;
                }
                "each_mut" if block.is_some() => {
                    let blk = block.unwrap();
                    let cur_idx = self.fresh_tmp();
                    writeln!(self.entry_allocas, "  {cur_idx} = alloca i32").unwrap();
                    writeln!(self.body_ir, "  store i32 0, ptr {cur_idx}").unwrap();
                    let h_slot = self.alloc_agg(&CgTy::DmHandle(elem_ty.clone()));
                    let cond_l = self.fresh_lbl("pool_eachm_c");
                    let body_l = self.fresh_lbl("pool_eachm_b");
                    let end_l = self.fresh_lbl("pool_eachm_e");
                    writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                    writeln!(self.body_ir, "{cond_l}:").unwrap();
                    let ep = self.fresh_tmp();
                    let live = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {ep} = call ptr @dm_rt_pool_next_live(ptr {}, ptr {cur_idx}, ptr {})",
                        bval.reg, h_slot.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {live} = icmp ne ptr {ep}, null").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {live}, label %{body_l}, label %{end_l}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{body_l}:").unwrap();
                    let pre_locals = fctx.locals.clone();
                    let saved_narrowed = fctx.narrowed_option_origins.clone();
                    if let Some(p0) = blk.params.first() {
                        if p0 != "_" {
                            fctx.locals.insert(
                                p0.clone(),
                                LocalSlot {
                                    ptr: h_slot.reg.clone(),
                                    ty: CgTy::DmHandle(elem_ty.clone()),
                                },
                            );
                        }
                    }
                    if let Some(p1) = blk.params.get(1) {
                        if p1 != "_" {
                            fctx.locals.insert(
                                p1.clone(),
                                LocalSlot {
                                    ptr: ep,
                                    ty: (*elem_ty).clone(),
                                },
                            );
                        }
                    }
                    let drop_depth = fctx.drop_scopes.len();
                    fctx.drop_scopes.push(Vec::new());
                    fctx.loop_stack
                        .push((end_l.clone(), drop_depth, cond_l.clone(), drop_depth));
                    for s in &blk.body {
                        self.emit_stmt(s, fctx);
                    }
                    fctx.loop_stack.pop();
                    let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
                    Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
                    if !fctx.terminated {
                        self.emit_drop_scope_vars(&iter_drops);
                        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                    }
                    fctx.terminated = false;
                    writeln!(self.body_ir, "{end_l}:").unwrap();
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                "with_pair!" if args.len() >= 2 && block.is_some() => {
                    let blk = block.unwrap();
                    let ha = self.emit_expr(&args[0].value, fctx);
                    let hb = self.emit_expr(&args[1].value, fctx);
                    let pa_slot = self.fresh_tmp();
                    let pb_slot = self.fresh_tmp();
                    writeln!(self.entry_allocas, "  {pa_slot} = alloca ptr").unwrap();
                    writeln!(self.entry_allocas, "  {pb_slot} = alloca ptr").unwrap();
                    let ok = self.fresh_tmp();
                    let ok_lbl = self.fresh_lbl("pool_pair_ok");
                    let done_lbl = self.fresh_lbl("pool_pair_done");
                    writeln!(
                        self.body_ir,
                        "  {ok} = call i1 @dm_rt_pool_pair_ptrs(ptr {}, ptr {}, ptr {}, ptr {pa_slot}, ptr {pb_slot})",
                        bval.reg, ha.reg, hb.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {ok}, label %{ok_lbl}, label %{done_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    let pa = self.fresh_tmp();
                    let pb = self.fresh_tmp();
                    writeln!(self.body_ir, "  {pa} = load ptr, ptr {pa_slot}").unwrap();
                    writeln!(self.body_ir, "  {pb} = load ptr, ptr {pb_slot}").unwrap();
                    let pre_locals = fctx.locals.clone();
                    let saved_narrowed = fctx.narrowed_option_origins.clone();
                    if let Some(p0) = blk.params.first() {
                        if p0 != "_" {
                            fctx.locals.insert(
                                p0.clone(),
                                LocalSlot {
                                    ptr: pa,
                                    ty: (*elem_ty).clone(),
                                },
                            );
                        }
                    }
                    if let Some(p1) = blk.params.get(1) {
                        if p1 != "_" {
                            fctx.locals.insert(
                                p1.clone(),
                                LocalSlot {
                                    ptr: pb,
                                    ty: (*elem_ty).clone(),
                                },
                            );
                        }
                    }
                    fctx.drop_scopes.push(Vec::new());
                    for s in &blk.body {
                        self.emit_stmt(s, fctx);
                    }
                    let blk_drops = fctx.drop_scopes.pop().unwrap_or_default();
                    Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
                    if !fctx.terminated {
                        self.emit_drop_scope_vars(&blk_drops);
                        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    }
                    fctx.terminated = false;
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    return Val {
                        reg: ok,
                        ty: CgTy::I1,
                    };
                }
                _ => {}
            }
        }

        // 6b. PoolCursor[T] methods & automatic deref chaining (`cur.parent?.parent?.name`)
        if let CgTy::PoolCursor(elem_ty) = bval.ty.clone() {
            match field {
                "handle" => {
                    let h_gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {h_gep} = getelementptr inbounds nuw %DmPoolCursor, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    let out_h = self.alloc_agg(&CgTy::DmHandle(elem_ty.clone()));
                    self.emit_memcpy(&out_h.reg, &h_gep, &CgTy::DmHandle(elem_ty));
                    return out_h;
                }
                "go" if !args.is_empty() => {
                    let p_gep = self.fresh_tmp();
                    let pool_ptr = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {p_gep} = getelementptr inbounds nuw %DmPoolCursor, ptr {}, i32 0, i32 0",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {pool_ptr} = load ptr, ptr {p_gep}").unwrap();
                    let target_h = self.emit_expr(&args[0].value, fctx);
                    let cur_opt_ty = CgTy::Option(Box::new(CgTy::PoolCursor(elem_ty.clone())));
                    let out = self.zero_val(&cur_opt_ty);
                    let live = self.fresh_tmp();
                    let ok_lbl = self.fresh_lbl("pcur_go_ok");
                    let done_lbl = self.fresh_lbl("pcur_go_done");
                    writeln!(
                        self.body_ir,
                        "  {live} = call i1 @dm_rt_pool_contains(ptr {pool_ptr}, ptr {})",
                        target_h.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {live}, label %{ok_lbl}, label %{done_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    let op_gep = self.fresh_tmp();
                    let oh_gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {op_gep} = getelementptr inbounds nuw %DmPoolCursor, ptr {}, i32 0, i32 0",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store ptr {pool_ptr}, ptr {op_gep}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {oh_gep} = getelementptr inbounds nuw %DmPoolCursor, ptr {}, i32 0, i32 1",
                        out.reg
                    )
                    .unwrap();
                    self.emit_memcpy(&oh_gep, &target_h.reg, &CgTy::DmHandle(elem_ty));
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    return out;
                }
                _ => {
                    let p_gep = self.fresh_tmp();
                    let pool_ptr = self.fresh_tmp();
                    let h_gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {p_gep} = getelementptr inbounds nuw %DmPoolCursor, ptr {}, i32 0, i32 0",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {pool_ptr} = load ptr, ptr {p_gep}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {h_gep} = getelementptr inbounds nuw %DmPoolCursor, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    let ep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {ep} = call ptr @dm_rt_pool_get_ptr(ptr {pool_ptr}, ptr {h_gep})"
                    )
                    .unwrap();
                    // Auto-deref same-pool `Handle[T]` / `Handle[T]?` struct fields to `PoolCursor[T]?`!
                    if let CgTy::Struct(ref sname) = *elem_ty {
                        if let Some(layout) = self.structs.get(sname).cloned() {
                            if let Some((idx, (_, fty))) = layout
                                .fields
                                .iter()
                                .enumerate()
                                .find(|(_, (n, _))| n == field)
                            {
                                let is_same_pool_handle = match fty {
                                    CgTy::DmHandle(t) => t.as_ref() == elem_ty.as_ref(),
                                    CgTy::Option(inner) => matches!(
                                        inner.as_ref(),
                                        CgTy::DmHandle(t) if t.as_ref() == elem_ty.as_ref()
                                    ),
                                    _ => false,
                                };
                                if is_same_pool_handle {
                                    let lidx = layout.llvm_field_idx(idx);
                                    let fgep = self.fresh_tmp();
                                    writeln!(
                                        self.body_ir,
                                        "  {fgep} = getelementptr inbounds nuw %struct.{sname}, ptr {ep}, i32 0, i32 {lidx}"
                                    )
                                    .unwrap();
                                    let cur_opt_ty =
                                        CgTy::Option(Box::new(CgTy::PoolCursor(elem_ty.clone())));
                                    let out = self.zero_val(&cur_opt_ty);
                                    let live = self.fresh_tmp();
                                    let ok_lbl = self.fresh_lbl("pcur_deref_ok");
                                    let done_lbl = self.fresh_lbl("pcur_deref_done");
                                    writeln!(
                                        self.body_ir,
                                        "  {live} = call i1 @dm_rt_pool_contains(ptr {pool_ptr}, ptr {fgep})"
                                    )
                                    .unwrap();
                                    writeln!(
                                        self.body_ir,
                                        "  br i1 {live}, label %{ok_lbl}, label %{done_lbl}"
                                    )
                                    .unwrap();
                                    writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                                    let op_gep = self.fresh_tmp();
                                    let oh_gep = self.fresh_tmp();
                                    writeln!(
                                        self.body_ir,
                                        "  {op_gep} = getelementptr inbounds nuw %DmPoolCursor, ptr {}, i32 0, i32 0",
                                        out.reg
                                    )
                                    .unwrap();
                                    writeln!(self.body_ir, "  store ptr {pool_ptr}, ptr {op_gep}")
                                        .unwrap();
                                    writeln!(
                                        self.body_ir,
                                        "  {oh_gep} = getelementptr inbounds nuw %DmPoolCursor, ptr {}, i32 0, i32 1",
                                        out.reg
                                    )
                                    .unwrap();
                                    self.emit_memcpy(&oh_gep, &fgep, &CgTy::DmHandle(elem_ty));
                                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                                    return out;
                                }
                            }
                        }
                    }
                    let elem_val = self.load_slot(&LocalSlot {
                        ptr: ep,
                        ty: (*elem_ty).clone(),
                    });
                    return self.emit_field_or_method(elem_val, field, args, block, fctx);
                }
            }
        }

        // 7. Handle[T] fields `.idx` / `.gen`
        if matches!(bval.ty, CgTy::DmHandle(_)) && (field == "idx" || field == "gen") {
            let idx = if field == "idx" { 0 } else { 1 };
            let gep = self.fresh_tmp();
            let t = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds %DmHandle, ptr {}, i32 0, i32 {idx}",
                bval.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  {t} = load i32, ptr {gep}").unwrap();
            if field == "gen" {
                let masked = self.fresh_tmp();
                writeln!(self.body_ir, "  {masked} = and i32 {t}, 1048575").unwrap();
                return Val {
                    reg: masked,
                    ty: CgTy::U32,
                };
            }
            return Val { reg: t, ty: CgTy::U32 };
        }

        // 8. Region methods (`arena.alloc_string(s)`, `arena.used`)
        if matches!(bval.ty, CgTy::DmRegion) {
            let sz = self.opts.target.size_ty();
            match field {
                "alloc_string" if !args.is_empty() => {
                    let sv_raw = self.emit_expr(&args[0].value, fctx);
                    let sv = self.string_to_str(&sv_raw);
                    let out = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_region_alloc_string(ptr {}, ptr {}, ptr {})",
                        out.reg, bval.reg, sv.reg
                    )
                    .unwrap();
                    return out;
                }
                "used" => {
                    let gep = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds nuw {{ ptr, {sz} }}, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {t} = load {sz}, ptr {gep}").unwrap();
                    return self.from_size_val(t);
                }
                _ => {}
            }
        }

        // 8b. Option[T] methods: .some?, .none?, .unwrap_or
        if let CgTy::Option(inner) = bval.ty.clone() {
            match field {
                "some?" | "is_some?" => {
                    return self.emit_option_is_some(&bval);
                }
                "none?" | "is_none?" => {
                    return self.emit_option_is_none(&bval);
                }
                "unwrap_or" if !args.is_empty() => {
                    return self.emit_option_or_result_unwrap_or(bval, &inner, &args[0].value, fctx);
                }
                _ => {}
            }
        }

        // 8c. Result[T, E] methods: .ok?, .err?, .unwrap_or
        if let CgTy::Result(ok, _err) = bval.ty.clone() {
            let res_ll = bval.ty.llvm_name(self.opts.target);
            match field {
                "ok?" | "is_ok?" => {
                    let tag = self.load_tag_i8(&res_ll, &bval.reg);
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = icmp ne i8 {tag}, 0").unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "err?" | "is_err?" => {
                    let tag = self.load_tag_i8(&res_ll, &bval.reg);
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = icmp eq i8 {tag}, 0").unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "unwrap_or" if !args.is_empty() => {
                    return self.emit_option_or_result_unwrap_or(bval, &ok, &args[0].value, fctx);
                }
                _ => {}
            }
        }

        // 8d. Structured concurrency: TaskScope.spawn { ... } and TaskHandle.join / .wait / .await
        if matches!(bval.ty, CgTy::TaskScope) && field == "spawn" {
            if let Some(blk) = block {
                return self.emit_task_spawn(args, blk, fctx);
            }
        }
        if let CgTy::TaskHandle(res_ty) = bval.ty.clone() {
            if matches!(field, "join" | "wait" | "await") {
                let g0 = self.fresh_tmp();
                let tptr_slot = self.fresh_tmp();
                let g1 = self.fresh_tmp();
                let env_ptr = self.fresh_tmp();
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {g0} = getelementptr inbounds {{ ptr, ptr }}, ptr {}, i32 0, i32 0",
                    bval.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {tptr_slot} = load ptr, ptr {g0}").unwrap();
                writeln!(
                    self.body_ir,
                    "  {g1} = getelementptr inbounds {{ ptr, ptr }}, ptr {}, i32 0, i32 1",
                    bval.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {env_ptr} = load ptr, ptr {g1}").unwrap();
                writeln!(self.body_ir, "  {t} = load ptr, ptr {tptr_slot}").unwrap();
                writeln!(self.body_ir, "  call void @dm_task_join(ptr {t})").unwrap();
                writeln!(self.body_ir, "  store ptr null, ptr {tptr_slot}").unwrap();
                if matches!(res_ty.as_ref(), CgTy::Void) {
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                if res_ty.is_aggregate() {
                    let out = self.alloc_agg(&res_ty);
                    self.emit_memcpy(&out.reg, &env_ptr, &res_ty);
                    return out;
                } else {
                    let r = self.fresh_tmp();
                    let lt = res_ty.llvm_name(self.opts.target);
                    writeln!(self.body_ir, "  {r} = load {lt}, ptr {env_ptr}").unwrap();
                    return Val {
                        reg: r,
                        ty: *res_ty,
                    };
                }
            }
        }

        // 9. Struct field read OR method call on struct
        if let CgTy::Struct(sname) = bval.ty.clone() {
            if let Some((bmod, bmdecl, bsubst)) = self.find_block_method(&sname, field) {
                return self.emit_inline_yield_call(
                    &bmdecl,
                    Some((bval.reg, CgTy::Struct(sname))),
                    &[],
                    args,
                    block,
                    &bsubst,
                    &bmod,
                    fctx,
                );
            }
            if let Some(meta) = self
                .method_metas
                .get(&(sname.clone(), field.to_string()))
                .cloned()
                .or_else(|| self.ensure_generic_method(&sname, field))
                .or_else(|| {
                    let is_map = sname == "Map"
                        || self
                            .struct_generics_origin
                            .get(&sname)
                            .is_some_and(|(orig, _)| orig == "Map");
                    if is_map {
                        let alias = match field {
                            "contains?" => Some("has?"),
                            "remove!" => Some("delete!"),
                            _ => None,
                        };
                        alias.and_then(|a| {
                            self.method_metas
                                .get(&(sname.clone(), a.to_string()))
                                .cloned()
                                .or_else(|| self.ensure_generic_method(&sname, a))
                        })
                    } else {
                        None
                    }
                })
            {
                return self.emit_direct_call_with_block(&meta, Some(&bval.reg), args, block, fctx);
            }
            if let Some(layout) = self.structs.get(&sname).cloned() {
                if let Some((idx, (_, fty))) = layout
                    .fields
                    .iter()
                    .enumerate()
                    .find(|(_, (n, _))| n == field)
                {
                    let lidx = layout.llvm_field_idx(idx);
                    let gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds nuw %struct.{sname}, ptr {}, i32 0, i32 {lidx}",
                        bval.reg
                    )
                    .unwrap();
                    if layout.packed && !fty.is_aggregate() {
                        let lt = fty.llvm_name(self.opts.target);
                        let t = self.fresh_tmp();
                        writeln!(self.body_ir, "  {t} = load {lt}, ptr {gep}, align 1").unwrap();
                        return Val {
                            reg: t,
                            ty: fty.clone(),
                        };
                    }
                    let range_md = self.struct_field_range_md(&sname, field, fty, fctx);
                    return self.load_slot_with_range(
                        &LocalSlot {
                            ptr: gep,
                            ty: fty.clone(),
                        },
                        range_md,
                    );
                }
            }
            let msg = if field == "clone" {
                format!(
                    "codegen error: cannot lower `.clone` on struct `{sname}` (no `clone` method defined)"
                )
            } else {
                format!("codegen error: unresolved field or method `{field}` on struct `{sname}`")
            };
            self.errors.push(Diagnostic::new(msg, Span::default()).with_code("C0002"));
            return Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            };
        }

        // 9b. Methods defined on Enum / PayloadEnum types
        if let CgTy::Enum(ename) | CgTy::PayloadEnum(ename) = bval.ty.clone() {
            if let Some((bmod, bmdecl, bsubst)) = self.find_block_method(&ename, field) {
                let self_ptr = if bval.ty.is_aggregate() {
                    bval.reg.clone()
                } else {
                    self.store_to_slot(&bval).ptr
                };
                return self.emit_inline_yield_call(
                    &bmdecl,
                    Some((self_ptr, bval.ty)),
                    &[],
                    args,
                    block,
                    &bsubst,
                    &bmod,
                    fctx,
                );
            }
            if let Some(meta) = self
                .method_metas
                .get(&(ename.clone(), field.to_string()))
                .cloned()
                .or_else(|| self.ensure_generic_method(&ename, field))
            {
                let self_ptr = if bval.ty.is_aggregate() {
                    bval.reg.clone()
                } else {
                    self.store_to_slot(&bval).ptr
                };
                return self.emit_direct_call_with_block(&meta, Some(&self_ptr), args, block, fctx);
            }
            let msg = if field == "clone" {
                format!(
                    "codegen error: cannot lower `.clone` on enum `{ename}` (no `clone` method defined)"
                )
            } else {
                format!("codegen error: unresolved method `{field}` on enum `{ename}`")
            };
            self.errors.push(Diagnostic::new(msg, Span::default()).with_code("C0002"));
            return Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            };
        }

        // 10. Trait / impl / extend methods defined on primitive or builtin types
        if let Some(prim_name) = Self::cgty_builtin_name(&bval.ty) {
            if let Some((bmod, bmdecl, bsubst)) = self.find_block_method(prim_name, field) {
                let self_ptr = if bval.ty.is_aggregate() {
                    bval.reg.clone()
                } else {
                    self.store_to_slot(&bval).ptr
                };
                return self.emit_inline_yield_call(
                    &bmdecl,
                    Some((self_ptr, bval.ty)),
                    &[],
                    args,
                    block,
                    &bsubst,
                    &bmod,
                    fctx,
                );
            }
            let found = self
                .method_metas
                .get(&(prim_name.to_string(), field.to_string()))
                .cloned()
                .or_else(|| {
                    if prim_name == "String" {
                        self.method_metas
                            .get(&("StrView".to_string(), field.to_string()))
                            .cloned()
                    } else {
                        None
                    }
                });
            if let Some(meta) = found {
                let self_ptr = if bval.ty.is_aggregate() {
                    if meta.is_method_of.as_deref() == Some("StrView")
                        && matches!(bval.ty, CgTy::DmString)
                    {
                        self.string_to_str(&bval).reg
                    } else {
                        bval.reg.clone()
                    }
                } else {
                    self.store_to_slot(&bval).ptr
                };
                return self.emit_direct_call_with_block(&meta, Some(&self_ptr), args, block, fctx);
            }

            // 10b. Standalone built-in fallbacks for core prelude trait methods on primitives & strings
            // (enables generic `#[derive(...)]` structs like `Box2[Int64]` / `Box2[String]` even without `import std.prelude`).
            match field {
                "clone" if !bval.ty.is_aggregate() || matches!(bval.ty, CgTy::DmStr | CgTy::DmBytes) => {
                    return bval;
                }
                "equals?" if !args.is_empty() => {
                    let rv = self.emit_expr(&args[0].value, fctx);
                    return self.emit_binop(BinOp::Eq, bval, rv);
                }
                "compare" if !args.is_empty() => {
                    let rv = self.emit_expr(&args[0].value, fctx);
                    let lt = self.emit_binop(BinOp::Lt, bval.clone(), rv.clone());
                    let gt = self.emit_binop(BinOp::Gt, bval, rv);
                    let lt_val = self.fresh_tmp();
                    let res = self.fresh_tmp();
                    writeln!(self.body_ir, "  {lt_val} = select i1 {}, i64 -1, i64 0", lt.reg)
                        .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {res} = select i1 {}, i64 1, i64 {lt_val}",
                        gt.reg
                    )
                    .unwrap();
                    return Val {
                        reg: res,
                        ty: CgTy::I64,
                    };
                }
                "to_s" => {
                    let out = self.alloc_agg(&CgTy::DmString);
                    self.emit_string_new(&out.reg);
                    self.emit_string_push_val(&out.reg, bval, fctx);
                    return out;
                }
                "inspect" => {
                    let out = self.alloc_agg(&CgTy::DmString);
                    self.emit_string_new(&out.reg);
                    if matches!(bval.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes) {
                        let q = self.make_static_str("\"");
                        writeln!(
                            self.body_ir,
                            "  call void @dm_rt_string_push_str(ptr {}, ptr {})",
                            out.reg, q.reg
                        )
                        .unwrap();
                        self.emit_string_push_val(&out.reg, bval, fctx);
                        writeln!(
                            self.body_ir,
                            "  call void @dm_rt_string_push_str(ptr {}, ptr {})",
                            out.reg, q.reg
                        )
                        .unwrap();
                    } else {
                        self.emit_string_push_val(&out.reg, bval, fctx);
                    }
                    return out;
                }
                "hash64" if bval.ty.is_int() || matches!(bval.ty, CgTy::I1 | CgTy::Char) => {
                    let uv = self.coerce_val(bval, &CgTy::U64);
                    let s1 = self.fresh_tmp();
                    let x1 = self.fresh_tmp();
                    let m1 = self.fresh_tmp();
                    writeln!(self.body_ir, "  {s1} = lshr i64 {}, 30", uv.reg).unwrap();
                    writeln!(self.body_ir, "  {x1} = xor i64 {}, {s1}", uv.reg).unwrap();
                    writeln!(self.body_ir, "  {m1} = mul i64 {x1}, -4658895280553007687").unwrap();
                    return Val {
                        reg: m1,
                        ty: CgTy::U64,
                    };
                }
                _ => {}
            }
        }

        if field == "clone" {
            self.errors.push(
                Diagnostic::new(
                    format!(
                        "codegen error: cannot lower `.clone` on type `{:?}` (no `clone` implementation)",
                        bval.ty
                    ),
                    Span::default(),
                )
                .with_code("C0002"),
            );
        } else if bval.ty.is_int() {
            self.errors.push(
                Diagnostic::new(
                    format!(
                        "codegen error: unresolved method `{field}` on integer type `{:?}`",
                        bval.ty
                    ),
                    Span::default(),
                )
                .with_code("C0002"),
            );
        }

        Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        }
    }

    /// Extracts an inline `Block` either from a trailing `do |...| ... end` block OR from a
    /// scoped lambda argument (`arr.filter(|x| x > threshold)`), allowing zero-heap read-only
    /// captures of enclosing local variables inside iterator loops.
    fn block_or_lambda_arg(block: Option<&Block>, args: &[Arg], arg_idx: usize) -> Option<Block> {
        if let Some(b) = block {
            return Some(b.clone());
        }
        let arg = args.get(arg_idx)?;
        if let ExprKind::Lambda {
            params,
            body,
            block_body,
            ..
        } = &arg.value.kind
        {
            let stmts = match block_body {
                Some(stmts) => stmts.clone(),
                None => vec![Stmt {
                    attrs: Vec::new(),
                    kind: StmtKind::Expr((**body).clone()),
                    span: body.span,
                }],
            };
            return Some(Block {
                params: params.clone(),
                body: stmts,
                span: arg.value.span,
            });
        }
        None
    }
}
