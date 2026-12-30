use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use demantoid_ast::*;

use crate::*;

impl LlvmCodegen {
    pub(crate) fn extract_dotted_mod_name(expr: &Expr) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.clone()),
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => {
                let prefix = Self::extract_dotted_mod_name(base)?;
                Some(format!("{prefix}.{field}"))
            }
            _ => None,
        }
    }

    pub(crate) fn is_local_root(expr: &Expr, fctx: &FnEmitCtx) -> bool {
        match &expr.kind {
            ExprKind::Ident(s) => {
                fctx.locals.contains_key(s) || fctx.narrowed_option_origins.contains_key(s)
            }
            ExprKind::FieldAccess { base, .. } => Self::is_local_root(base, fctx),
            _ => false,
        }
    }

    pub(crate) fn resolve_module_expr(&self, expr: &Expr, fctx: Option<&FnEmitCtx>) -> Option<String> {
        if let Some(ctx) = fctx {
            if Self::is_local_root(expr, ctx) {
                return None;
            }
        }
        let dotted = Self::extract_dotted_mod_name(expr)?;
        if let Some(target) = self.import_aliases.get(&dotted) {
            return Some(target.clone());
        }
        if self.import_aliases.values().any(|m| m == &dotted)
            || self.known_module_names.contains(&dotted)
        {
            return Some(dotted);
        }
        None
    }

    pub(crate) fn is_const_name(&self, name: &str) -> bool {
        self.module_const_decls
            .contains_key(&(self.current_module.clone(), name.to_string()))
            || self.const_decls.contains_key(name)
            || self.consts.contains_key(name)
    }

    pub(crate) fn emit_module_const(
        &mut self,
        target_mod: &str,
        name: &str,
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        let key = (target_mod.to_string(), name.to_string());
        let (cty_ast, cexpr) = self.module_const_decls.get(&key).cloned()?;
        let cty = self.lower_type(&cty_ast, &HashMap::new());
        if cty.is_int() {
            if let Some(&cval) = self.module_consts.get(&key) {
                return Some(Val {
                    reg: cval.to_string(),
                    ty: cty,
                });
            }
        }
        let prev_mod = std::mem::replace(&mut self.current_module, target_mod.to_string());
        let prev_exp = fctx.expected_ty.replace(cty.clone());
        let v = self.emit_expr(&cexpr, fctx);
        fctx.expected_ty = prev_exp;
        self.current_module = prev_mod;
        Some(self.coerce_val(v, &cty))
    }

    pub(crate) fn emit_const_ident_val(&mut self, name: &str, fctx: &mut FnEmitCtx) -> Option<Val> {
        let cur_mod = self.current_module.clone();
        if let Some(v) = self.emit_module_const(&cur_mod, name, fctx) {
            return Some(v);
        }
        if let Some((cty_ast, cexpr)) = self.const_decls.get(name).cloned() {
            let cty = self.lower_type(&cty_ast, &HashMap::new());
            if cty.is_int() {
                if let Some(&cval) = self.consts.get(name) {
                    return Some(Val {
                        reg: cval.to_string(),
                        ty: cty,
                    });
                }
            }
            let prev = fctx.expected_ty.replace(cty.clone());
            let v = self.emit_expr(&cexpr, fctx);
            fctx.expected_ty = prev;
            return Some(self.coerce_val(v, &cty));
        }
        if let Some(&cval) = self.consts.get(name) {
            return Some(Val {
                reg: cval.to_string(),
                ty: CgTy::I64,
            });
        }
        None
    }

    pub(crate) fn pattern_needs_match_check(&self, pat: &Pattern) -> bool {
        match pat {
            Pattern::Wildcard => false,
            Pattern::Ident(name) => self.is_const_name(name),
            _ => true,
        }
    }

    /// Resolves `TypeName` or module-qualified `mod_alias.TypeName` / `std.foo.TypeName` to `TypeName`.
    pub(crate) fn resolve_type_expr_ident(&self, expr: &Expr, fctx: Option<&FnEmitCtx>) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(s) => {
                if fctx.is_some_and(|ctx| {
                    ctx.locals.contains_key(s) || ctx.narrowed_option_origins.contains_key(s)
                }) {
                    None
                } else {
                    Some(s.clone())
                }
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => {
                if self.resolve_module_expr(base, fctx).is_some() {
                    Some(field.clone())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub(crate) fn is_compile_time_zero_lit(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::IntLit(raw) => parse_int_literal_u128(raw) == Some(0),
            ExprKind::FloatLit(raw) => {
                let trimmed = raw
                    .trim_end_matches(|c: char| {
                        !c.is_ascii_digit() && c != '.' && c != 'e' && c != 'E' && c != '+' && c != '-'
                    })
                    .replace('_', "");
                trimmed
                    .parse::<f64>()
                    .is_ok_and(|f| f == 0.0 && f.is_sign_positive())
            }
            ExprKind::BoolLit(false) => true,
            ExprKind::CharLit('\0') => true,
            ExprKind::Unary {
                op: UnaryOp::Neg,
                expr: inner,
            } => matches!(&inner.kind, ExprKind::IntLit(raw) if parse_int_literal_u128(raw) == Some(0)),
            _ => false,
        }
    }

    pub(crate) fn emit_array_filled(
        &mut self,
        explicit_elem_ty: Option<CgTy>,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
        let n_raw = self.emit_expr(&args[0].value, fctx);
        let n_sz = self.coerce_size(n_raw);

        let is_zero_lit = Self::is_compile_time_zero_lit(&args[1].value);
        if is_zero_lit {
            if let Some(ref elem_ty) = explicit_elem_ty {
                if !self.is_droppable(elem_ty) {
                    let arr_ty = CgTy::DmArray(Box::new(elem_ty.clone()));
                    let out = self.alloc_agg(&arr_ty);
                    let esz = elem_ty
                        .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
                        .max(1);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_array_filled_zero(ptr {}, {sz} {esz}, {sz} {})",
                        out.reg, n_sz.reg
                    )
                    .unwrap();
                    self.emit_array_filled_assumes(&out.reg, &n_sz.reg);
                    return out;
                }
            }
        }

        let prev_exp = fctx.expected_ty.take();
        if let Some(ref et) = explicit_elem_ty {
            fctx.expected_ty = Some(et.clone());
        }
        let fill_val = self.emit_expr(&args[1].value, fctx);
        fctx.expected_ty = prev_exp;
        let elem_ty = explicit_elem_ty.unwrap_or_else(|| fill_val.ty.clone());
        let arr_ty = CgTy::DmArray(Box::new(elem_ty.clone()));
        let out = self.alloc_agg(&arr_ty);
        let esz = elem_ty
            .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
            .max(1);

        if is_zero_lit && !self.is_droppable(&elem_ty) {
            writeln!(
                self.body_ir,
                "  call void @dm_rt_array_filled_zero(ptr {}, {sz} {esz}, {sz} {})",
                out.reg, n_sz.reg
            )
            .unwrap();
            self.emit_array_filled_assumes(&out.reg, &n_sz.reg);
            return out;
        }

        let coerced = self.coerce_val(fill_val, &elem_ty);
        writeln!(
            self.body_ir,
            "  call void @dm_rt_array_with_capacity(ptr {}, {sz} {esz}, {sz} {})",
            out.reg, n_sz.reg
        )
        .unwrap();

        if matches!(elem_ty, CgTy::U8 | CgTy::I8 | CgTy::I1) {
            let byte_reg = if matches!(elem_ty, CgTy::I1) {
                let z = self.fresh_tmp();
                writeln!(self.body_ir, "  {z} = zext i1 {} to i8", coerced.reg).unwrap();
                z
            } else {
                coerced.reg.clone()
            };
            let nz = self.fresh_tmp();
            let set_lbl = self.fresh_lbl("arr_fill_memset");
            let done_lbl = self.fresh_lbl("arr_fill_done");
            writeln!(self.body_ir, "  {nz} = icmp ne {sz} {}, 0", n_sz.reg).unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {nz}, label %{set_lbl}, label %{done_lbl}"
            )
            .unwrap();
            writeln!(self.body_ir, "{set_lbl}:").unwrap();
            let data_ptr = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {data_ptr} = load ptr, ptr {}, !tbaa !{hdr_tbaa}",
                out.reg
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  call void @llvm.memset.p0.{sz}(ptr {data_ptr}, i8 {byte_reg}, {sz} {}, i1 false)",
                n_sz.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
            writeln!(self.body_ir, "{done_lbl}:").unwrap();
        } else if !matches!(elem_ty, CgTy::Void) {
            let data_ptr = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {data_ptr} = load ptr, ptr {}, !tbaa !{hdr_tbaa}",
                out.reg
            )
            .unwrap();
            let pre_lbl = self.fresh_lbl("arr_fill_pre");
            let cond_lbl = self.fresh_lbl("arr_fill_cond");
            let body_lbl = self.fresh_lbl("arr_fill_body");
            let end_lbl = self.fresh_lbl("arr_fill_end");
            writeln!(self.body_ir, "  br label %{pre_lbl}").unwrap();
            writeln!(self.body_ir, "{pre_lbl}:").unwrap();
            writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
            writeln!(self.body_ir, "{cond_lbl}:").unwrap();
            let idx = self.fresh_tmp();
            let next_idx = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {idx} = phi {sz} [ 0, %{pre_lbl} ], [ {next_idx}, %{body_lbl} ]"
            )
            .unwrap();
            let cmp = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {cmp} = icmp ult {sz} {idx}, {}",
                n_sz.reg
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {cmp}, label %{body_lbl}, label %{end_lbl}"
            )
            .unwrap();
            writeln!(self.body_ir, "{body_lbl}:").unwrap();
            let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
            let eptr = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {eptr} = getelementptr inbounds nuw {elem_ll}, ptr {data_ptr}, {sz} {idx}"
            )
            .unwrap();
            if elem_ty.is_aggregate() {
                writeln!(
                    self.body_ir,
                    "  call void @llvm.memcpy.p0.p0.{sz}(ptr {eptr}, ptr {}, {sz} {esz}, i1 false)",
                    coerced.reg
                )
                .unwrap();
            } else {
                writeln!(
                    self.body_ir,
                    "  store {elem_ll} {}, ptr {eptr}",
                    coerced.reg
                )
                .unwrap();
            }
            writeln!(self.body_ir, "  {next_idx} = add nuw {sz} {idx}, 1").unwrap();
            writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
            writeln!(self.body_ir, "{end_lbl}:").unwrap();
        }

        let len_gep = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {}, i32 0, i32 1",
            out.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  store {sz} {}, ptr {len_gep}, !tbaa !{hdr_tbaa}",
            n_sz.reg
        )
        .unwrap();
        self.emit_array_filled_assumes(&out.reg, &n_sz.reg);
        out
    }

    pub(crate) fn try_emit_type_constructor(
        &mut self,
        base: &Expr,
        field: &str,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        if let Some(name) = self.resolve_type_expr_ident(base, Some(fctx)) {
            if name == "Array" && field == "filled" && args.len() >= 2 {
                return Some(self.emit_array_filled(None, args, fctx));
            }
            if name == "Shared" && field == "new" && !args.is_empty() {
                return Some(self.emit_shared_new(None, &args[0], fctx));
            }
            if name == "Box"
                && field == "new"
                && !args.is_empty()
                && !self.structs.contains_key("Box")
                && !self.generic_structs.contains_key("Box")
            {
                return Some(self.emit_box_new(None, &args[0], fctx));
            }
            if self.structs.contains_key(&name) {
                return Some(self.emit_struct_init(&name, args, fctx));
            }
            if self.generic_structs.contains_key(&name) {
                return Some(self.emit_inferred_generic_struct_init(&name, args, fctx));
            }
            if name == "String" {
                let out = self.alloc_agg(&CgTy::DmString);
                if let Some(a0) = args.first() {
                    let cap = self.emit_expr(&a0.value, fctx);
                    let cap_i64 = self.coerce_val(cap, &CgTy::I64);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_string_with_capacity(ptr {}, i64 {})",
                        out.reg, cap_i64.reg
                    )
                    .unwrap();
                } else {
                    self.emit_string_new(&out.reg);
                }
                return Some(out);
            }
            if name == "FixedArray" {
                return Some(self.emit_fixed_array_filled(None, args, fctx));
            }
            return None;
        }
        match &base.kind {
            ExprKind::Call {
                callee, type_args, ..
            } => {
                if let Some(name) = self.resolve_type_expr_ident(callee, Some(fctx)) {
                    if name == "Array" {
                        let elem_ty = type_args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, &fctx.subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        if field == "filled" && args.len() >= 2 {
                            return Some(self.emit_array_filled(Some(elem_ty), args, fctx));
                        }
                        let arr_ty = CgTy::DmArray(Box::new(elem_ty.clone()));
                        let out = self.alloc_agg(&arr_ty);
                        let esz = elem_ty
                            .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
                            .max(1);
                        let sz = self.opts.target.size_ty();
                        if let Some(a0) = args.first() {
                            let cap = self.emit_expr(&a0.value, fctx);
                            let c = self.coerce_size(cap);
                            writeln!(
                                self.body_ir,
                                "  call void @dm_rt_array_with_capacity(ptr {}, {sz} {esz}, {sz} {})",
                                out.reg, c.reg
                            )
                            .unwrap();
                            self.emit_array_init_assumes(&out.reg, Some(&c.reg));
                        } else {
                            writeln!(
                                self.body_ir,
                                "  call void @dm_rt_array_new(ptr {}, {sz} {esz})",
                                out.reg
                            )
                            .unwrap();
                            self.emit_array_init_assumes(&out.reg, None);
                        }
                        return Some(out);
                    }
                    if name == "Pool" {
                        let elem_ty = type_args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, &fctx.subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        let pool_ty = CgTy::DmPool(Box::new(elem_ty.clone()));
                        let out = self.alloc_agg(&pool_ty);
                        let esz = elem_ty
                            .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
                            .max(1);
                        let sz = self.opts.target.size_ty();
                        writeln!(
                            self.body_ir,
                            "  call void @dm_rt_pool_new(ptr {}, {sz} {esz})",
                            out.reg
                        )
                        .unwrap();
                        return Some(out);
                    }
                    if name == "Shared" && field == "new" && !args.is_empty() {
                        let explicit_ty = type_args.first().and_then(|a| match a {
                            TypeArg::Type(t) => Some(self.lower_type(t, &fctx.subst)),
                            _ => None,
                        });
                        return Some(self.emit_shared_new(explicit_ty, &args[0], fctx));
                    }
                    if name == "Box"
                        && field == "new"
                        && !args.is_empty()
                        && !self.structs.contains_key("Box")
                        && !self.generic_structs.contains_key("Box")
                    {
                        let explicit_ty = type_args.first().and_then(|a| match a {
                            TypeArg::Type(t) => Some(self.lower_type(t, &fctx.subst)),
                            _ => None,
                        });
                        return Some(self.emit_box_new(explicit_ty, &args[0], fctx));
                    }
                    if self.generic_structs.contains_key(&name) {
                        let mangled =
                            self.instantiate_struct_from_type_args(&name, type_args, &fctx.subst);
                        return Some(self.emit_struct_init(&mangled, args, fctx));
                    }
                    if name == "FixedArray" {
                        let explicit_elem = type_args.first().and_then(|a| match a {
                            TypeArg::Type(t) => Some(self.lower_type(t, &fctx.subst)),
                            _ => None,
                        });
                        let explicit_n = type_args.get(1).and_then(|a| match a {
                            TypeArg::ConstExpr(e) => self.eval_const_i64(e).map(|v| v.max(0) as usize),
                            _ => None,
                        });
                        let explicit = match (explicit_elem, explicit_n) {
                            (Some(e), Some(n)) => Some((e, n)),
                            _ => None,
                        };
                        return Some(self.emit_fixed_array_filled(explicit, args, fctx));
                    }
                    if name == "Handle" {
                        let elem_ty = type_args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, &fctx.subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        let h_ty = CgTy::DmHandle(Box::new(elem_ty));
                        return Some(self.zero_val(&h_ty));
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn emit_fixed_array_filled(
        &mut self,
        explicit: Option<(CgTy, usize)>,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let prev_exp = fctx.expected_ty.take();
        if let Some((ref e, _)) = explicit {
            fctx.expected_ty = Some(e.clone());
        } else if let Some(CgTy::FixedArray(ref e, _)) = prev_exp {
            fctx.expected_ty = Some((**e).clone());
        }
        let fill_val = args
            .first()
            .map(|a| self.emit_expr(&a.value, fctx))
            .unwrap_or(Val {
                reg: "0".to_string(),
                ty: CgTy::U8,
            });
        fctx.expected_ty = prev_exp;
        let (elem_ty, n) = if let Some((e, n)) = explicit {
            (e, n)
        } else {
            match &fctx.expected_ty {
                Some(CgTy::FixedArray(e, n)) => ((**e).clone(), *n),
                _ => (fill_val.ty.clone(), 256),
            }
        };
        let ty = CgTy::FixedArray(Box::new(elem_ty.clone()), n);
        let is_trivial_zero = args.is_empty()
            || (!elem_ty.is_aggregate()
                && matches!(fill_val.reg.as_str(), "0" | "0.0" | "false" | "null"));
        if is_trivial_zero || n == 0 {
            return self.zero_val(&ty);
        }
        let out = self.alloc_agg(&ty);
        let coerced = self.coerce_val(fill_val, &elem_ty);
        let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
        let idx_slot = self.store_to_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });
        let cond_l = self.fresh_lbl("fa_fill_cond");
        let body_l = self.fresh_lbl("fa_fill_body");
        let end_l = self.fresh_lbl("fa_fill_end");
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let cur = self.load_slot(&idx_slot);
        let cmp = self.fresh_tmp();
        writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {n}", cur.reg).unwrap();
        writeln!(self.body_ir, "  br i1 {cmp}, label %{body_l}, label %{end_l}").unwrap();
        writeln!(self.body_ir, "{body_l}:").unwrap();
        let eptr = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {eptr} = getelementptr inbounds [{n} x {elem_ll}], ptr {}, i64 0, i64 {}",
            out.reg, cur.reg
        )
        .unwrap();
        if elem_ty.is_aggregate() {
            let esz = elem_ty
                .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
                .max(1);
            let sz_ty = self.opts.target.size_ty();
            writeln!(
                self.body_ir,
                "  call void @llvm.memcpy.p0.p0.{sz_ty}(ptr {eptr}, ptr {}, {sz_ty} {esz}, i1 false)",
                coerced.reg
            )
            .unwrap();
        } else if !matches!(elem_ty, CgTy::Void) {
            writeln!(self.body_ir, "  store {elem_ll} {}, ptr {eptr}", coerced.reg).unwrap();
        }
        let next_i = self.fresh_tmp();
        writeln!(self.body_ir, "  {next_i} = add i64 {}, 1", cur.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {next_i}, ptr {}", idx_slot.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{end_l}:").unwrap();
        out
    }

    pub(crate) fn emit_inferred_generic_struct_init(
        &mut self,
        base_name: &str,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let st_decl = self.generic_structs[base_name].clone();
        let eval_args: Vec<(Option<String>, Val)> = args
            .iter()
            .map(|a| {
                let v = self.emit_expr(&a.value, fctx);
                (a.name.clone(), v)
            })
            .collect();
        let mut generic_names = HashSet::new();
        for gp in &st_decl.generics {
            if let GenericParam::Type { name, .. } = gp {
                generic_names.insert(name.clone());
            }
        }
        let mut subst = HashMap::new();
        for (pos, (aname, val)) in eval_args.iter().enumerate() {
            let field = if let Some(n) = aname {
                st_decl.fields.iter().find(|f| &f.name == n)
            } else {
                st_decl.fields.get(pos)
            };
            if let Some(f) = field {
                self.unify_type_expr(&f.ty, &val.ty, &generic_names, &mut subst);
            }
        }
        let concrete: Vec<CgTy> = st_decl
            .generics
            .iter()
            .filter_map(|gp| match gp {
                GenericParam::Type { name, .. } => {
                    Some(subst.get(name).cloned().unwrap_or(CgTy::I64))
                }
                _ => None,
            })
            .collect();
        let mangled = self.instantiate_struct(base_name, &concrete);
        let layout = self.structs[&mangled].clone();
        let sty = CgTy::Struct(mangled.clone());
        let out = self.zero_val(&sty);
        for (pos, (aname, val)) in eval_args.into_iter().enumerate() {
            let fidx = if let Some(ref n) = aname {
                layout.fields.iter().position(|(fnm, _)| fnm == n)
            } else {
                Some(pos)
            };
            if let Some(idx) = fidx {
                if let Some((_, fty)) = layout.fields.get(idx) {
                    let c = self.coerce_val(val, fty);
                    let c = if let Some(arg) = args.get(pos) {
                        self.materialize_owned_sink(&arg.value, c, fctx)
                    } else {
                        c
                    };
                    let lidx = layout.llvm_field_idx(idx);
                    let gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %struct.{mangled}, ptr {}, i32 0, i32 {lidx}",
                        out.reg
                    )
                    .unwrap();
                    if layout.packed && !c.ty.is_aggregate() {
                        let lt = c.ty.llvm_name(self.opts.target);
                        writeln!(self.body_ir, "  store {lt} {}, ptr {gep}, align 1", c.reg)
                            .unwrap();
                    } else {
                        self.store_into_ptr(&gep, &c);
                    }
                }
            }
        }
        out
    }

    pub(crate) fn emit_struct_init(&mut self, name: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        let layout = self.structs[name].clone();
        let sty = CgTy::Struct(name.to_string());
        // Consume any direct RVO destination BEFORE evaluating field arguments so nested
        // constructors cannot steal `%_ret`.
        let rvo_dest = fctx.rvo_dest.take();
        let out = if let Some(dest) = rvo_dest.filter(|_| fctx.ret_ty == sty) {
            if args.len() < layout.fields.len() {
                writeln!(
                    self.body_ir,
                    "  store %struct.{name} zeroinitializer, ptr {dest}"
                )
                .unwrap();
            }
            Val {
                reg: dest,
                ty: sty.clone(),
            }
        } else {
            self.zero_val(&sty)
        };

        for (pos, arg) in args.iter().enumerate() {
            let fidx = if let Some(ref aname) = arg.name {
                layout.fields.iter().position(|(n, _)| n == aname)
            } else {
                Some(pos)
            };
            let target_fty = fidx.and_then(|idx| layout.fields.get(idx).map(|(_, t)| t.clone()));
            let prev_exp = fctx.expected_ty.take();
            fctx.expected_ty = target_fty;
            let val = self.emit_expr(&arg.value, fctx);
            fctx.expected_ty = prev_exp;
            if let Some(idx) = fidx {
                if let Some((_, fty)) = layout.fields.get(idx) {
                    let c = self.coerce_and_materialize_sink(&arg.value, val, fty, fctx);
                    let lidx = layout.llvm_field_idx(idx);
                    let gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds nuw %struct.{name}, ptr {}, i32 0, i32 {lidx}",
                        out.reg
                    )
                    .unwrap();
                    if layout.packed && !c.ty.is_aggregate() {
                        let lt = c.ty.llvm_name(self.opts.target);
                        writeln!(self.body_ir, "  store {lt} {}, ptr {gep}, align 1", c.reg)
                            .unwrap();
                    } else {
                        self.store_into_ptr(&gep, &c);
                    }
                }
            }
        }
        out
    }

    pub(crate) fn ensure_shared_drop_fn(&mut self, elem_ty: &CgTy) -> Option<String> {
        if !self.is_droppable(elem_ty) {
            return None;
        }
        let mangle = elem_ty.mangle();
        if let Some(existing) = self.shared_drop_fns.get(&mangle) {
            return Some(existing.clone());
        }
        let fn_name = format!("__dm_shared_drop_{mangle}");
        self.shared_drop_fns.insert(mangle, fn_name.clone());

        let saved_body = std::mem::take(&mut self.body_ir);
        let saved_allocas = std::mem::take(&mut self.entry_allocas);
        self.emit_drop_call("%p", elem_ty);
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
        Some(fn_name)
    }

    pub(crate) fn emit_shared_new(
        &mut self,
        explicit_elem: Option<CgTy>,
        arg: &Arg,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let prev_exp = fctx.expected_ty.take();
        if let Some(ref et) = explicit_elem {
            fctx.expected_ty = Some(et.clone());
        }
        let raw_val = self.emit_expr(&arg.value, fctx);
        fctx.expected_ty = prev_exp;

        let elem_ty = explicit_elem.unwrap_or_else(|| raw_val.ty.clone());
        let coerced = self.coerce_val(raw_val, &elem_ty);
        let owned = self.materialize_owned_sink(&arg.value, coerced, fctx);
        let slot = self.store_to_slot(&owned);

        let sz = self.opts.target.size_ty();
        let esz = elem_ty.byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums);
        let ealign = elem_ty
            .align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
            .max(1);
        let drop_fn = match self.ensure_shared_drop_fn(&elem_ty) {
            Some(name) => format!("@{name}"),
            None => "null".to_string(),
        };
        let res = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {res} = call ptr @dm_shared_new(ptr {}, {sz} {esz}, {sz} {ealign}, ptr {drop_fn})",
            slot.ptr
        )
        .unwrap();
        Val {
            reg: res,
            ty: CgTy::DmShared(Box::new(elem_ty)),
        }
    }

    pub(crate) fn emit_box_new(
        &mut self,
        explicit_elem: Option<CgTy>,
        arg: &Arg,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let prev_exp = fctx.expected_ty.take();
        if let Some(ref et) = explicit_elem {
            fctx.expected_ty = Some(et.clone());
        }
        let raw_val = self.emit_expr(&arg.value, fctx);
        fctx.expected_ty = prev_exp;

        let elem_ty = explicit_elem.unwrap_or_else(|| raw_val.ty.clone());
        let coerced = self.coerce_val(raw_val, &elem_ty);
        let owned = self.materialize_owned_sink(&arg.value, coerced, fctx);
        self.emit_box_value(owned)
    }
}
