pub(crate) mod constructors;
pub(crate) mod ops;
pub(crate) mod option_result;

use std::fmt::Write as _;

use demantoid_ast::*;

use crate::*;

impl LlvmCodegen {
    // ==================== Expressions ====================

    pub(crate) fn emit_expr(&mut self, expr: &Expr, fctx: &mut FnEmitCtx) -> Val {
        match &expr.kind {
            ExprKind::IntLit(raw) => {
                if raw.ends_with("_u128") {
                    let val = parse_int_literal_u128(raw).unwrap_or(0);
                    Val {
                        reg: val.to_string(),
                        ty: CgTy::U128,
                    }
                } else if raw.ends_with("_i128") {
                    let val = parse_int_literal_i128(raw).unwrap_or(0);
                    Val {
                        reg: val.to_string(),
                        ty: CgTy::I128,
                    }
                } else if raw.ends_with("_f8e4m3")
                    || raw.ends_with("_f8")
                    || raw.ends_with("_f8e5m2")
                    || raw.ends_with("_f4e2m1")
                    || raw.ends_with("_f4")
                {
                    let (body, ty, rt_fn) = if let Some(b) = raw.strip_suffix("_f8e5m2") {
                        (b, CgTy::F8E5M2, "@dm_f32_to_f8e5m2")
                    } else if let Some(b) =
                        raw.strip_suffix("_f8e4m3").or_else(|| raw.strip_suffix("_f8"))
                    {
                        (b, CgTy::F8E4M3, "@dm_f32_to_f8e4m3")
                    } else {
                        let b = raw
                            .strip_suffix("_f4e2m1")
                            .or_else(|| raw.strip_suffix("_f4"))
                            .unwrap_or(raw);
                        (b, CgTy::F4E2M1, "@dm_f32_to_f4e2m1")
                    };
                    let fv = body.replace('_', "").parse::<f32>().unwrap_or(0.0);
                    let fhex = format!("0x{:016X}", (fv as f64).to_bits());
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = call i8 {rt_fn}(float {fhex})").unwrap();
                    Val { reg: t, ty }
                } else if raw.ends_with("_f16") || raw.ends_with("_bf16") {
                    let is_bf16 = raw.ends_with("_bf16");
                    let body = raw
                        .strip_suffix("_bf16")
                        .or_else(|| raw.strip_suffix("_f16"))
                        .unwrap_or(raw)
                        .replace('_', "");
                    let dv = body.parse::<f64>().unwrap_or(0.0);
                    let dhex = format!("0x{:016X}", dv.to_bits());
                    let t = self.fresh_tmp();
                    let dst_ll = if is_bf16 { "bfloat" } else { "half" };
                    writeln!(self.body_ir, "  {t} = fptrunc double {dhex} to {dst_ll}").unwrap();
                    Val {
                        reg: t,
                        ty: if is_bf16 { CgTy::BF16 } else { CgTy::F16 },
                    }
                } else if raw.ends_with("_f32") || raw.ends_with("_f64") {
                    let is_f32 = raw.ends_with("_f32");
                    let body = raw
                        .strip_suffix("_f32")
                        .or_else(|| raw.strip_suffix("_f64"))
                        .unwrap_or(raw)
                        .replace('_', "");
                    if is_f32 {
                        let parsed = body.parse::<f32>().unwrap_or(0.0);
                        Val {
                            reg: format!("0x{:016X}", (parsed as f64).to_bits()),
                            ty: CgTy::F32,
                        }
                    } else {
                        let parsed = body.parse::<f64>().unwrap_or(0.0);
                        Val {
                            reg: format!("0x{:016X}", parsed.to_bits()),
                            ty: CgTy::F64,
                        }
                    }
                } else {
                    let val = parse_int_literal(raw).unwrap_or(0);
                    let ty = if raw.ends_with("_u8") {
                        CgTy::U8
                    } else if raw.ends_with("_u16") {
                        CgTy::U16
                    } else if raw.ends_with("_u32") {
                        CgTy::U32
                    } else if raw.ends_with("_u64")
                        || raw.ends_with("_usize")
                        || raw.ends_with("_size")
                    {
                        CgTy::U64
                    } else if raw.ends_with("_i8") {
                        CgTy::I8
                    } else if raw.ends_with("_i16") {
                        CgTy::I16
                    } else if raw.ends_with("_i32") {
                        CgTy::I32
                    } else {
                        CgTy::I64
                    };
                    Val {
                        reg: val.to_string(),
                        ty,
                    }
                }
            }
            ExprKind::FloatLit(raw) => {
                if raw.ends_with("_f8e5m2")
                    || raw.ends_with("_f8e4m3")
                    || raw.ends_with("_f8")
                    || raw.ends_with("_f4e2m1")
                    || raw.ends_with("_f4")
                {
                    let (body, ty, rt_fn) = if let Some(b) = raw.strip_suffix("_f8e5m2") {
                        (b, CgTy::F8E5M2, "@dm_f32_to_f8e5m2")
                    } else if let Some(b) =
                        raw.strip_suffix("_f8e4m3").or_else(|| raw.strip_suffix("_f8"))
                    {
                        (b, CgTy::F8E4M3, "@dm_f32_to_f8e4m3")
                    } else {
                        let b = raw
                            .strip_suffix("_f4e2m1")
                            .or_else(|| raw.strip_suffix("_f4"))
                            .unwrap_or(raw);
                        (b, CgTy::F4E2M1, "@dm_f32_to_f4e2m1")
                    };
                    let fv = body.replace('_', "").parse::<f32>().unwrap_or(0.0);
                    let fhex = format!("0x{:016X}", (fv as f64).to_bits());
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = call i8 {rt_fn}(float {fhex})").unwrap();
                    return Val { reg: t, ty };
                }
                if let Some(b) = raw.strip_suffix("_bf16") {
                    let clean = b.replace('_', "");
                    let dv = clean.parse::<f64>().unwrap_or(0.0);
                    let dhex = format!("0x{:016X}", dv.to_bits());
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = fptrunc double {dhex} to bfloat").unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::BF16,
                    };
                }
                if let Some(b) = raw.strip_suffix("_f16") {
                    let clean = b.replace('_', "");
                    let dv = clean.parse::<f64>().unwrap_or(0.0);
                    let dhex = format!("0x{:016X}", dv.to_bits());
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = fptrunc double {dhex} to half").unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::F16,
                    };
                }
                let (body, is_f32) = if let Some(b) = raw.strip_suffix("_f32") {
                    (b, true)
                } else if let Some(b) = raw.strip_suffix("_f64") {
                    (b, false)
                } else {
                    (raw.as_str(), false)
                };
                let clean = body.replace('_', "");
                if is_f32 {
                    let parsed = clean.parse::<f32>().unwrap_or(0.0);
                    let bits = (parsed as f64).to_bits();
                    Val {
                        reg: format!("0x{bits:016X}"),
                        ty: CgTy::F32,
                    }
                } else {
                    let formatted = if let Ok(v) = clean.parse::<f64>() {
                        if clean.contains('.') && !clean.contains(['e', 'E']) {
                            clean
                        } else {
                            format!("0x{:016X}", v.to_bits())
                        }
                    } else if clean.contains('.') {
                        clean
                    } else {
                        format!("{clean}.0")
                    };
                    Val {
                        reg: formatted,
                        ty: CgTy::F64,
                    }
                }
            }
            ExprKind::CharLit(c) => Val {
                reg: (*c as u32).to_string(),
                ty: CgTy::Char,
            },
            ExprKind::BoolLit(b) => Val {
                reg: if *b { "true" } else { "false" }.to_string(),
                ty: CgTy::I1,
            },
            ExprKind::Nil => {
                let opt_ty = match &fctx.expected_ty {
                    Some(CgTy::Option(inner)) => CgTy::Option(inner.clone()),
                    _ => CgTy::Option(Box::new(CgTy::Void)),
                };
                self.zero_val(&opt_ty)
            }
            ExprKind::StringLit(s) => {
                let (gsym, len) = self.intern_cstring(s);
                let out = self.alloc_agg(&CgTy::DmString);
                let sz = self.opts.target.size_ty();
                let sso_max = self.opts.target.ptr_bytes() * 3 - 1;
                let w0 = self.fresh_tmp();
                let w1 = self.fresh_tmp();
                let w2 = self.fresh_tmp();
                let tag_p = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {w0} = getelementptr inbounds %DmString, ptr {}, i32 0, i32 0, i32 0",
                    out.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  store ptr {gsym}, ptr {w0}").unwrap();
                writeln!(
                    self.body_ir,
                    "  {w1} = getelementptr inbounds %DmString, ptr {}, i32 0, i32 0, i32 1",
                    out.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  store {sz} {len}, ptr {w1}").unwrap();
                writeln!(
                    self.body_ir,
                    "  {w2} = getelementptr inbounds %DmString, ptr {}, i32 0, i32 0, i32 2",
                    out.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  store {sz} 0, ptr {w2}").unwrap();
                writeln!(
                    self.body_ir,
                    "  {tag_p} = getelementptr inbounds i8, ptr {}, {sz} {sso_max}",
                    out.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  store i8 128, ptr {tag_p}").unwrap();
                out
            }
            ExprKind::InterpolatedString(parts) => {
                let out = self.alloc_agg(&CgTy::DmString);
                let mut lit_bytes: usize = 0;
                let mut dyn_parts: usize = 0;
                for part in parts {
                    match part {
                        StringPart::Literal(lit) => lit_bytes = lit_bytes.saturating_add(lit.len()),
                        StringPart::Expr(_) => dyn_parts = dyn_parts.saturating_add(1),
                    }
                }
                let sso_max = self.opts.target.ptr_bytes() * 3 - 1;
                if lit_bytes > sso_max {
                    let est_cap = i64::try_from(
                        lit_bytes.saturating_add(dyn_parts.saturating_mul(16)),
                    )
                    .unwrap_or(i64::MAX);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_string_with_capacity(ptr {}, i64 {est_cap})",
                        out.reg
                    )
                    .unwrap();
                } else {
                    self.emit_string_new(&out.reg);
                }
                self.emit_string_push_interp_parts(&out.reg, parts, fctx);
                out
            }
            ExprKind::Ident(name) => {
                if let Some(slot) = fctx.locals.get(name).cloned() {
                    return self.load_slot(&slot);
                }
                if name == "None" {
                    let opt_ty = match &fctx.expected_ty {
                        Some(CgTy::Option(inner)) => CgTy::Option(inner.clone()),
                        _ => CgTy::Option(Box::new(CgTy::Void)),
                    };
                    return self.zero_val(&opt_ty);
                }
                if name == "Unit" {
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                if let Some(cv) = self.emit_const_ident_val(name, fctx) {
                    return cv;
                }
                if let Some((sym, sty, _)) = self.statics.get(name).cloned() {
                    if sty.is_aggregate() {
                        return Val {
                            reg: format!("@{sym}"),
                            ty: sty,
                        };
                    }
                    let lt = sty.llvm_name(self.opts.target);
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = load {lt}, ptr @{sym}").unwrap();
                    return Val { reg: t, ty: sty };
                }
                // 0-arg method on `self`
                if let Some(owner) = fctx.owner.clone() {
                    let self_ptr = fctx
                        .locals
                        .get("self")
                        .map(|s| s.ptr.clone())
                        .unwrap_or_else(|| "%self".to_string());
                    if let Some(meta) = self
                        .method_metas
                        .get(&(owner.clone(), name.clone()))
                        .cloned()
                        .or_else(|| self.ensure_generic_method(&owner, name))
                    {
                        return self.emit_direct_call(&meta, Some(&self_ptr), &[], fctx);
                    }
                }
                // Free function (module-local first, then global public):
                // - If it takes >= 1 params, OR a `Fn(...)` value is expected, return its function pointer `@name`.
                // - Otherwise (0-arg function in value context), keep Ruby 0-arg call ergonomics!
                if let Some(meta) = self
                    .module_fn_metas
                    .get(&(self.current_module.clone(), name.clone()))
                    .cloned()
                    .or_else(|| self.fn_metas.get(name).cloned())
                {
                    let want_fn_ref = !meta.params.is_empty()
                        || matches!(fctx.expected_ty, Some(CgTy::Fn { .. }));
                    if want_fn_ref {
                        let p_tys: Vec<CgTy> =
                            meta.params.iter().map(|(_, _, t)| t.clone()).collect();
                        return Val {
                            reg: format!("@{}", meta.llvm_name),
                            ty: CgTy::Fn {
                                params: p_tys,
                                ret: Box::new(meta.ret.clone()),
                            },
                        };
                    }
                    return self.emit_direct_call(&meta, None, &[], fctx);
                }
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                }
            }
            ExprKind::FieldRef(field) => {
                if let Some((ptr, ty)) = self.emit_lvalue_ptr(expr, fctx) {
                    let range_md = fctx
                        .owner
                        .clone()
                        .and_then(|o| self.struct_field_range_md(&o, field, &ty, fctx));
                    self.load_slot_with_range(&LocalSlot { ptr, ty }, range_md)
                } else {
                    Val {
                        reg: "0".to_string(),
                        ty: CgTy::I64,
                    }
                }
            }
            ExprKind::Path { base, member } => {
                if let Some(b) = self.resolve_type_expr_ident(base, Some(fctx)) {
                    if !self.enums.contains_key(&b) && !self.payload_enums.contains_key(&b) {
                        if b == "Option" && member == "None" {
                            let opt_ty = match &fctx.expected_ty {
                                Some(CgTy::Option(inner)) => CgTy::Option(inner.clone()),
                                _ => CgTy::Option(Box::new(CgTy::Void)),
                            };
                            return self.zero_val(&opt_ty);
                        }
                        match (b.as_str(), member.as_str()) {
                            ("Int128" | "I128", "MIN") => {
                                return Val {
                                    reg: i128::MIN.to_string(),
                                    ty: CgTy::I128,
                                };
                            }
                            ("Int128" | "I128", "MAX") => {
                                return Val {
                                    reg: i128::MAX.to_string(),
                                    ty: CgTy::I128,
                                };
                            }
                            ("UInt128" | "U128", "MIN") => {
                                return Val {
                                    reg: "0".to_string(),
                                    ty: CgTy::U128,
                                };
                            }
                            ("UInt128" | "U128", "MAX") => {
                                return Val {
                                    reg: "-1".to_string(),
                                    ty: CgTy::U128,
                                };
                            }
                            ("Int64" | "I64" | "Int" | "ISize", "MIN") => {
                                return Val {
                                    reg: i64::MIN.to_string(),
                                    ty: CgTy::I64,
                                };
                            }
                            ("Int64" | "I64" | "Int" | "ISize", "MAX") => {
                                return Val {
                                    reg: i64::MAX.to_string(),
                                    ty: CgTy::I64,
                                };
                            }
                            ("UInt64" | "U64" | "UInt" | "Size" | "USize", "MIN") => {
                                return Val {
                                    reg: "0".to_string(),
                                    ty: CgTy::U64,
                                };
                            }
                            ("UInt64" | "U64" | "UInt" | "Size" | "USize", "MAX") => {
                                return Val {
                                    reg: "-1".to_string(),
                                    ty: CgTy::U64,
                                };
                            }
                            ("Int32" | "I32", "MIN") => {
                                return Val {
                                    reg: i32::MIN.to_string(),
                                    ty: CgTy::I32,
                                };
                            }
                            ("Int32" | "I32", "MAX") => {
                                return Val {
                                    reg: i32::MAX.to_string(),
                                    ty: CgTy::I32,
                                };
                            }
                            ("UInt32" | "U32", "MIN") => {
                                return Val {
                                    reg: "0".to_string(),
                                    ty: CgTy::U32,
                                };
                            }
                            ("UInt32" | "U32", "MAX") => {
                                return Val {
                                    reg: "-1".to_string(),
                                    ty: CgTy::U32,
                                };
                            }
                            ("Int16" | "I16", "MIN") => {
                                return Val {
                                    reg: i16::MIN.to_string(),
                                    ty: CgTy::I16,
                                };
                            }
                            ("Int16" | "I16", "MAX") => {
                                return Val {
                                    reg: i16::MAX.to_string(),
                                    ty: CgTy::I16,
                                };
                            }
                            ("UInt16" | "U16", "MIN") => {
                                return Val {
                                    reg: "0".to_string(),
                                    ty: CgTy::U16,
                                };
                            }
                            ("UInt16" | "U16", "MAX") => {
                                return Val {
                                    reg: u16::MAX.to_string(),
                                    ty: CgTy::U16,
                                };
                            }
                            ("Int8" | "I8", "MIN") => {
                                return Val {
                                    reg: i8::MIN.to_string(),
                                    ty: CgTy::I8,
                                };
                            }
                            ("Int8" | "I8", "MAX") => {
                                return Val {
                                    reg: i8::MAX.to_string(),
                                    ty: CgTy::I8,
                                };
                            }
                            ("UInt8" | "U8" | "Byte", "MIN") => {
                                return Val {
                                    reg: "0".to_string(),
                                    ty: CgTy::U8,
                                };
                            }
                            ("UInt8" | "U8" | "Byte", "MAX") => {
                                return Val {
                                    reg: u8::MAX.to_string(),
                                    ty: CgTy::U8,
                                };
                            }
                            ("Float64" | "F64" | "Float", "MIN") => {
                                return Val {
                                    reg: format!("0x{:016X}", f64::MIN.to_bits()),
                                    ty: CgTy::F64,
                                };
                            }
                            ("Float64" | "F64" | "Float", "MAX") => {
                                return Val {
                                    reg: format!("0x{:016X}", f64::MAX.to_bits()),
                                    ty: CgTy::F64,
                                };
                            }
                            ("Float64" | "F64" | "Float", "INFINITY") => {
                                return Val {
                                    reg: format!("0x{:016X}", f64::INFINITY.to_bits()),
                                    ty: CgTy::F64,
                                };
                            }
                            ("Float64" | "F64" | "Float", "NEG_INFINITY") => {
                                return Val {
                                    reg: format!("0x{:016X}", f64::NEG_INFINITY.to_bits()),
                                    ty: CgTy::F64,
                                };
                            }
                            ("Float64" | "F64" | "Float", "NAN") => {
                                return Val {
                                    reg: format!("0x{:016X}", f64::NAN.to_bits()),
                                    ty: CgTy::F64,
                                };
                            }
                            ("Float64" | "F64" | "Float", "EPSILON") => {
                                return Val {
                                    reg: format!("0x{:016X}", f64::EPSILON.to_bits()),
                                    ty: CgTy::F64,
                                };
                            }
                            ("Float32" | "F32", "MIN") => {
                                return Val {
                                    reg: format!("0x{:016X}", (f32::MIN as f64).to_bits()),
                                    ty: CgTy::F32,
                                };
                            }
                            ("Float32" | "F32", "MAX") => {
                                return Val {
                                    reg: format!("0x{:016X}", (f32::MAX as f64).to_bits()),
                                    ty: CgTy::F32,
                                };
                            }
                            ("Float32" | "F32", "INFINITY") => {
                                return Val {
                                    reg: format!("0x{:016X}", (f32::INFINITY as f64).to_bits()),
                                    ty: CgTy::F32,
                                };
                            }
                            ("Float32" | "F32", "NEG_INFINITY") => {
                                return Val {
                                    reg: format!("0x{:016X}", (f32::NEG_INFINITY as f64).to_bits()),
                                    ty: CgTy::F32,
                                };
                            }
                            ("Float32" | "F32", "NAN") => {
                                return Val {
                                    reg: format!("0x{:016X}", (f32::NAN as f64).to_bits()),
                                    ty: CgTy::F32,
                                };
                            }
                            ("Float32" | "F32", "EPSILON") => {
                                return Val {
                                    reg: format!("0x{:016X}", (f32::EPSILON as f64).to_bits()),
                                    ty: CgTy::F32,
                                };
                            }
                            _ => {}
                        }
                    }
                    if let Some(elayout) = self.payload_enums.get(&b).cloned() {
                        if let Some(vlayout) = elayout.variants.get(member) {
                            let pty = CgTy::PayloadEnum(b.clone());
                            let out = self.zero_val(&pty);
                            let tag_ty = elayout.tag_llvm_ty();
                            writeln!(
                                self.body_ir,
                                "  store {tag_ty} {}, ptr {}",
                                vlayout.tag, out.reg
                            )
                            .unwrap();
                            return out;
                        }
                    }
                    if let Some(en) = self.enums.get(&b) {
                        if let Some(&tag) = en.get(member) {
                            return Val {
                                reg: tag.to_string(),
                                ty: CgTy::Enum(b.clone()),
                            };
                        }
                    }
                }
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                }
            }
            ExprKind::ArrayLit(elems) => {
                let has_spread = elems.iter().any(|e| matches!(e.kind, ExprKind::Spread(_)));
                if !has_spread {
                    let first_val = elems.first().map(|e| self.emit_expr(e, fctx));
                    let elem_ty = first_val
                        .as_ref()
                        .map(|v| v.ty.clone())
                        .or_else(|| match &fctx.expected_ty {
                            Some(CgTy::DmArray(t)) => Some((**t).clone()),
                            _ => None,
                        })
                        .unwrap_or(CgTy::I64);
                    let arr_ty = CgTy::DmArray(Box::new(elem_ty.clone()));
                    let arr = self.alloc_agg(&arr_ty);
                    let esz = elem_ty
                        .byte_size(self.opts.target, &self.structs, &self.payload_enums)
                        .max(1);
                    let sz = self.opts.target.size_ty();
                    if elems.is_empty() {
                        // Zero-alloc inline empty `%DmArray` initialization (`data=null, len=0, cap=0, elem_size=esz`).
                        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                        writeln!(
                            self.body_ir,
                            "  store %DmArray zeroinitializer, ptr {}",
                            arr.reg
                        )
                        .unwrap();
                        let esz_gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {esz_gep} = getelementptr inbounds nuw %DmArray, ptr {}, i32 0, i32 3",
                            arr.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  store {sz} {esz}, ptr {esz_gep}, !tbaa !{hdr_tbaa}"
                        )
                        .unwrap();
                        return arr;
                    }
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_array_with_capacity(ptr {}, {sz} {esz}, {sz} {})",
                        arr.reg,
                        elems.len()
                    )
                    .unwrap();
                    let elem_droppable = self.is_droppable(&elem_ty);
                    if !elems.is_empty() && self.can_direct_gep_array_elem_checked(&elem_ty) {
                        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                        let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
                        let data_ptr = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {data_ptr} = load ptr, ptr {}, !tbaa !{hdr_tbaa}",
                            arr.reg
                        )
                        .unwrap();
                        if let Some(fv) = first_val {
                            if elem_droppable {
                                self.mark_expr_escaped(&elems[0], fctx);
                            }
                            let eptr = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {eptr} = getelementptr inbounds {elem_ll}, ptr {data_ptr}, {sz} 0"
                            )
                            .unwrap();
                            self.store_into_ptr(&eptr, &fv);
                        }
                        for (i, e) in elems.iter().enumerate().skip(1) {
                            let v = self.emit_expr(e, fctx);
                            if elem_droppable {
                                self.mark_expr_escaped(e, fctx);
                            }
                            let cv = self.coerce_val(v, &elem_ty);
                            let eptr = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {eptr} = getelementptr inbounds {elem_ll}, ptr {data_ptr}, {sz} {i}"
                            )
                            .unwrap();
                            self.store_into_ptr(&eptr, &cv);
                        }
                        let len_gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {len_gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                            arr.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  store {sz} {}, ptr {len_gep}, !tbaa !{hdr_tbaa}",
                            elems.len()
                        )
                        .unwrap();
                        self.emit_array_filled_assumes(&arr.reg, &elems.len().to_string());
                    } else {
                        if let Some(fv) = first_val {
                            if elem_droppable {
                                self.mark_expr_escaped(&elems[0], fctx);
                            }
                            let s = self.store_to_slot(&fv);
                            writeln!(
                                self.body_ir,
                                "  call void @dm_array_push(ptr {}, ptr {})",
                                arr.reg, s.ptr
                            )
                            .unwrap();
                        }
                        for e in elems.iter().skip(1) {
                            let v = self.emit_expr(e, fctx);
                            if elem_droppable {
                                self.mark_expr_escaped(e, fctx);
                            }
                            let cv = self.coerce_val(v, &elem_ty);
                            let s = self.store_to_slot(&cv);
                            writeln!(
                                self.body_ir,
                                "  call void @dm_array_push(ptr {}, ptr {})",
                                arr.reg, s.ptr
                            )
                            .unwrap();
                        }
                    }
                    arr
                } else {
                    // Array literal containing `...spread` elements
                    let mut pre_eval: Vec<(bool, Val)> = Vec::with_capacity(elems.len());
                    for e in elems {
                        match &e.kind {
                            ExprKind::Spread(inner) => {
                                let sv = self.emit_expr(inner, fctx);
                                pre_eval.push((true, sv));
                            }
                            _ => {
                                let v = self.emit_expr(e, fctx);
                                pre_eval.push((false, v));
                            }
                        }
                    }
                    let elem_ty = pre_eval
                        .iter()
                        .find_map(|(is_sp, v)| {
                            if *is_sp {
                                match &v.ty {
                                    CgTy::DmArray(t) | CgTy::FixedArray(t, _) => Some((**t).clone()),
                                    _ => None,
                                }
                            } else {
                                Some(v.ty.clone())
                            }
                        })
                        .or_else(|| match &fctx.expected_ty {
                            Some(CgTy::DmArray(t)) => Some((**t).clone()),
                            _ => None,
                        })
                        .unwrap_or(CgTy::I64);
                    let arr_ty = CgTy::DmArray(Box::new(elem_ty.clone()));
                    let arr = self.alloc_agg(&arr_ty);
                    let esz = elem_ty
                        .byte_size(self.opts.target, &self.structs, &self.payload_enums)
                        .max(1);
                    let sz = self.opts.target.size_ty();
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_array_with_capacity(ptr {}, {sz} {esz}, {sz} {})",
                        arr.reg,
                        elems.len().max(4)
                    )
                    .unwrap();
                    let elem_droppable = self.is_droppable(&elem_ty);
                    for (idx_e, (is_sp, v)) in pre_eval.into_iter().enumerate() {
                        if is_sp {
                            self.emit_push_spread_into_array(&arr.reg, &elem_ty, &v);
                        } else {
                            if elem_droppable {
                                self.mark_expr_escaped(&elems[idx_e], fctx);
                            }
                            let cv = self.coerce_val(v, &elem_ty);
                            let s = self.store_to_slot(&cv);
                            writeln!(
                                self.body_ir,
                                "  call void @dm_array_push(ptr {}, ptr {})",
                                arr.reg, s.ptr
                            )
                            .unwrap();
                        }
                    }
                    arr
                }
            }
            ExprKind::Tuple(elems) => {
                let vals: Vec<Val> = elems
                    .iter()
                    .map(|e| {
                        let v = self.emit_expr(e, fctx);
                        if self.is_droppable(&v.ty) {
                            self.mark_expr_escaped(e, fctx);
                        }
                        v
                    })
                    .collect();
                let tty = CgTy::Tuple(vals.iter().map(|v| v.ty.clone()).collect());
                let out = self.alloc_agg(&tty);
                let lt = tty.llvm_name(self.opts.target);
                for (i, v) in vals.iter().enumerate() {
                    let gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds {lt}, ptr {}, i32 0, i32 {i}",
                        out.reg
                    )
                    .unwrap();
                    self.store_into_ptr(&gep, v);
                }
                out
            }
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Neg => {
                    let v = self.emit_expr(inner, fctx);
                    if let CgTy::Struct(sname) | CgTy::Enum(sname) | CgTy::PayloadEnum(sname) =
                        &v.ty
                    {
                        let sname = sname.clone();
                        if let Some(meta) = self
                            .method_metas
                            .get(&(sname.clone(), "neg".to_string()))
                            .cloned()
                            .or_else(|| self.ensure_generic_method(&sname, "neg"))
                        {
                            let sp = self.self_ptr_for_val(&v);
                            return self.emit_direct_call_with_vals(
                                &meta,
                                Some(&sp),
                                Vec::new(),
                                fctx,
                            );
                        }
                    }
                    let t = self.fresh_tmp();
                    if v.ty.is_sub16_float() {
                        let sign_mask = if matches!(v.ty, CgTy::F4E2M1) { 8 } else { 128 };
                        writeln!(self.body_ir, "  {t} = xor i8 {}, {sign_mask}", v.reg).unwrap();
                    } else if v.ty.is_float() {
                        writeln!(
                            self.body_ir,
                            "  {t} = fneg {} {}",
                            v.ty.llvm_name(self.opts.target),
                            v.reg
                        )
                        .unwrap();
                    } else {
                        writeln!(
                            self.body_ir,
                            "  {t} = sub {} 0, {}",
                            v.ty.llvm_name(self.opts.target),
                            v.reg
                        )
                        .unwrap();
                    }
                    Val { reg: t, ty: v.ty }
                }
                UnaryOp::Not => {
                    let v = self.emit_expr(inner, fctx);
                    let b = self.coerce_to_i1(&v);
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = xor i1 {}, true", b.reg).unwrap();
                    Val {
                        reg: t,
                        ty: CgTy::I1,
                    }
                }
                UnaryOp::Take => {
                    let v = self.emit_expr(inner, fctx);
                    self.mark_expr_escaped(inner, fctx);
                    v
                }
                UnaryOp::Mut => self.emit_expr(inner, fctx),
                UnaryOp::Try => self.emit_try_expr(inner, fctx),
            },
            ExprKind::Binary { op, left, right } => {
                // Lazy null/none coalescing `opt ?? fallback`
                if *op == BinOp::Coalesce {
                    return self.emit_coalesce(left, right, fctx);
                }
                // Membership operator `x in container` (Range / Tuple / Array / Str / Map / Set)
                if *op == BinOp::In {
                    return self.emit_in_op(left, right, fctx);
                }
                // Option nil comparison `x == nil`, `x != nil`, `x == None`, `x != None`
                if matches!(op, BinOp::Eq | BinOp::Ne) {
                    if Self::is_nil_or_none_expr(right) {
                        if let ExprKind::Ident(name) = &left.kind {
                            if let Some(orig) = fctx.narrowed_option_origins.get(name).cloned() {
                                let orig_val = self.load_slot(&orig);
                                return if *op == BinOp::Eq {
                                    self.emit_option_is_none(&orig_val)
                                } else {
                                    self.emit_option_is_some(&orig_val)
                                };
                            }
                        }
                        let prev = fctx.expected_ty.take();
                        let lv = self.emit_expr(left, fctx);
                        fctx.expected_ty = prev;
                        if matches!(lv.ty, CgTy::Option(_)) {
                            return if *op == BinOp::Eq {
                                self.emit_option_is_none(&lv)
                            } else {
                                self.emit_option_is_some(&lv)
                            };
                        }
                        let rv = self.emit_expr(right, fctx);
                        return self.emit_binop(*op, lv, rv);
                    } else if Self::is_nil_or_none_expr(left) {
                        if let ExprKind::Ident(name) = &right.kind {
                            if let Some(orig) = fctx.narrowed_option_origins.get(name).cloned() {
                                let orig_val = self.load_slot(&orig);
                                return if *op == BinOp::Eq {
                                    self.emit_option_is_none(&orig_val)
                                } else {
                                    self.emit_option_is_some(&orig_val)
                                };
                            }
                        }
                        let prev = fctx.expected_ty.take();
                        let rv = self.emit_expr(right, fctx);
                        fctx.expected_ty = prev;
                        if matches!(rv.ty, CgTy::Option(_)) {
                            return if *op == BinOp::Eq {
                                self.emit_option_is_none(&rv)
                            } else {
                                self.emit_option_is_some(&rv)
                            };
                        }
                        let lv = self.emit_expr(left, fctx);
                        return self.emit_binop(*op, lv, rv);
                    }
                }
                // Short-circuiting logical `&&`, `||`, and `==>`
                if matches!(op, BinOp::And | BinOp::Or | BinOp::Implies) {
                    let lv = self.emit_expr(left, fctx);
                    let li1 = self.coerce_to_i1(&lv);
                    let init_val = if matches!(op, BinOp::Implies) {
                        Val {
                            reg: "true".to_string(),
                            ty: CgTy::I1,
                        }
                    } else {
                        li1.clone()
                    };
                    let res_slot = self.alloc_and_init_slot(&init_val);
                    let rhs_lbl = self.fresh_lbl("sc_rhs");
                    let end_lbl = self.fresh_lbl("sc_end");
                    if matches!(op, BinOp::And | BinOp::Implies) {
                        writeln!(
                            self.body_ir,
                            "  br i1 {}, label %{rhs_lbl}, label %{end_lbl}",
                            li1.reg
                        )
                        .unwrap();
                    } else {
                        writeln!(
                            self.body_ir,
                            "  br i1 {}, label %{end_lbl}, label %{rhs_lbl}",
                            li1.reg
                        )
                        .unwrap();
                    }
                    writeln!(self.body_ir, "{rhs_lbl}:").unwrap();
                    let rhs_narrows = if matches!(op, BinOp::And | BinOp::Implies) {
                        Self::extract_narrowings_when_true(left)
                    } else {
                        Self::extract_narrowings_when_false(left)
                    };
                    let rhs_saved = self.push_option_narrowings(&rhs_narrows, fctx);
                    let rv = self.emit_expr(right, fctx);
                    Self::pop_option_narrowings(rhs_saved, fctx);
                    if !fctx.terminated {
                        let ri1 = self.coerce_to_i1(&rv);
                        self.store_into_ptr(&res_slot.ptr, &ri1);
                        writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
                    }
                    fctx.terminated = false;
                    writeln!(self.body_ir, "{end_lbl}:").unwrap();
                    return self.load_slot(&res_slot);
                }
                // Fused `String << "<li>#{x}</li>"` (zero temp allocations, supports chaining!)
                if *op == BinOp::Shl {
                    if matches!(self.infer_lvalue_cgty(left, fctx), Some(CgTy::DmString)) {
                        if let Some((sptr, CgTy::DmString)) = self.emit_lvalue_ptr(left, fctx) {
                            if let ExprKind::InterpolatedString(parts) = &right.kind {
                                self.emit_string_push_interp_parts(&sptr, parts, fctx);
                            } else {
                                let rv = self.emit_expr(right, fctx);
                                self.emit_string_push_val(&sptr, rv.clone(), fctx);
                                self.drop_if_fresh_temp_string(right, &rv, fctx);
                            }
                            return Val {
                                reg: sptr,
                                ty: CgTy::DmString,
                            };
                        }
                    }
                    // Handle chained `s << a << b` where `left` is itself a `Shl` returning `DmString`
                    if matches!(left.kind, ExprKind::Binary { op: BinOp::Shl, .. }) {
                        let lv = self.emit_expr(left, fctx);
                        if matches!(lv.ty, CgTy::DmString) {
                            if let ExprKind::InterpolatedString(parts) = &right.kind {
                                self.emit_string_push_interp_parts(&lv.reg, parts, fctx);
                            } else {
                                let rv = self.emit_expr(right, fctx);
                                self.emit_string_push_val(&lv.reg, rv.clone(), fctx);
                                self.drop_if_fresh_temp_string(right, &rv, fctx);
                            }
                            return lv;
                        }
                        let rv = self.emit_expr(right, fctx);
                        return self.emit_binop(*op, lv, rv);
                    }
                }
                let did_coalesce = self.try_precheck_coalesced_array_bounds(expr, fctx);
                let lv = self.emit_expr(left, fctx);
                let rv = self.emit_expr(right, fctx);
                if did_coalesce {
                    fctx.coalesced_array_bounds.clear();
                }
                // Trait-based operator overloading for structs & enums
                if let CgTy::Struct(sname) | CgTy::Enum(sname) | CgTy::PayloadEnum(sname) =
                    &lv.ty
                {
                    let sname = sname.clone();
                    match op {
                        BinOp::Eq | BinOp::Ne => {
                            if let Some(meta) = self
                                .method_metas
                                .get(&(sname.clone(), "equals?".to_string()))
                                .cloned()
                                .or_else(|| self.ensure_generic_method(&sname, "equals?"))
                            {
                                let sp = self.self_ptr_for_val(&lv);
                                let eq = self.emit_direct_call_with_vals(
                                    &meta,
                                    Some(&sp),
                                    vec![rv],
                                    fctx,
                                );
                                if *op == BinOp::Ne {
                                    let ne = self.fresh_tmp();
                                    writeln!(self.body_ir, "  {ne} = xor i1 {}, true", eq.reg)
                                        .unwrap();
                                    return Val {
                                        reg: ne,
                                        ty: CgTy::I1,
                                    };
                                }
                                return eq;
                            }
                        }
                        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                            if let Some(meta) = self
                                .method_metas
                                .get(&(sname.clone(), "compare".to_string()))
                                .cloned()
                                .or_else(|| self.ensure_generic_method(&sname, "compare"))
                            {
                                let sp = self.self_ptr_for_val(&lv);
                                let cmp = self.emit_direct_call_with_vals(
                                    &meta,
                                    Some(&sp),
                                    vec![rv],
                                    fctx,
                                );
                                let pred = match op {
                                    BinOp::Lt => "slt",
                                    BinOp::Le => "sle",
                                    BinOp::Gt => "sgt",
                                    BinOp::Ge => "sge",
                                    _ => unreachable!(),
                                };
                                let t = self.fresh_tmp();
                                writeln!(
                                    self.body_ir,
                                    "  {t} = icmp {pred} i64 {}, 0",
                                    cmp.reg
                                )
                                .unwrap();
                                return Val {
                                    reg: t,
                                    ty: CgTy::I1,
                                };
                            }
                        }
                        BinOp::Add
                        | BinOp::Sub
                        | BinOp::Mul
                        | BinOp::Div
                        | BinOp::Rem
                        | BinOp::BitAnd
                        | BinOp::BitOr
                        | BinOp::BitXor
                        | BinOp::Shl
                        | BinOp::Shr => {
                            let mname = match op {
                                BinOp::Add => "add",
                                BinOp::Sub => "sub",
                                BinOp::Mul => "mul",
                                BinOp::Div => "div",
                                BinOp::Rem => "rem",
                                BinOp::BitAnd => "bit_and",
                                BinOp::BitOr => "bit_or",
                                BinOp::BitXor => "bit_xor",
                                BinOp::Shl => "shl",
                                BinOp::Shr => "shr",
                                _ => unreachable!(),
                            };
                            if let Some(meta) = self
                                .method_metas
                                .get(&(sname.clone(), mname.to_string()))
                                .cloned()
                                .or_else(|| self.ensure_generic_method(&sname, mname))
                            {
                                let sp = self.self_ptr_for_val(&lv);
                                return self.emit_direct_call_with_vals(
                                    &meta,
                                    Some(&sp),
                                    vec![rv],
                                    fctx,
                                );
                            }
                        }
                        _ => {}
                    }
                }
                if fctx.saturating_mode && matches!(op, BinOp::Add | BinOp::Sub) {
                    if let Some(sat_val) = self.try_emit_saturating_binop(*op, &lv, &rv) {
                        return sat_val;
                    }
                }
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    self.emit_verified_div_assumes(&lv, &rv, fctx);
                }
                if *op == BinOp::BitOr
                    && lv.ty.is_int()
                    && rv.ty.is_int()
                    && !matches!(lv.ty, CgTy::I1)
                    && !matches!(rv.ty, CgTy::I1)
                {
                    let common = Self::common_int_ty(*op, &lv.ty, &rv.ty);
                    let bits = common.int_bits();
                    if bits > 1 && bits <= 128 {
                        let l_mask = self.expr_possible_one_bits(left, bits, fctx)
                            & Self::cgty_possible_one_bits(&lv.ty, bits);
                        let r_mask = self.expr_possible_one_bits(right, bits, fctx)
                            & Self::cgty_possible_one_bits(&rv.ty, bits);
                        if (l_mask & r_mask) == 0 {
                            let l = self.coerce_val(lv, &common);
                            let r = self.coerce_val(rv, &common);
                            let lt = common.llvm_name(self.opts.target);
                            let t = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {t} = or disjoint {lt} {}, {}",
                                l.reg, r.reg
                            )
                            .unwrap();
                            return Val { reg: t, ty: common };
                        }
                    }
                }
                if matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul)
                    && fctx.is_verified
                    && !fctx.in_trusted_block
                    && !self.opts.runtime_contracts
                    && self.opts.opt_level.llvm_numeric() >= 2
                    && lv.ty.is_int()
                    && rv.ty.is_int()
                {
                    let (nsw, nuw) = self.proven_int_op_nowrap(*op, left, right, &lv.ty, &rv.ty, fctx);
                    if nsw || nuw {
                        self.stats.nsw_nuw_ops += 1;
                        return self.emit_binop_with_flags(*op, lv, rv, nsw, nuw);
                    }
                }
                self.emit_binop(*op, lv, rv)
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav,
            } => {
                if *safe_nav {
                    let prev_exp = fctx.expected_ty.take();
                    let bval = self.emit_expr(base, fctx);
                    fctx.expected_ty = prev_exp;
                    return self.emit_safe_nav(bval, field, &[], None, fctx);
                }
                // Static 0-arg namespace calls (e.g. `Clock.now_ms`, `Clock.monotonic_ns`, `Env.args_count`, `Ffi.null`)
                if let Some(v) = self.try_emit_factory_field_access(base, field) {
                    return v;
                }
                if let ExprKind::Ident(tname) = &base.kind {
                    if tname == "Clock" {
                        return self.emit_clock_call(field, &[], fctx);
                    }
                    if tname == "Env" && field == "args_count" {
                        return self.emit_env_call(field, &[], fctx);
                    }
                    if tname == "Ffi" && field == "null" {
                        return Val {
                            reg: "null".to_string(),
                            ty: CgTy::RawPtr,
                        };
                    }
                    if tname == "Target" {
                        return self.emit_target_call(field);
                    }
                    if tname == "Mem"
                        && matches!(field.as_str(), "compiler_fence" | "memory_fence")
                    {
                        return self.emit_mem_call(field, &[], &[], fctx);
                    }
                    if tname == "Atomic"
                        && matches!(
                            field.as_str(),
                            "fence_acquire" | "fence_release" | "fence_seq_cst"
                        )
                    {
                        return self.emit_atomic_call(field, &[], fctx);
                    }
                }
                if let Some(target_mod) = self.resolve_module_expr(base, Some(fctx)) {
                    if let Some(cv) = self.emit_module_const(&target_mod, field, fctx) {
                        return cv;
                    }
                    if let Some(meta) = self
                        .module_fn_metas
                        .get(&(target_mod, field.clone()))
                        .cloned()
                    {
                        let want_fn_ref = !meta.params.is_empty()
                            || matches!(fctx.expected_ty, Some(CgTy::Fn { .. }));
                        if want_fn_ref {
                            let p_tys: Vec<CgTy> =
                                meta.params.iter().map(|(_, _, t)| t.clone()).collect();
                            return Val {
                                reg: format!("@{}", meta.llvm_name),
                                ty: CgTy::Fn {
                                    params: p_tys,
                                    ret: Box::new(meta.ret.clone()),
                                },
                            };
                        }
                        return self.emit_direct_call(&meta, None, &[], fctx);
                    }
                }
                if let Some(tname) = self.resolve_type_expr_ident(base, Some(fctx)) {
                    if tname == "Cpu" {
                        return self.emit_cpu_call(field, &[], fctx);
                    }
                    if tname == "Gpu" {
                        return self.emit_gpu_call(field, &[], fctx);
                    }
                    if let Some(vty) = Self::simd_vec_alias_cgty(&tname) {
                        return self.emit_simd_vec_static_call(&vty, field, &[], fctx);
                    }
                    if let Some(emeta) = self
                        .extern_fns
                        .get(&(tname.clone(), field.clone()))
                        .cloned()
                    {
                        return self.emit_extern_call(&emeta, &[], fctx);
                    }
                    if let Some(meta) = self
                        .method_metas
                        .get(&(tname.clone(), field.clone()))
                        .cloned()
                    {
                        return self.emit_direct_call(&meta, Some("null"), &[], fctx);
                    }
                }
                // Static 0-arg methods on generic structs & `Vec[T, N].zero`
                if let ExprKind::Call {
                    callee: inner_callee,
                    type_args: base_targs,
                    ..
                } = &base.kind
                {
                    if let Some(bname) = self.resolve_type_expr_ident(inner_callee, Some(fctx)) {
                        if bname == "Vec" && !self.structs.contains_key("Vec") && base_targs.len() == 2 {
                            let vty = self.lower_vec_type_args(base_targs, &fctx.subst);
                            return self.emit_simd_vec_static_call(&vty, field, &[], fctx);
                        }
                        if self.generic_structs.contains_key(&bname) {
                            let mangled = self.instantiate_struct_from_type_args(
                                &bname,
                                base_targs,
                                &fctx.subst,
                            );
                            if let Some(meta) = self.ensure_generic_method(&mangled, field) {
                                return self.emit_direct_call(&meta, Some("null"), &[], fctx);
                            }
                        }
                    }
                }
                // Check static constructor `String.new`, `Array[T].new`, `Pool[T].new`
                if field == "new" {
                    if let Some(v) = self.try_emit_type_constructor(base, field, &[], fctx) {
                        return v;
                    }
                }
                if let Some(tname) = self.resolve_type_expr_ident(base, Some(fctx)) {
                    let is_known_type = self.structs.contains_key(&tname)
                        || self.generic_structs.contains_key(&tname)
                        || self.enums.contains_key(&tname)
                        || self.payload_enums.contains_key(&tname);
                    if is_known_type
                        && !self.is_const_name(&tname)
                        && !self.statics.contains_key(&tname)
                        && !self.fn_metas.contains_key(&tname)
                    {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "codegen error: unresolved associated function or method `{tname}.{field}`"
                                ),
                                expr.span,
                            )
                            .with_code("C0002"),
                        );
                        return Val {
                            reg: "0".to_string(),
                            ty: CgTy::I64,
                        };
                    }
                }
                // If `base` is an Option[T] narrowed to T, still allow explicit `.unwrap` / `.some?` / `.none?`!
                if let Some(v) = self.try_emit_narrowed_option_method(base, field, fctx) {
                    return v;
                }
                let bval = self.emit_expr(base, fctx);
                self.emit_field_or_method(bval, field, &[], None, fctx)
            }
            ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } => self.emit_call(callee, type_args, args, block.as_ref(), fctx),
            ExprKind::Index { base, index } => {
                if let Some((ptr, ty)) = self.emit_lvalue_ptr(expr, fctx) {
                    let alias_mds = if let ExprKind::Ident(arr_name) = &base.kind {
                        fctx.unchecked_arrays
                            .get(arr_name)
                            .and_then(|u| u.alias_mds)
                    } else {
                        None
                    };
                    return self.load_slot_with_alias(&LocalSlot { ptr, ty }, alias_mds);
                }
                let bval = self.emit_expr(base, fctx);
                match (&bval.ty, &index.kind) {
                    (
                        CgTy::DmBytes | CgTy::DmStr | CgTy::DmString,
                        ExprKind::Range {
                            start,
                            end,
                            inclusive,
                        },
                    ) => {
                        let sv = self.string_to_str(&bval);
                        let sz = self.opts.target.size_ty();
                        let s = start
                            .as_ref()
                            .map(|e| self.emit_expr(e, fctx))
                            .map(|v| self.coerce_size(v))
                            .unwrap_or(Val {
                                reg: "0".to_string(),
                                ty: CgTy::U64,
                            });
                        let e = if let Some(ee) = end {
                            let ev = self.emit_expr(ee, fctx);
                            let ez = self.coerce_size(ev);
                            if *inclusive {
                                let inc = self.fresh_tmp();
                                writeln!(self.body_ir, "  {inc} = add {sz} {}, 1", ez.reg).unwrap();
                                Val {
                                    reg: inc,
                                    ty: ez.ty,
                                }
                            } else {
                                ez
                            }
                        } else {
                            let len_t = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {len_t} = call {sz} @dm_rt_str_len(ptr {})",
                                sv.reg
                            )
                            .unwrap();
                            Val {
                                reg: len_t,
                                ty: CgTy::U64,
                            }
                        };
                        let out_ty = if matches!(bval.ty, CgTy::DmBytes) {
                            CgTy::DmBytes
                        } else {
                            CgTy::DmStr
                        };
                        let out = self.alloc_agg(&out_ty);
                        writeln!(
                            self.body_ir,
                            "  call void @dm_rt_str_slice(ptr {}, ptr {}, {sz} {}, {sz} {})",
                            out.reg, sv.reg, s.reg, e.reg
                        )
                        .unwrap();
                        out
                    }
                    (CgTy::DmBytes | CgTy::DmStr | CgTy::DmString, _) => {
                        let sv = self.string_to_str(&bval);
                        let idx = self.emit_expr(index, fctx);
                        let iv = self.coerce_size(idx);
                        self.emit_str_checked_byte_at(&sv.reg, &iv.reg)
                    }
                    (CgTy::Struct(sname), _) => {
                        if let Some(meta) = self
                            .method_metas
                            .get(&(sname.clone(), "index".to_string()))
                            .cloned()
                            .or_else(|| self.ensure_generic_method(sname, "index"))
                            .or_else(|| {
                                self.method_metas
                                    .get(&(sname.clone(), "get".to_string()))
                                    .cloned()
                                    .or_else(|| self.ensure_generic_method(sname, "get"))
                            })
                        {
                            let kv = self.emit_expr(index, fctx);
                            self.emit_direct_call_with_vals(&meta, Some(&bval.reg), vec![kv], fctx)
                        } else {
                            Val {
                                reg: "0".to_string(),
                                ty: CgTy::I64,
                            }
                        }
                    }
                    (CgTy::SimdVec(elem, n), _) => {
                        let idx = self.emit_expr(index, fctx);
                        let iv = self.coerce_val(idx, &CgTy::I64);
                        let vll = bval.ty.llvm_name(self.opts.target);
                        let clamped = self.fresh_tmp();
                        let t = self.fresh_tmp();
                        let mask = (*n as u64).saturating_sub(1);
                        if n.is_power_of_two() {
                            writeln!(self.body_ir, "  {clamped} = and i64 {}, {mask}", iv.reg)
                                .unwrap();
                        } else {
                            writeln!(self.body_ir, "  {clamped} = urem i64 {}, {n}", iv.reg)
                                .unwrap();
                        }
                        writeln!(
                            self.body_ir,
                            "  {t} = extractelement {vll} {}, i64 {clamped}",
                            bval.reg
                        )
                        .unwrap();
                        Val {
                            reg: t,
                            ty: (**elem).clone(),
                        }
                    }
                    _ => Val {
                        reg: "0".to_string(),
                        ty: CgTy::I64,
                    },
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => self.emit_if(cond, then_branch, elsifs, else_branch.as_deref(), fctx),
            ExprKind::Match { scrutinee, arms } => self.emit_match(scrutinee, arms, fctx),
            ExprKind::OrControl { expr: inner, fallback } => {
                self.emit_or_control(inner, fallback, fctx)
            }
            ExprKind::StructUpdate { base, updates } => {
                self.emit_struct_update(base, updates, fctx)
            }
            ExprKind::MapLit(entries) => self.emit_map_lit(entries, fctx),
            ExprKind::Yield(yargs) => self.emit_yield(yargs, fctx),
            ExprKind::Spread(inner) => self.emit_expr(inner, fctx),
            ExprKind::Lambda {
                params,
                param_types,
                ret_ty,
                body,
                block_body,
            } => self.emit_lambda(
                params,
                param_types,
                ret_ty.as_ref(),
                body,
                block_body.as_deref(),
                fctx,
            ),
            ExprKind::InlineAsm(asm) => {
                // Separate outputs first (LLVM convention), then inputs.
                let mut out_spec: Option<(String, String, CgTy)> = None;
                let mut in_specs: Vec<(String, String, Val)> = Vec::new();
                for op in &asm.operands {
                    match op {
                        AsmOperand::Out { name, reg, ty } => {
                            let cty = self.lower_type(ty, &fctx.subst);
                            out_spec = Some((name.clone(), reg.clone(), cty));
                        }
                        AsmOperand::In { name, reg, expr: in_e } => {
                            let v = self.emit_expr(in_e, fctx);
                            in_specs.push((name.clone(), reg.clone(), v));
                        }
                    }
                }

                let mut constraints: Vec<String> = Vec::new();
                // Escape literal `$` (e.g. AT&T immediates like `$1`) as `$$` BEFORE substituting `{name}` -> `$0`!
                let mut rendered_tmpl = asm.template.replace('$', "$$");
                let mut arg_strs: Vec<String> = Vec::new();
                let mut op_idx = 0usize;

                if let Some((ref name, ref reg, _)) = out_spec {
                    let c = if reg == "reg" {
                        "=r".to_string()
                    } else {
                        format!("={{{reg}}}")
                    };
                    constraints.push(c);
                    rendered_tmpl = rendered_tmpl.replace(&format!("{{{name}}}"), &format!("${op_idx}"));
                    op_idx += 1;
                }

                for (name, reg, val) in &in_specs {
                    let c = if reg == "reg" {
                        "r".to_string()
                    } else {
                        format!("{{{reg}}}")
                    };
                    constraints.push(c);
                    rendered_tmpl = rendered_tmpl.replace(&format!("{{{name}}}"), &format!("${op_idx}"));
                    let lt = val.ty.llvm_name(self.opts.target);
                    arg_strs.push(format!("{lt} {}", val.reg));
                    op_idx += 1;
                }

                for clob in &asm.clobbers {
                    constraints.push(format!("~{{{clob}}}"));
                }

                let escaped_tmpl = rendered_tmpl
                    .replace('\\', "\\5C")
                    .replace('"', "\\22")
                    .replace('\n', "\\0A");
                let dialect = if !asm.att_syntax
                    && matches!(self.opts.target, TargetArch::X86_64 | TargetArch::X86)
                {
                    " inteldialect"
                } else {
                    ""
                };
                let sideeffect = if asm.volatile { " sideeffect" } else { "" };
                let cstr = constraints.join(",");
                let args_joined = arg_strs.join(", ");

                if let Some((_, _, out_ty)) = out_spec {
                    let ret_ll = out_ty.llvm_name(self.opts.target);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call {ret_ll} asm{sideeffect}{dialect} \"{escaped_tmpl}\", \"{cstr}\"({args_joined})"
                    )
                    .unwrap();
                    Val { reg: t, ty: out_ty }
                } else {
                    writeln!(
                        self.body_ir,
                        "  call void asm{sideeffect}{dialect} \"{escaped_tmpl}\", \"{cstr}\"({args_joined})"
                    )
                    .unwrap();
                    Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    }
                }
            }
            ExprKind::TrustedBlock { body, .. } => {
                let prev_trusted = fctx.in_trusted_block;
                fctx.in_trusted_block = true;
                let mut last = Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
                for (i, s) in body.iter().enumerate() {
                    if i + 1 == body.len() {
                        if let StmtKind::Expr(e) = &s.kind {
                            last = self.emit_expr(e, fctx);
                            continue;
                        }
                    }
                    self.emit_stmt(s, fctx);
                }
                fctx.in_trusted_block = prev_trusted;
                last
            }
            ExprKind::SaturatingBlock { body } => {
                let prev_sat = fctx.saturating_mode;
                fctx.saturating_mode = true;
                let mut last = Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
                for (i, s) in body.iter().enumerate() {
                    if i + 1 == body.len() {
                        if let StmtKind::Expr(e) = &s.kind {
                            last = self.emit_expr(e, fctx);
                            continue;
                        }
                    }
                    self.emit_stmt(s, fctx);
                }
                fctx.saturating_mode = prev_sat;
                last
            }
            ExprKind::FastMathBlock { body } => {
                let prev_fm = self.in_fast_math;
                self.in_fast_math = true;
                let mut last = Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
                for (i, s) in body.iter().enumerate() {
                    if i + 1 == body.len() {
                        if let StmtKind::Expr(e) = &s.kind {
                            last = self.emit_expr(e, fctx);
                            continue;
                        }
                    }
                    self.emit_stmt(s, fctx);
                }
                self.in_fast_math = prev_fm;
                last
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                self.emit_dispatch_cpu(arms, fallback, fctx)
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                self.emit_dispatch_gpu(arms, fallback, fctx)
            }
            ExprKind::Forall { var, domain, body } => {
                self.emit_forall(var, domain, body, expr.span, fctx)
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            },
        }
    }

    fn emit_forall(
        &mut self,
        var: &str,
        domain: &Expr,
        body: &Expr,
        span: Span,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let prev_exp = fctx.expected_ty.take();
        let ExprKind::Range {
            start,
            end,
            inclusive,
        } = &domain.kind
        else {
            fctx.expected_ty = prev_exp;
            self.errors.push(
                Diagnostic::new(
                    "codegen error: unsupported `forall` domain (expected integer range `lo...hi` or `lo..hi`)",
                    span,
                )
                .with_code("C0002"),
            );
            return Val {
                reg: "false".to_string(),
                ty: CgTy::I1,
            };
        };

        let is_untyped_int_lit = |e: &Expr| -> bool {
            if let ExprKind::IntLit(s) = &e.kind {
                !(s.ends_with("u8")
                    || s.ends_with("u16")
                    || s.ends_with("u32")
                    || s.ends_with("u64")
                    || s.ends_with("u128")
                    || s.ends_with("i8")
                    || s.ends_with("i16")
                    || s.ends_with("i32")
                    || s.ends_with("i64")
                    || s.ends_with("i128"))
            } else {
                false
            }
        };

        let start_raw = start
            .as_ref()
            .map(|e| self.emit_expr(e, fctx))
            .unwrap_or(Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            });
        let end_raw = if let Some(ee) = end {
            self.emit_expr(ee, fctx)
        } else {
            let max_str = match &start_raw.ty {
                CgTy::I8 => i8::MAX.to_string(),
                CgTy::I16 => i16::MAX.to_string(),
                CgTy::I32 => i32::MAX.to_string(),
                CgTy::I64 => i64::MAX.to_string(),
                CgTy::I128 => i128::MAX.to_string(),
                CgTy::U8 => u8::MAX.to_string(),
                CgTy::U16 => u16::MAX.to_string(),
                CgTy::U32 => u32::MAX.to_string(),
                CgTy::U64 => u64::MAX.to_string(),
                CgTy::U128 => u128::MAX.to_string(),
                _ => i64::MAX.to_string(),
            };
            Val {
                reg: max_str,
                ty: start_raw.ty.clone(),
            }
        };

        let idx_ty = if start.as_deref().is_none_or(is_untyped_int_lit) && end_raw.ty.is_int() {
            end_raw.ty.clone()
        } else if end.as_deref().is_some_and(is_untyped_int_lit) && start_raw.ty.is_int() {
            start_raw.ty.clone()
        } else if start_raw.ty == end_raw.ty && start_raw.ty.is_int() {
            start_raw.ty.clone()
        } else if start_raw.ty.is_unsigned() && end_raw.ty.is_unsigned() {
            if start_raw.ty.int_bits().max(end_raw.ty.int_bits()) > 64 {
                CgTy::U128
            } else {
                CgTy::U64
            }
        } else if start_raw.ty.int_bits().max(end_raw.ty.int_bits()) > 64 {
            CgTy::I128
        } else {
            CgTy::I64
        };

        let start_val = self.coerce_val(start_raw, &idx_ty);
        let end_val = self.coerce_val(end_raw, &idx_ty);
        let idx_ll = idx_ty.llvm_name(self.opts.target);
        let cmp_op = if idx_ty.is_unsigned() {
            if *inclusive { "icmp ule" } else { "icmp ult" }
        } else if *inclusive {
            "icmp sle"
        } else {
            "icmp slt"
        };

        let res_slot = self.alloc_and_init_slot(&Val {
            reg: "true".to_string(),
            ty: CgTy::I1,
        });
        let idx_slot = self.alloc_and_init_slot(&start_val);

        let cond_l = self.fresh_lbl("forall_c");
        let body_l = self.fresh_lbl("forall_b");
        let fail_l = self.fresh_lbl("forall_fail");
        let step_l = self.fresh_lbl("forall_s");
        let end_l = self.fresh_lbl("forall_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let cur = self.load_slot(&idx_slot);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = {cmp_op} {idx_ll} {}, {}",
            cur.reg, end_val.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let prev_var = fctx.locals.insert(var.to_string(), idx_slot.clone());
        let prev_narrow = fctx.narrowed_option_origins.remove(var);
        fctx.drop_scopes.push(Vec::new());
        let bv = self.emit_expr(body, fctx);
        let bi1 = self.coerce_to_i1(&bv);
        let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
        if let Some(old_slot) = prev_var {
            fctx.locals.insert(var.to_string(), old_slot);
        } else {
            fctx.locals.remove(var);
        }
        if let Some(old_narrow) = prev_narrow {
            fctx.narrowed_option_origins
                .insert(var.to_string(), old_narrow);
        }
        if !fctx.terminated {
            self.emit_drop_scope_vars(&iter_drops);
            writeln!(
                self.body_ir,
                "  br i1 {}, label %{step_l}, label %{fail_l}",
                bi1.reg
            )
            .unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{fail_l}:").unwrap();
        writeln!(self.body_ir, "  store i1 false, ptr {}", res_slot.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{end_l}").unwrap();

        writeln!(self.body_ir, "{step_l}:").unwrap();
        let cur2 = self.load_slot(&idx_slot);
        if *inclusive && end.is_some() {
            let at_end = self.fresh_tmp();
            let inc_l = self.fresh_lbl("forall_inc");
            writeln!(
                self.body_ir,
                "  {at_end} = icmp eq {idx_ll} {}, {}",
                cur2.reg, end_val.reg
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {at_end}, label %{end_l}, label %{inc_l}"
            )
            .unwrap();
            writeln!(self.body_ir, "{inc_l}:").unwrap();
        }
        let next = self.fresh_tmp();
        writeln!(self.body_ir, "  {next} = add {idx_ll} {}, 1", cur2.reg).unwrap();
        writeln!(self.body_ir, "  store {idx_ll} {next}, ptr {}", idx_slot.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        fctx.expected_ty = prev_exp;
        self.load_slot(&res_slot)
    }
}
