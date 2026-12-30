use std::collections::HashMap;
use std::fmt::Write as _;

use demantoid_ast::*;

use crate::*;
use crate::gpu_codegen;

impl LlvmCodegen {
    pub(crate) fn emit_simd_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        let fmf = self.fmf();
        match method {
            "add_f64x4" | "sub_f64x4" | "mul_f64x4" | "min_f64x4" | "max_f64x4"
                if args.len() >= 2 =>
            {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vr = self.fresh_tmp();
                let out = self.alloc_agg(&CgTy::FixedArray(Box::new(CgTy::F64), 4));
                writeln!(self.body_ir, "  {va} = load <4 x double>, ptr {}, align 8", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x double>, ptr {}, align 8", b.reg).unwrap();
                match method {
                    "add_f64x4" => writeln!(self.body_ir, "  {vr} = fadd {fmf}<4 x double> {va}, {vb}").unwrap(),
                    "sub_f64x4" => writeln!(self.body_ir, "  {vr} = fsub {fmf}<4 x double> {va}, {vb}").unwrap(),
                    "mul_f64x4" => writeln!(self.body_ir, "  {vr} = fmul {fmf}<4 x double> {va}, {vb}").unwrap(),
                    "min_f64x4" => writeln!(self.body_ir, "  {vr} = call <4 x double> @llvm.minnum.v4f64(<4 x double> {va}, <4 x double> {vb})").unwrap(),
                    _ => writeln!(self.body_ir, "  {vr} = call <4 x double> @llvm.maxnum.v4f64(<4 x double> {va}, <4 x double> {vb})").unwrap(),
                }
                writeln!(self.body_ir, "  store <4 x double> {vr}, ptr {}, align 8", out.reg).unwrap();
                self.stats.intrinsics_lowered += 1;
                out
            }
            "fma_f64x4" if args.len() >= 3 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let c = self.emit_expr(&args[2].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vc = self.fresh_tmp();
                let vr = self.fresh_tmp();
                let out = self.alloc_agg(&CgTy::FixedArray(Box::new(CgTy::F64), 4));
                writeln!(self.body_ir, "  {va} = load <4 x double>, ptr {}, align 8", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x double>, ptr {}, align 8", b.reg).unwrap();
                writeln!(self.body_ir, "  {vc} = load <4 x double>, ptr {}, align 8", c.reg).unwrap();
                writeln!(self.body_ir, "  {vr} = call <4 x double> @llvm.fma.v4f64(<4 x double> {va}, <4 x double> {vb}, <4 x double> {vc})").unwrap();
                writeln!(self.body_ir, "  store <4 x double> {vr}, ptr {}, align 8", out.reg).unwrap();
                self.stats.intrinsics_lowered += 1;
                out
            }
            "hsum_f64x4" if !args.is_empty() => {
                let a = self.emit_expr(&args[0].value, fctx);
                let va = self.fresh_tmp();
                let r = self.fresh_tmp();
                writeln!(self.body_ir, "  {va} = load <4 x double>, ptr {}, align 8", a.reg).unwrap();
                writeln!(self.body_ir, "  {r} = call {fmf}double @llvm.vector.reduce.fadd.v4f64(double -0.0, <4 x double> {va})").unwrap();
                self.stats.intrinsics_lowered += 1;
                Val { reg: r, ty: CgTy::F64 }
            }
            "dot_f64x4" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vm = self.fresh_tmp();
                let r = self.fresh_tmp();
                writeln!(self.body_ir, "  {va} = load <4 x double>, ptr {}, align 8", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x double>, ptr {}, align 8", b.reg).unwrap();
                writeln!(self.body_ir, "  {vm} = fmul {fmf}<4 x double> {va}, {vb}").unwrap();
                writeln!(self.body_ir, "  {r} = call {fmf}double @llvm.vector.reduce.fadd.v4f64(double -0.0, <4 x double> {vm})").unwrap();
                self.stats.intrinsics_lowered += 1;
                Val { reg: r, ty: CgTy::F64 }
            }
            "add_f32x4" | "sub_f32x4" | "mul_f32x4" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vr = self.fresh_tmp();
                let out = self.alloc_agg(&CgTy::FixedArray(Box::new(CgTy::F32), 4));
                writeln!(self.body_ir, "  {va} = load <4 x float>, ptr {}, align 4", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x float>, ptr {}, align 4", b.reg).unwrap();
                let op = match method { "add_f32x4" => "fadd", "sub_f32x4" => "fsub", _ => "fmul" };
                writeln!(self.body_ir, "  {vr} = {op} {fmf}<4 x float> {va}, {vb}").unwrap();
                writeln!(self.body_ir, "  store <4 x float> {vr}, ptr {}, align 4", out.reg).unwrap();
                self.stats.intrinsics_lowered += 1;
                out
            }
            "fma_f32x4" if args.len() >= 3 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let c = self.emit_expr(&args[2].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vc = self.fresh_tmp();
                let vr = self.fresh_tmp();
                let out = self.alloc_agg(&CgTy::FixedArray(Box::new(CgTy::F32), 4));
                writeln!(self.body_ir, "  {va} = load <4 x float>, ptr {}, align 4", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x float>, ptr {}, align 4", b.reg).unwrap();
                writeln!(self.body_ir, "  {vc} = load <4 x float>, ptr {}, align 4", c.reg).unwrap();
                writeln!(self.body_ir, "  {vr} = call <4 x float> @llvm.fma.v4f32(<4 x float> {va}, <4 x float> {vb}, <4 x float> {vc})").unwrap();
                writeln!(self.body_ir, "  store <4 x float> {vr}, ptr {}, align 4", out.reg).unwrap();
                self.stats.intrinsics_lowered += 1;
                out
            }
            "hsum_f32x4" if !args.is_empty() => {
                let a = self.emit_expr(&args[0].value, fctx);
                let va = self.fresh_tmp();
                let r = self.fresh_tmp();
                writeln!(self.body_ir, "  {va} = load <4 x float>, ptr {}, align 4", a.reg).unwrap();
                writeln!(self.body_ir, "  {r} = call {fmf}float @llvm.vector.reduce.fadd.v4f32(float -0.0, <4 x float> {va})").unwrap();
                self.stats.intrinsics_lowered += 1;
                Val { reg: r, ty: CgTy::F32 }
            }
            "dot_f32x4" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vm = self.fresh_tmp();
                let r = self.fresh_tmp();
                writeln!(self.body_ir, "  {va} = load <4 x float>, ptr {}, align 4", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x float>, ptr {}, align 4", b.reg).unwrap();
                writeln!(self.body_ir, "  {vm} = fmul {fmf}<4 x float> {va}, {vb}").unwrap();
                writeln!(self.body_ir, "  {r} = call {fmf}float @llvm.vector.reduce.fadd.v4f32(float -0.0, <4 x float> {vm})").unwrap();
                self.stats.intrinsics_lowered += 1;
                Val { reg: r, ty: CgTy::F32 }
            }
            "add_i32x4" | "sub_i32x4" | "mul_i32x4" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vr = self.fresh_tmp();
                let out = self.alloc_agg(&CgTy::FixedArray(Box::new(CgTy::I32), 4));
                writeln!(self.body_ir, "  {va} = load <4 x i32>, ptr {}, align 4", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x i32>, ptr {}, align 4", b.reg).unwrap();
                let op = match method { "add_i32x4" => "add", "sub_i32x4" => "sub", _ => "mul" };
                writeln!(self.body_ir, "  {vr} = {op} <4 x i32> {va}, {vb}").unwrap();
                writeln!(self.body_ir, "  store <4 x i32> {vr}, ptr {}, align 4", out.reg).unwrap();
                self.stats.intrinsics_lowered += 1;
                out
            }
            "hsum_i32x4" if !args.is_empty() => {
                let a = self.emit_expr(&args[0].value, fctx);
                let va = self.fresh_tmp();
                let r = self.fresh_tmp();
                writeln!(self.body_ir, "  {va} = load <4 x i32>, ptr {}, align 4", a.reg).unwrap();
                writeln!(self.body_ir, "  {r} = call i32 @llvm.vector.reduce.add.v4i32(<4 x i32> {va})").unwrap();
                self.stats.intrinsics_lowered += 1;
                Val { reg: r, ty: CgTy::I32 }
            }
            "add_u8x16" | "xor_u8x16" | "min_u8x16" | "max_u8x16" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vr = self.fresh_tmp();
                let out = self.alloc_agg(&CgTy::FixedArray(Box::new(CgTy::U8), 16));
                writeln!(self.body_ir, "  {va} = load <16 x i8>, ptr {}, align 1", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <16 x i8>, ptr {}, align 1", b.reg).unwrap();
                match method {
                    "add_u8x16" => writeln!(self.body_ir, "  {vr} = add <16 x i8> {va}, {vb}").unwrap(),
                    "xor_u8x16" => writeln!(self.body_ir, "  {vr} = xor <16 x i8> {va}, {vb}").unwrap(),
                    "min_u8x16" => writeln!(self.body_ir, "  {vr} = call <16 x i8> @llvm.umin.v16i8(<16 x i8> {va}, <16 x i8> {vb})").unwrap(),
                    _ => writeln!(self.body_ir, "  {vr} = call <16 x i8> @llvm.umax.v16i8(<16 x i8> {va}, <16 x i8> {vb})").unwrap(),
                }
                writeln!(self.body_ir, "  store <16 x i8> {vr}, ptr {}, align 1", out.reg).unwrap();
                self.stats.intrinsics_lowered += 1;
                out
            }
            _ => Val { reg: "0".to_string(), ty: CgTy::I64 },
        }
    }

    pub(crate) fn emit_clock_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        if let Some(v) = self.try_emit_mocked_clock_call(method, fctx) {
            return v;
        }
        match method {
            "now_ms" => {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i64 @dm_rt_time_now_ms()").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I64,
                }
            }
            "monotonic_ns" => {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i64 @dm_rt_time_monotonic_ns()").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I64,
                }
            }
            "sleep_ms" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let ms = self.coerce_val(v, &CgTy::I64);
                let ns = self.fresh_tmp();
                writeln!(self.body_ir, "  {ns} = mul i64 {}, 1000000", ms.reg).unwrap();
                writeln!(self.body_ir, "  call void @dm_rt_sleep_ns(i64 {ns})").unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "sleep_ns" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let ns = self.coerce_val(v, &CgTy::I64);
                writeln!(self.body_ir, "  call void @dm_rt_sleep_ns(i64 {})", ns.reg).unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            },
        }
    }

    pub(crate) fn emit_target_call(&mut self, method: &str) -> Val {
        let spec = self.opts.target_spec();
        match method {
            "os" => self.make_static_str(spec.os.as_str()),
            "arch" => self.make_static_str(spec.arch.as_cfg_str()),
            "family" => self.make_static_str(spec.family()),
            "is_unix?" => Val {
                reg: if spec.os.is_unix() { "1" } else { "0" }.to_string(),
                ty: CgTy::I1,
            },
            "is_windows?" => Val {
                reg: if spec.os.is_windows() { "1" } else { "0" }.to_string(),
                ty: CgTy::I1,
            },
            "is_wasm?" => Val {
                reg: if spec.is_wasm() { "1" } else { "0" }.to_string(),
                ty: CgTy::I1,
            },
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            },
        }
    }

    pub(crate) fn emit_addr_arg_to_ptr(&mut self, arg: &Expr, fctx: &mut FnEmitCtx) -> String {
        let v = self.emit_expr(arg, fctx);
        if matches!(v.ty, CgTy::RawPtr | CgTy::Fn { .. }) {
            v.reg
        } else {
            let sz_cgty = if self.opts.target.is_64bit() {
                CgTy::U64
            } else {
                CgTy::U32
            };
            let iv = self.coerce_val(v, &sz_cgty);
            let sz_ll = self.opts.target.size_ty();
            let p = self.fresh_tmp();
            writeln!(self.body_ir, "  {p} = inttoptr {sz_ll} {} to ptr", iv.reg).unwrap();
            p
        }
    }

    pub(crate) fn emit_mem_call(
        &mut self,
        method: &str,
        type_args: &[TypeArg],
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        match method {
            "linker_symbol" if !args.is_empty() => {
                if let ExprKind::StringLit(sym) = &args[0].value.kind {
                    self.declare_intrinsic(&format!("@{sym} = external global i8"));
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = ptrtoint ptr @{sym} to i64").unwrap();
                    Val {
                        reg: t,
                        ty: CgTy::U64,
                    }
                } else {
                    Val {
                        reg: "0".to_string(),
                        ty: CgTy::U64,
                    }
                }
            }
            "volatile_read_u8" if !args.is_empty() => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = load volatile i8, ptr {p}, align 1").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::U8,
                }
            }
            "volatile_read_u16" if !args.is_empty() => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = load volatile i16, ptr {p}, align 2").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::U16,
                }
            }
            "volatile_read_u32" if !args.is_empty() => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = load volatile i32, ptr {p}, align 4").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::U32,
                }
            }
            "volatile_read_u64" if !args.is_empty() => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let t = self.fresh_tmp();
                let align = self.opts.target_spec().i64_align();
                writeln!(
                    self.body_ir,
                    "  {t} = load volatile i64, ptr {p}, align {align}"
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::U64,
                }
            }
            "read_f64" if !args.is_empty() => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = load double, ptr {p}, align 8").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::F64,
                }
            }
            "write_f64" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let v = self.emit_expr(&args[1].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                writeln!(
                    self.body_ir,
                    "  store double {}, ptr {p}, align 8",
                    fv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "volatile_write_u8" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::U8);
                writeln!(
                    self.body_ir,
                    "  store volatile i8 {}, ptr {p}, align 1",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "volatile_write_u16" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::U16);
                writeln!(
                    self.body_ir,
                    "  store volatile i16 {}, ptr {p}, align 2",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "volatile_write_u32" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::U32);
                writeln!(
                    self.body_ir,
                    "  store volatile i32 {}, ptr {p}, align 4",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "volatile_write_u64" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::U64);
                let align = self.opts.target_spec().i64_align();
                writeln!(
                    self.body_ir,
                    "  store volatile i64 {}, ptr {p}, align {align}",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "compiler_fence" => {
                writeln!(self.body_ir, "  fence syncscope(\"singlethread\") seq_cst").unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "memory_fence" => {
                writeln!(self.body_ir, "  fence seq_cst").unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "volatile_zero" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let len_v = self.emit_expr(&args[1].value, fctx);
                let sz_cgty = if self.opts.target.is_64bit() {
                    CgTy::U64
                } else {
                    CgTy::U32
                };
                let len_c = self.coerce_val(len_v, &sz_cgty);
                let sz_ll = self.opts.target.size_ty();
                writeln!(
                    self.body_ir,
                    "  call void @llvm.memset.p0.{sz_ll}(ptr {p}, i8 0, {sz_ll} {}, i1 true)",
                    len_c.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "size_of" => {
                let sz = type_args
                    .first()
                    .and_then(|ta| match ta {
                        TypeArg::Type(te) => Some(self.lower_type(te, &fctx.subst)),
                        TypeArg::ConstExpr(e) => match &e.kind {
                            ExprKind::Ident(n) => Self::simd_vec_alias_cgty(n),
                            _ => None,
                        },
                    })
                    .map(|ct| ct.byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums))
                    .unwrap_or(0);
                Val {
                    reg: sz.to_string(),
                    ty: CgTy::U64,
                }
            }
            "align_of" => {
                let al = type_args
                    .first()
                    .and_then(|ta| match ta {
                        TypeArg::Type(te) => Some(self.lower_type(te, &fctx.subst)),
                        TypeArg::ConstExpr(e) => match &e.kind {
                            ExprKind::Ident(n) => Self::simd_vec_alias_cgty(n),
                            _ => None,
                        },
                    })
                    .map(|ct| ct.align_of(self.opts.target_spec(), &self.structs, &self.payload_enums))
                    .unwrap_or(1);
                Val {
                    reg: al.to_string(),
                    ty: CgTy::U64,
                }
            }
            "offset_of" => {
                let field_name = if type_args.len() >= 2 {
                    match &type_args[1] {
                        TypeArg::ConstExpr(e) => match &e.kind {
                            ExprKind::Symbol(s) | ExprKind::StringLit(s) => Some(s.clone()),
                            _ => None,
                        },
                        _ => None,
                    }
                } else {
                    args.first().and_then(|a| match &a.value.kind {
                        ExprKind::Symbol(s) | ExprKind::StringLit(s) => Some(s.clone()),
                        _ => None,
                    })
                };
                let offset = type_args
                    .first()
                    .and_then(|ta| match ta {
                        TypeArg::Type(te) => Some(self.lower_type(te, &fctx.subst)),
                        _ => None,
                    })
                    .and_then(|ct| match ct {
                        CgTy::Struct(sname) => {
                            let fname = field_name.as_deref()?;
                            let layout = self.structs.get(&sname)?;
                            let idx = layout.fields.iter().position(|(f, _)| f == fname)?;
                            layout.field_offsets.get(idx).copied()
                        }
                        _ => None,
                    });
                match offset {
                    Some(off) => Val {
                        reg: off.to_string(),
                        ty: CgTy::U64,
                    },
                    None => {
                        self.errors.push(
                            Diagnostic::new(
                                "codegen error: `Mem.offset_of` could not resolve struct field offset",
                                Span::default(),
                            )
                            .with_code("C0002"),
                        );
                        Val {
                            reg: "0".to_string(),
                            ty: CgTy::U64,
                        }
                    }
                }
            }
            "addr_of" if !args.is_empty() => {
                let inner = match &args[0].value.kind {
                    ExprKind::Unary {
                        op: UnaryOp::Mut,
                        expr,
                    } => expr.as_ref(),
                    _ => &args[0].value,
                };
                if let Some((ptr, _)) = self.emit_lvalue_ptr(inner, fctx) {
                    Val {
                        reg: ptr,
                        ty: CgTy::RawPtr,
                    }
                } else {
                    let v = self.emit_expr(inner, fctx);
                    let slot = self.store_to_slot(&v);
                    Val {
                        reg: slot.ptr,
                        ty: CgTy::RawPtr,
                    }
                }
            }
            "prefetch_read" | "prefetch_write" if !args.is_empty() => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let loc = args
                    .get(1)
                    .and_then(|a| self.eval_const_i64(&a.value))
                    .unwrap_or(3)
                    .clamp(0, 3);
                let rw = if method == "prefetch_write" { 1 } else { 0 };
                self.declare_intrinsic(
                    "declare void @llvm.prefetch.p0(ptr nocapture readonly, i32 immarg, i32 immarg, i32 immarg)",
                );
                writeln!(
                    self.body_ir,
                    "  call void @llvm.prefetch.p0(ptr {p}, i32 {rw}, i32 {loc}, i32 1)"
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "stream_store_u64" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::U64);
                let md = self.nontemporal_md();
                writeln!(
                    self.body_ir,
                    "  store i64 {}, ptr {p}, align 8, !nontemporal !{md}",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "stream_store_u128" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::U128);
                let md = self.nontemporal_md();
                writeln!(
                    self.body_ir,
                    "  store i128 {}, ptr {p}, align 16, !nontemporal !{md}",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "stream_copy!" if args.len() >= 3 => {
                let dst = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let src = self.emit_addr_arg_to_ptr(&args[1].value, fctx);
                let len_v = self.emit_expr(&args[2].value, fctx);
                let len_sz = self.coerce_size(len_v);
                let sz = self.opts.target.size_ty();
                writeln!(
                    self.body_ir,
                    "  call void @dm_mem_stream_copy(ptr {dst}, ptr {src}, {sz} {})",
                    len_sz.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            },
        }
    }

    pub(crate) fn emit_dispatch_gpu(
        &mut self,
        arms: &[GpuDispatchArm],
        fallback: &[Stmt],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let mask_reg = self.fresh_tmp();
        writeln!(self.body_ir, "  {mask_reg} = call i64 @dm_gpu_capability_mask()").unwrap();

        let mut res_ty = fctx.expected_ty.clone().unwrap_or(CgTy::Void);
        if matches!(res_ty, CgTy::Void) {
            let mut env_types = HashMap::new();
            for (k, v) in &fctx.locals {
                env_types.insert(k.clone(), v.ty.clone());
            }
            for stmts in std::iter::once(fallback).chain(arms.iter().map(|a| a.body.as_slice())) {
                if let Some(Stmt {
                    kind: StmtKind::Expr(e),
                    ..
                }) = stmts.last()
                {
                    if let Some(t) =
                        self.infer_expr_cgty(e, &env_types, &fctx.subst, fctx.owner.as_deref())
                    {
                        if !matches!(t, CgTy::Void) {
                            res_ty = t;
                            break;
                        }
                    }
                }
            }
        }
        let has_res = !matches!(res_ty, CgTy::Void);
        let res_slot = if has_res {
            let zv = self.zero_val(&res_ty);
            Some(self.alloc_and_init_slot(&zv))
        } else {
            None
        };
        let end_lbl = self.fresh_lbl("dgpu_end");

        for arm in arms {
            let mut req_mask: u64 = 0;
            for cap in &arm.capabilities {
                if let Some(bit) = gpu_capability_bit(cap) {
                    req_mask |= bit;
                }
            }
            let arm_lbl = self.fresh_lbl("dgpu_arm");
            let next_lbl = self.fresh_lbl("dgpu_next");
            let masked = self.fresh_tmp();
            let cond = self.fresh_tmp();
            writeln!(self.body_ir, "  {masked} = and i64 {mask_reg}, {}", req_mask as i64).unwrap();
            writeln!(self.body_ir, "  {cond} = icmp eq i64 {masked}, {}", req_mask as i64).unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {cond}, label %{arm_lbl}, label %{next_lbl}"
            )
            .unwrap();

            writeln!(self.body_ir, "{arm_lbl}:").unwrap();
            fctx.terminated = false;
            let mut arm_val = Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            };
            for (si, s) in arm.body.iter().enumerate() {
                if si + 1 == arm.body.len() {
                    if let StmtKind::Expr(e) = &s.kind {
                        arm_val = self.emit_expr(e, fctx);
                        continue;
                    }
                }
                self.emit_stmt(s, fctx);
            }
            if !fctx.terminated {
                if let Some(ref rs) = res_slot {
                    let cv = self.coerce_val(arm_val, &res_ty);
                    self.store_into_ptr(&rs.ptr, &cv);
                }
                writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
            }
            fctx.terminated = false;
            writeln!(self.body_ir, "{next_lbl}:").unwrap();
        }

        let mut fb_val = Val {
            reg: "0".to_string(),
            ty: CgTy::Void,
        };
        for (si, s) in fallback.iter().enumerate() {
            if si + 1 == fallback.len() {
                if let StmtKind::Expr(e) = &s.kind {
                    fb_val = self.emit_expr(e, fctx);
                    continue;
                }
            }
            self.emit_stmt(s, fctx);
        }
        if !fctx.terminated {
            if let Some(ref rs) = res_slot {
                let cv = self.coerce_val(fb_val, &res_ty);
                self.store_into_ptr(&rs.ptr, &cv);
            }
            writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{end_lbl}:").unwrap();

        if let Some(rs) = res_slot {
            self.load_slot(&rs)
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        }
    }

    pub(crate) fn emit_gpu_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "available?" => {
                let r = self.fresh_tmp();
                let b = self.fresh_tmp();
                writeln!(self.body_ir, "  {r} = call i64 @dm_gpu_available()").unwrap();
                writeln!(self.body_ir, "  {b} = icmp ne i64 {r}, 0").unwrap();
                Val { reg: b, ty: CgTy::I1 }
            }
            "device_count" => {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i64 @dm_gpu_device_count()").unwrap();
                Val { reg: t, ty: CgTy::I64 }
            }
            "backend_kind" => {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i64 @dm_gpu_backend_kind()").unwrap();
                Val { reg: t, ty: CgTy::I64 }
            }
            "capability_mask" => {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i64 @dm_gpu_capability_mask()").unwrap();
                Val { reg: t, ty: CgTy::U64 }
            }
            "has_capability?" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let sv = self.string_to_str(&v);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call zeroext i1 @dm_gpu_has_capability(ptr {})",
                    sv.reg
                )
                .unwrap();
                self.drop_if_fresh_temp_string(&args[0].value, &v, fctx);
                Val { reg: t, ty: CgTy::I1 }
            }
            "device_name" => {
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(self.body_ir, "  call void @dm_gpu_device_name(ptr {})", out.reg).unwrap();
                out
            }
            "backend_name" => {
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(self.body_ir, "  call void @dm_gpu_backend_name(ptr {})", out.reg).unwrap();
                out
            }
            "vram_bytes" => {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i64 @dm_gpu_vram_bytes()").unwrap();
                Val { reg: t, ty: CgTy::U64 }
            }
            "subgroup_size" => {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i64 @dm_gpu_subgroup_size()").unwrap();
                Val { reg: t, ty: CgTy::I64 }
            }
            "alloc_bytes" if !args.is_empty() => {
                let n = self.emit_expr(&args[0].value, fctx);
                let n64 = self.coerce_val(n, &CgTy::I64);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call ptr @dm_gpu_alloc(i64 {})", n64.reg).unwrap();
                Val { reg: t, ty: CgTy::RawPtr }
            }
            "free!" if !args.is_empty() => {
                let p = self.emit_expr(&args[0].value, fctx);
                let pp = self.coerce_val(p, &CgTy::RawPtr);
                writeln!(self.body_ir, "  call void @dm_gpu_free(ptr {})", pp.reg).unwrap();
                Val { reg: "0".into(), ty: CgTy::Void }
            }
            "copy_h2d!" if args.len() >= 3 => {
                let d = self.emit_expr(&args[0].value, fctx);
                let s = self.emit_expr(&args[1].value, fctx);
                let n = self.emit_expr(&args[2].value, fctx);
                let dp = self.coerce_val(d, &CgTy::RawPtr);
                let sp = self.coerce_val(s, &CgTy::RawPtr);
                let n64 = self.coerce_val(n, &CgTy::I64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_gpu_copy_h2d(ptr {}, ptr {}, i64 {})",
                    dp.reg, sp.reg, n64.reg
                )
                .unwrap();
                Val { reg: "0".into(), ty: CgTy::Void }
            }
            "copy_d2h!" if args.len() >= 3 => {
                let d = self.emit_expr(&args[0].value, fctx);
                let s = self.emit_expr(&args[1].value, fctx);
                let n = self.emit_expr(&args[2].value, fctx);
                let dp = self.coerce_val(d, &CgTy::RawPtr);
                let sp = self.coerce_val(s, &CgTy::RawPtr);
                let n64 = self.coerce_val(n, &CgTy::I64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_gpu_copy_d2h(ptr {}, ptr {}, i64 {})",
                    dp.reg, sp.reg, n64.reg
                )
                .unwrap();
                Val { reg: "0".into(), ty: CgTy::Void }
            }
            "copy_d2d!" if args.len() >= 3 => {
                let d = self.emit_expr(&args[0].value, fctx);
                let s = self.emit_expr(&args[1].value, fctx);
                let n = self.emit_expr(&args[2].value, fctx);
                let dp = self.coerce_val(d, &CgTy::RawPtr);
                let sp = self.coerce_val(s, &CgTy::RawPtr);
                let n64 = self.coerce_val(n, &CgTy::I64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_gpu_copy_d2d(ptr {}, ptr {}, i64 {})",
                    dp.reg, sp.reg, n64.reg
                )
                .unwrap();
                Val { reg: "0".into(), ty: CgTy::Void }
            }
            "memset_zero!" if args.len() >= 2 => {
                let d = self.emit_expr(&args[0].value, fctx);
                let n = self.emit_expr(&args[1].value, fctx);
                let dp = self.coerce_val(d, &CgTy::RawPtr);
                let n64 = self.coerce_val(n, &CgTy::I64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_gpu_memset_zero(ptr {}, i64 {})",
                    dp.reg, n64.reg
                )
                .unwrap();
                Val { reg: "0".into(), ty: CgTy::Void }
            }
            "sync!" => {
                writeln!(self.body_ir, "  call void @dm_gpu_sync()").unwrap();
                Val { reg: "0".into(), ty: CgTy::Void }
            }
            "fp8_e4m3_from_f32" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let f = self.coerce_val(v, &CgTy::F32);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i8 @dm_f32_to_f8e4m3(float {})", f.reg).unwrap();
                Val { reg: t, ty: CgTy::F8E4M3 }
            }
            "fp8_e4m3_to_f32" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let b = self.coerce_val(v, &CgTy::F8E4M3);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call float @dm_f8e4m3_to_f32(i8 {})", b.reg).unwrap();
                Val { reg: t, ty: CgTy::F32 }
            }
            "fp8_e5m2_from_f32" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let f = self.coerce_val(v, &CgTy::F32);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i8 @dm_f32_to_f8e5m2(float {})", f.reg).unwrap();
                Val { reg: t, ty: CgTy::F8E5M2 }
            }
            "fp8_e5m2_to_f32" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let b = self.coerce_val(v, &CgTy::F8E5M2);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call float @dm_f8e5m2_to_f32(i8 {})", b.reg).unwrap();
                Val { reg: t, ty: CgTy::F32 }
            }
            "fp4_from_f32" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let f = self.coerce_val(v, &CgTy::F32);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i8 @dm_f32_to_f4e2m1(float {})", f.reg).unwrap();
                Val { reg: t, ty: CgTy::F4E2M1 }
            }
            "fp4_to_f32" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let b = self.coerce_val(v, &CgTy::F4E2M1);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call float @dm_f4e2m1_to_f32(i8 {})", b.reg).unwrap();
                Val { reg: t, ty: CgTy::F32 }
            }
            "fp4x2_pack" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let lo = self.coerce_val(a, &CgTy::F4E2M1);
                let hi = self.coerce_val(b, &CgTy::F4E2M1);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i8 @dm_fp4x2_pack(i8 {}, i8 {})",
                    lo.reg, hi.reg
                )
                .unwrap();
                Val { reg: t, ty: CgTy::F4x2 }
            }
            "fp4x2_lo" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i8 @dm_fp4x2_lo(i8 {})", v.reg).unwrap();
                Val { reg: t, ty: CgTy::F4E2M1 }
            }
            "fp4x2_hi" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i8 @dm_fp4x2_hi(i8 {})", v.reg).unwrap();
                Val { reg: t, ty: CgTy::F4E2M1 }
            }
            "launch" | "launch_grid" if args.len() >= 2 => {
                let kname = match &args[0].value.kind {
                    ExprKind::Ident(n) => n.clone(),
                    ExprKind::FieldAccess { field, .. } => field.clone(),
                    ExprKind::StringLit(s) => s.clone(),
                    _ => String::new(),
                };
                let Some(kernel) = self.gpu_kernels.get(&kname).cloned() else {
                    return Val { reg: "0".into(), ty: CgTy::Void };
                };
                let (gx_reg, bx_reg, karg_start) = if method == "launch" {
                    let n_val = self.emit_expr(&args[1].value, fctx);
                    let n32 = self.coerce_val(n_val, &CgTy::U32);
                    let add = self.fresh_tmp();
                    let gx = self.fresh_tmp();
                    let is_zero = self.fresh_tmp();
                    let gx_safe = self.fresh_tmp();
                    writeln!(self.body_ir, "  {add} = add i32 {}, 255", n32.reg).unwrap();
                    writeln!(self.body_ir, "  {gx} = udiv i32 {add}, 256").unwrap();
                    writeln!(self.body_ir, "  {is_zero} = icmp eq i32 {gx}, 0").unwrap();
                    writeln!(self.body_ir, "  {gx_safe} = select i1 {is_zero}, i32 1, i32 {gx}")
                        .unwrap();
                    (gx_safe, "256".to_string(), 2usize)
                } else if args.len() >= 3 {
                    let g = self.emit_expr(&args[1].value, fctx);
                    let b = self.emit_expr(&args[2].value, fctx);
                    let g32 = self.coerce_val(g, &CgTy::U32);
                    let b32 = self.coerce_val(b, &CgTy::U32);
                    (g32.reg, b32.reg, 3usize)
                } else {
                    return Val { reg: "0".into(), ty: CgTy::Void };
                };

                let mut slot_ptrs: Vec<String> = Vec::new();
                let mut slot_sizes: Vec<u32> = Vec::new();
                for (pidx, param) in kernel.params.iter().enumerate() {
                    let Some(arg) = args.get(karg_start + pidx) else {
                        break;
                    };
                    let aval = self.emit_expr(&arg.value, fctx);
                    match &param.kind {
                        gpu_codegen::GpuParamKind::Slice { .. } => {
                            let (ptr_reg, len_reg) = match &aval.ty {
                                CgTy::GpuSlice(_) | CgTy::DmStr | CgTy::DmBytes => {
                                    let pgep = self.fresh_tmp();
                                    let pval = self.fresh_tmp();
                                    let lgep = self.fresh_tmp();
                                    let lval = self.fresh_tmp();
                                    writeln!(self.body_ir, "  {pgep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 0", aval.reg).unwrap();
                                    writeln!(self.body_ir, "  {pval} = load ptr, ptr {pgep}").unwrap();
                                    writeln!(self.body_ir, "  {lgep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 1", aval.reg).unwrap();
                                    writeln!(self.body_ir, "  {lval} = load i64, ptr {lgep}").unwrap();
                                    (pval, lval)
                                }
                                CgTy::DmArray(_) => {
                                    let pgep = self.fresh_tmp();
                                    let pval = self.fresh_tmp();
                                    let lgep = self.fresh_tmp();
                                    let lval = self.fresh_tmp();
                                    writeln!(self.body_ir, "  {pgep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 0", aval.reg).unwrap();
                                    writeln!(self.body_ir, "  {pval} = load ptr, ptr {pgep}").unwrap();
                                    writeln!(self.body_ir, "  {lgep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1", aval.reg).unwrap();
                                    writeln!(self.body_ir, "  {lval} = load i64, ptr {lgep}").unwrap();
                                    (pval, lval)
                                }
                                CgTy::Struct(sname) => {
                                    // Accept any GpuBuf struct whose fields include `ptr: RawPtr` and `len: Int64`!
                                    let pval = self.fresh_tmp();
                                    let lval = self.fresh_tmp();
                                    let pgep = self.fresh_tmp();
                                    let lgep = self.fresh_tmp();
                                    let (pidx_f, lidx_f) = self
                                        .structs
                                        .get(sname)
                                        .map(|st| {
                                            let pi = st
                                                .fields
                                                .iter()
                                                .position(|(fnm, _)| fnm == "ptr")
                                                .map(|i| st.llvm_field_idx(i))
                                                .unwrap_or(0);
                                            let li = st
                                                .fields
                                                .iter()
                                                .position(|(fnm, _)| fnm == "len")
                                                .map(|i| st.llvm_field_idx(i))
                                                .unwrap_or(1);
                                            (pi, li)
                                        })
                                        .unwrap_or((0, 1));
                                    writeln!(self.body_ir, "  {pgep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {pidx_f}", aval.reg).unwrap();
                                    writeln!(self.body_ir, "  {pval} = load ptr, ptr {pgep}").unwrap();
                                    writeln!(self.body_ir, "  {lgep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {lidx_f}", aval.reg).unwrap();
                                    writeln!(self.body_ir, "  {lval} = load i64, ptr {lgep}").unwrap();
                                    (pval, lval)
                                }
                                CgTy::RawPtr => (aval.reg.clone(), "0".to_string()),
                                _ => ("null".to_string(), "0".to_string()),
                            };
                            let pslot = self.fresh_tmp();
                            let lslot = self.fresh_tmp();
                            writeln!(self.entry_allocas, "  {pslot} = alloca ptr").unwrap();
                            writeln!(self.entry_allocas, "  {lslot} = alloca i64").unwrap();
                            writeln!(self.body_ir, "  store ptr {ptr_reg}, ptr {pslot}").unwrap();
                            writeln!(self.body_ir, "  store i64 {len_reg}, ptr {lslot}").unwrap();
                            slot_ptrs.push(pslot);
                            slot_sizes.push(8);
                            slot_ptrs.push(lslot);
                            slot_sizes.push(8);
                        }
                        gpu_codegen::GpuParamKind::Scalar(sty) => {
                            let target_cg = match sty {
                                gpu_codegen::GpuScalarTy::I1 => CgTy::I1,
                                gpu_codegen::GpuScalarTy::I8 => CgTy::I8,
                                gpu_codegen::GpuScalarTy::I16 => CgTy::I16,
                                gpu_codegen::GpuScalarTy::I32 => CgTy::I32,
                                gpu_codegen::GpuScalarTy::I64 => CgTy::I64,
                                gpu_codegen::GpuScalarTy::U8 => CgTy::U8,
                                gpu_codegen::GpuScalarTy::U16 => CgTy::U16,
                                gpu_codegen::GpuScalarTy::U32 => CgTy::U32,
                                gpu_codegen::GpuScalarTy::U64 => CgTy::U64,
                                gpu_codegen::GpuScalarTy::F16 => CgTy::F16,
                                gpu_codegen::GpuScalarTy::BF16 => CgTy::BF16,
                                gpu_codegen::GpuScalarTy::F32 => CgTy::F32,
                                gpu_codegen::GpuScalarTy::F64 => CgTy::F64,
                            };
                            let cv = self.coerce_val(aval, &target_cg);
                            let ll = sty.llvm_ty();
                            let slot = self.fresh_tmp();
                            writeln!(self.entry_allocas, "  {slot} = alloca {ll}").unwrap();
                            writeln!(self.body_ir, "  store {ll} {}, ptr {slot}", cv.reg).unwrap();
                            slot_ptrs.push(slot);
                            slot_sizes.push(sty.byte_size());
                        }
                    }
                }

                let nparams = slot_ptrs.len();
                let arr_n = nparams.max(1);
                let params_arr = self.fresh_tmp();
                let sizes_arr = self.fresh_tmp();
                writeln!(self.entry_allocas, "  {params_arr} = alloca [{arr_n} x ptr]").unwrap();
                writeln!(self.entry_allocas, "  {sizes_arr} = alloca [{arr_n} x i32]").unwrap();
                for (idx, (sp, ssz)) in slot_ptrs.iter().zip(slot_sizes.iter()).enumerate() {
                    let gep_p = self.fresh_tmp();
                    let gep_s = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep_p} = getelementptr inbounds [{arr_n} x ptr], ptr {params_arr}, i32 0, i32 {idx}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store ptr {sp}, ptr {gep_p}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {gep_s} = getelementptr inbounds [{arr_n} x i32], ptr {sizes_arr}, i32 0, i32 {idx}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store i32 {ssz}, ptr {gep_s}").unwrap();
                }

                let sym_base = sanitize_sym(&kernel.name);
                let (kn_glob, kn_len) = self.intern_cstring(&kernel.name);
                let sz = self.opts.target.size_ty();
                let ptx_sym = if kernel.ptx_bytes.is_empty() {
                    "null".to_string()
                } else {
                    format!("@__dm_gpu_ptx_{sym_base}")
                };
                let hsaco_sym = if kernel.hsaco_bytes.is_empty() {
                    "null".to_string()
                } else {
                    format!("@__dm_gpu_hsaco_{sym_base}")
                };
                let spv_sym = if kernel.spv_bytes.is_empty() {
                    "null".to_string()
                } else {
                    format!("@__dm_gpu_spv_{sym_base}")
                };
                let rc = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {rc} = call i64 @dm_gpu_launch_kernel(ptr {kn_glob}, {sz} {kn_len}, ptr {ptx_sym}, {sz} {}, ptr {hsaco_sym}, {sz} {}, ptr {spv_sym}, {sz} {}, i32 {gx_reg}, i32 1, i32 1, i32 {bx_reg}, i32 1, i32 1, ptr {params_arr}, ptr {sizes_arr}, {sz} {nparams}, ptr @__dm_gpu_cpu_{})",
                    kernel.ptx_bytes.len(),
                    kernel.hsaco_bytes.len(),
                    kernel.spv_bytes.len(),
                    kernel.name
                )
                .unwrap();
                Val { reg: "0".into(), ty: CgTy::Void }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            },
        }
    }

    pub(crate) fn emit_atomic_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "fence_acquire" => {
                writeln!(self.body_ir, "  fence acquire").unwrap();
                return Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
            }
            "fence_release" => {
                writeln!(self.body_ir, "  fence release").unwrap();
                return Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
            }
            "fence_seq_cst" => {
                writeln!(self.body_ir, "  fence seq_cst").unwrap();
                return Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
            }
            _ => {}
        }

        if args.is_empty() {
            return Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            };
        }

        let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
        match method {
            "load_i64" | "load_i64_acquire" | "load_i64_relaxed"
            | "load_u64" | "load_u64_acquire" | "load_u64_relaxed" => {
                let ord = if method.ends_with("_acquire") {
                    "acquire"
                } else if method.ends_with("_relaxed") {
                    "monotonic"
                } else {
                    "seq_cst"
                };
                let ty = if method.contains("_u64") {
                    CgTy::U64
                } else {
                    CgTy::I64
                };
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = load atomic i64, ptr {p} {ord}, align 8"
                )
                .unwrap();
                Val { reg: t, ty }
            }
            "load_i32" | "load_i32_acquire" | "load_i32_relaxed" => {
                let ord = if method.ends_with("_acquire") {
                    "acquire"
                } else if method.ends_with("_relaxed") {
                    "monotonic"
                } else {
                    "seq_cst"
                };
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = load atomic i32, ptr {p} {ord}, align 4"
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I32,
                }
            }
            "store_i64" | "store_i64_release" | "store_i64_relaxed"
            | "store_u64" | "store_u64_release" | "store_u64_relaxed"
                if args.len() >= 2 =>
            {
                let ord = if method.ends_with("_release") {
                    "release"
                } else if method.ends_with("_relaxed") {
                    "monotonic"
                } else {
                    "seq_cst"
                };
                let target_ty = if method.contains("_u64") {
                    CgTy::U64
                } else {
                    CgTy::I64
                };
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &target_ty);
                writeln!(
                    self.body_ir,
                    "  store atomic i64 {}, ptr {p} {ord}, align 8",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "store_i32" | "store_i32_release" | "store_i32_relaxed" if args.len() >= 2 => {
                let ord = if method.ends_with("_release") {
                    "release"
                } else if method.ends_with("_relaxed") {
                    "monotonic"
                } else {
                    "seq_cst"
                };
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::I32);
                writeln!(
                    self.body_ir,
                    "  store atomic i32 {}, ptr {p} {ord}, align 4",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "fetch_add_i64" | "fetch_sub_i64" | "exchange_i64"
            | "fetch_add_u64" | "fetch_sub_u64" | "exchange_u64"
                if args.len() >= 2 =>
            {
                let op = if method.starts_with("fetch_add") {
                    "add"
                } else if method.starts_with("fetch_sub") {
                    "sub"
                } else {
                    "xchg"
                };
                let ty = if method.ends_with("_u64") {
                    CgTy::U64
                } else {
                    CgTy::I64
                };
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &ty);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = atomicrmw {op} ptr {p}, i64 {} seq_cst, align 8",
                    cv.reg
                )
                .unwrap();
                Val { reg: t, ty }
            }
            "fetch_add_i32" | "fetch_sub_i32" | "exchange_i32" if args.len() >= 2 => {
                let op = if method.starts_with("fetch_add") {
                    "add"
                } else if method.starts_with("fetch_sub") {
                    "sub"
                } else {
                    "xchg"
                };
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::I32);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = atomicrmw {op} ptr {p}, i32 {} seq_cst, align 4",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I32,
                }
            }
            "cas_i64" | "cas_u64" if args.len() >= 3 => {
                let ty = if method == "cas_u64" {
                    CgTy::U64
                } else {
                    CgTy::I64
                };
                let exp_v = self.emit_expr(&args[1].value, fctx);
                let exp_c = self.coerce_val(exp_v, &ty);
                let des_v = self.emit_expr(&args[2].value, fctx);
                let des_c = self.coerce_val(des_v, &ty);
                let res = self.fresh_tmp();
                let ok = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {res} = cmpxchg ptr {p}, i64 {}, i64 {} seq_cst seq_cst, align 8",
                    exp_c.reg, des_c.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {ok} = extractvalue {{ i64, i1 }} {res}, 1").unwrap();
                Val {
                    reg: ok,
                    ty: CgTy::I1,
                }
            }
            "cas_i32" if args.len() >= 3 => {
                let exp_v = self.emit_expr(&args[1].value, fctx);
                let exp_c = self.coerce_val(exp_v, &CgTy::I32);
                let des_v = self.emit_expr(&args[2].value, fctx);
                let des_c = self.coerce_val(des_v, &CgTy::I32);
                let res = self.fresh_tmp();
                let ok = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {res} = cmpxchg ptr {p}, i32 {}, i32 {} seq_cst seq_cst, align 4",
                    exp_c.reg, des_c.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {ok} = extractvalue {{ i32, i1 }} {res}, 1").unwrap();
                Val {
                    reg: ok,
                    ty: CgTy::I1,
                }
            }
            "load_u128" | "load_u128_acquire" | "load_u128_relaxed" => {
                let ord = if method.ends_with("_acquire") {
                    "acquire"
                } else if method.ends_with("_relaxed") {
                    "monotonic"
                } else {
                    "seq_cst"
                };
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = load atomic i128, ptr {p} {ord}, align 16"
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::U128,
                }
            }
            "store_u128" | "store_u128_release" | "store_u128_relaxed" if args.len() >= 2 => {
                let ord = if method.ends_with("_release") {
                    "release"
                } else if method.ends_with("_relaxed") {
                    "monotonic"
                } else {
                    "seq_cst"
                };
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::U128);
                writeln!(
                    self.body_ir,
                    "  store atomic i128 {}, ptr {p} {ord}, align 16",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "exchange_u128" if args.len() >= 2 => {
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::U128);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = atomicrmw xchg ptr {p}, i128 {} seq_cst, align 16",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::U128,
                }
            }
            "cas_u128" if args.len() >= 3 => {
                let exp_v = self.emit_expr(&args[1].value, fctx);
                let exp_c = self.coerce_val(exp_v, &CgTy::U128);
                let des_v = self.emit_expr(&args[2].value, fctx);
                let des_c = self.coerce_val(des_v, &CgTy::U128);
                let res = self.fresh_tmp();
                let ok = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {res} = cmpxchg ptr {p}, i128 {}, i128 {} seq_cst seq_cst, align 16",
                    exp_c.reg, des_c.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {ok} = extractvalue {{ i128, i1 }} {res}, 1").unwrap();
                Val {
                    reg: ok,
                    ty: CgTy::I1,
                }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            },
        }
    }

    pub(crate) fn try_emit_saturating_binop(&mut self, op: BinOp, lv: &Val, rv: &Val) -> Option<Val> {
        if matches!(lv.ty, CgTy::SimdVec(_, _)) || matches!(rv.ty, CgTy::SimdVec(_, _)) {
            let (elem, n) = match (&lv.ty, &rv.ty) {
                (CgTy::SimdVec(e, n), _) | (_, CgTy::SimdVec(e, n)) => ((**e).clone(), *n),
                _ => return None,
            };
            if !elem.is_int() {
                return None;
            }
            let vty = CgTy::SimdVec(Box::new(elem.clone()), n);
            let l = self.coerce_val(lv.clone(), &vty);
            let r = self.coerce_val(rv.clone(), &vty);
            let bits = elem.int_bits();
            let vll = vty.llvm_name(self.opts.target);
            let intr = match (op, elem.is_unsigned()) {
                (BinOp::Add, true) => format!("llvm.uadd.sat.v{n}i{bits}"),
                (BinOp::Add, false) => format!("llvm.sadd.sat.v{n}i{bits}"),
                (BinOp::Sub, true) => format!("llvm.usub.sat.v{n}i{bits}"),
                (BinOp::Sub, false) => format!("llvm.ssub.sat.v{n}i{bits}"),
                _ => return None,
            };
            self.declare_intrinsic(&format!("declare {vll} @{intr}({vll}, {vll})"));
            let t = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {t} = call {vll} @{intr}({vll} {}, {vll} {})",
                l.reg, r.reg
            )
            .unwrap();
            self.stats.intrinsics_lowered += 1;
            return Some(Val { reg: t, ty: vty });
        }
        if lv.ty.is_int() && rv.ty.is_int() {
            let common = Self::common_int_ty(op, &lv.ty, &rv.ty);
            let bits = common.int_bits();
            if !matches!(bits, 8 | 16 | 32 | 64 | 128) {
                return None;
            }
            let l = self.coerce_val(lv.clone(), &common);
            let r = self.coerce_val(rv.clone(), &common);
            let lt = common.llvm_name(self.opts.target);
            let intr = match (op, common.is_unsigned()) {
                (BinOp::Add, true) => format!("llvm.uadd.sat.i{bits}"),
                (BinOp::Add, false) => format!("llvm.sadd.sat.i{bits}"),
                (BinOp::Sub, true) => format!("llvm.usub.sat.i{bits}"),
                (BinOp::Sub, false) => format!("llvm.ssub.sat.i{bits}"),
                _ => return None,
            };
            self.declare_intrinsic(&format!("declare {lt} @{intr}({lt}, {lt})"));
            let t = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {t} = call {lt} @{intr}({lt} {}, {lt} {})",
                l.reg, r.reg
            )
            .unwrap();
            self.stats.intrinsics_lowered += 1;
            return Some(Val { reg: t, ty: common });
        }
        None
    }

}
