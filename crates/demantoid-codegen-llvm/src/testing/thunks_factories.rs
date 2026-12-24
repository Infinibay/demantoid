use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use demantoid_ast::*;
use demantoid_typeck::factory_seq_hash;

use crate::{CgTy, FnEmitCtx, LlvmCodegen, LocalSlot, Val};

impl LlvmCodegen {

    // ========================================================================
    // 4. MVS-Safe Clone / Drop / Eq / Format Thunk Generators
    // ========================================================================

    pub(crate) fn val_to_slot_ptr(&mut self, val: &Val) -> String {
        if val.ty.is_aggregate() {
            val.reg.clone()
        } else {
            let s = self.fresh_tmp();
            let lt = val.ty.llvm_name(self.opts.target);
            writeln!(self.entry_allocas, "  {s} = alloca {lt}").unwrap();
            writeln!(self.body_ir, "  store {lt} {}, ptr {s}", val.reg).unwrap();
            s
        }
    }

    pub(crate) fn emit_const_dmstr(&mut self, text: &str) -> Val {
        let (gname, len) = self.intern_cstring(text);
        let sz = self.opts.target.size_ty();
        let slot = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {slot} = alloca %DmStr").unwrap();
        let g0 = self.fresh_tmp();
        let g1 = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {g0} = getelementptr inbounds %DmStr, ptr {slot}, i32 0, i32 0"
        )
        .unwrap();
        writeln!(self.body_ir, "  store ptr {gname}, ptr {g0}").unwrap();
        writeln!(
            self.body_ir,
            "  {g1} = getelementptr inbounds %DmStr, ptr {slot}, i32 0, i32 1"
        )
        .unwrap();
        writeln!(self.body_ir, "  store {sz} {len}, ptr {g1}").unwrap();
        Val {
            reg: slot,
            ty: CgTy::DmStr,
        }
    }

    pub(crate) fn emit_dmstring_as_dmstr(&mut self, s: &Val) -> Val {
        let out = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {out} = alloca %DmStr").unwrap();
        writeln!(
            self.body_ir,
            "  call void @dm_rt_string_as_str(ptr {out}, ptr {})",
            s.reg
        )
        .unwrap();
        Val {
            reg: out,
            ty: CgTy::DmStr,
        }
    }

    pub(crate) fn get_or_emit_mock_clone_fn(&mut self, ty: &CgTy) -> String {
        if !self.is_droppable(ty) {
            return "null".to_string();
        }
        let key = format!("{ty:?}");
        if let Some(name) = self.mock_clone_fns.get(&key) {
            return format!("@{name}");
        }
        let id = self.mock_helper_counter;
        self.mock_helper_counter += 1;
        let fname = format!("__dm_mock_clone_{id}");
        self.mock_clone_fns.insert(key, fname.clone());

        let saved_body = std::mem::take(&mut self.body_ir);
        let saved_allocas = std::mem::take(&mut self.entry_allocas);
        let saved_tmp = self.tmp_counter;
        let saved_lbl = self.lbl_counter;
        self.tmp_counter = 0;
        self.lbl_counter = 0;

        self.emit_clone_into_ptr("%dst", "%src", ty);
        writeln!(self.body_ir, "  ret void").unwrap();

        let body = std::mem::replace(&mut self.body_ir, saved_body);
        let allocas = std::mem::replace(&mut self.entry_allocas, saved_allocas);
        self.tmp_counter = saved_tmp;
        self.lbl_counter = saved_lbl;

        writeln!(
            self.outlined_fns,
            "define internal void @{fname}(ptr %src, ptr %dst) #0 {{\nentry:"
        )
        .unwrap();
        self.outlined_fns.push_str(&allocas);
        self.outlined_fns.push_str(&body);
        writeln!(self.outlined_fns, "}}\n").unwrap();
        format!("@{fname}")
    }

    pub(crate) fn get_or_emit_mock_drop_fn(&mut self, ty: &CgTy) -> String {
        if !self.is_droppable(ty) {
            return "null".to_string();
        }
        let key = format!("{ty:?}");
        if let Some(name) = self.mock_drop_fns.get(&key) {
            return format!("@{name}");
        }
        let id = self.mock_helper_counter;
        self.mock_helper_counter += 1;
        let fname = format!("__dm_mock_drop_{id}");
        self.mock_drop_fns.insert(key, fname.clone());

        let saved_body = std::mem::take(&mut self.body_ir);
        let saved_allocas = std::mem::take(&mut self.entry_allocas);
        let saved_tmp = self.tmp_counter;
        let saved_lbl = self.lbl_counter;
        self.tmp_counter = 0;
        self.lbl_counter = 0;

        self.emit_drop_call("%p", ty);
        writeln!(self.body_ir, "  ret void").unwrap();

        let body = std::mem::replace(&mut self.body_ir, saved_body);
        let allocas = std::mem::replace(&mut self.entry_allocas, saved_allocas);
        self.tmp_counter = saved_tmp;
        self.lbl_counter = saved_lbl;

        writeln!(
            self.outlined_fns,
            "define internal void @{fname}(ptr %p) #0 {{\nentry:"
        )
        .unwrap();
        self.outlined_fns.push_str(&allocas);
        self.outlined_fns.push_str(&body);
        writeln!(self.outlined_fns, "}}\n").unwrap();
        format!("@{fname}")
    }

    pub(crate) fn get_or_emit_mock_eq_fn(&mut self, actual_ty: &CgTy, expected_ty: &CgTy) -> String {
        let key = format!("{actual_ty:?}=={expected_ty:?}");
        if let Some(name) = self.mock_eq_fns.get(&key) {
            return format!("@{name}");
        }
        let id = self.mock_helper_counter;
        self.mock_helper_counter += 1;
        let fname = format!("__dm_mock_eq_{id}");
        self.mock_eq_fns.insert(key, fname.clone());

        let saved_body = std::mem::take(&mut self.body_ir);
        let saved_allocas = std::mem::take(&mut self.entry_allocas);
        let saved_tmp = self.tmp_counter;
        let saved_lbl = self.lbl_counter;
        self.tmp_counter = 0;
        self.lbl_counter = 0;

        let lv = if actual_ty.is_aggregate() {
            Val {
                reg: "%a".to_string(),
                ty: actual_ty.clone(),
            }
        } else {
            let lt = actual_ty.llvm_name(self.opts.target);
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = load {lt}, ptr %a").unwrap();
            Val {
                reg: t,
                ty: actual_ty.clone(),
            }
        };
        let rv = if expected_ty.is_aggregate() {
            Val {
                reg: "%b".to_string(),
                ty: expected_ty.clone(),
            }
        } else {
            let lt = expected_ty.llvm_name(self.opts.target);
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = load {lt}, ptr %b").unwrap();
            Val {
                reg: t,
                ty: expected_ty.clone(),
            }
        };

        let eq_i1 = self.emit_value_eq(lv, rv);
        let res32 = self.fresh_tmp();
        writeln!(self.body_ir, "  {res32} = zext i1 {} to i32", eq_i1.reg).unwrap();
        writeln!(self.body_ir, "  ret i32 {res32}").unwrap();

        let body = std::mem::replace(&mut self.body_ir, saved_body);
        let allocas = std::mem::replace(&mut self.entry_allocas, saved_allocas);
        self.tmp_counter = saved_tmp;
        self.lbl_counter = saved_lbl;

        writeln!(
            self.outlined_fns,
            "define internal i32 @{fname}(ptr %a, ptr %b) #0 {{\nentry:"
        )
        .unwrap();
        self.outlined_fns.push_str(&allocas);
        self.outlined_fns.push_str(&body);
        writeln!(self.outlined_fns, "}}\n").unwrap();
        format!("@{fname}")
    }

    pub(crate) fn emit_value_eq(&mut self, lv: Val, rv: Val) -> Val {
        // String / StrView equality
        if matches!(lv.ty, CgTy::DmString | CgTy::DmStr)
            && matches!(rv.ty, CgTy::DmString | CgTy::DmStr)
        {
            let ls = if matches!(lv.ty, CgTy::DmString) {
                self.emit_dmstring_as_dmstr(&lv)
            } else {
                lv
            };
            let rs = if matches!(rv.ty, CgTy::DmString) {
                self.emit_dmstring_as_dmstr(&rv)
            } else {
                rv
            };
            let t = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {t} = call i1 @dm_rt_str_eq(ptr {}, ptr {})",
                ls.reg, rs.reg
            )
            .unwrap();
            return Val {
                reg: t,
                ty: CgTy::I1,
            };
        }
        // Struct with `equals?` method
        if let (CgTy::Struct(sname), CgTy::Struct(rname)) = (&lv.ty, &rv.ty) {
            if sname == rname {
                if let Some(mmeta) = self.method_metas.get(&(sname.clone(), "equals?".to_string())).cloned() {
                    let t = self.fresh_tmp();
                    let cc = self.fn_cc_prefix(&mmeta);
                    writeln!(
                        self.body_ir,
                        "  {t} = call {cc}i1 @{}(ptr {}, ptr {})",
                        mmeta.llvm_name, lv.reg, rv.reg
                    )
                    .unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::I1,
                    };
                }
            }
        }
        // RawPtr / CStr
        if matches!(lv.ty, CgTy::RawPtr) && matches!(rv.ty, CgTy::RawPtr) {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = icmp eq ptr {}, {}", lv.reg, rv.reg).unwrap();
            return Val {
                reg: t,
                ty: CgTy::I1,
            };
        }
        self.emit_binop(BinOp::Eq, lv, rv)
    }

    pub(crate) fn emit_format_arg_list(&mut self, args: &[(String, CgTy)], fctx: &mut FnEmitCtx) -> Val {
        let buf = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {buf} = alloca %DmString").unwrap();
        writeln!(self.body_ir, "  call void @dm_rt_string_new(ptr {buf})").unwrap();
        for (idx, (pptr, ty)) in args.iter().enumerate() {
            if idx > 0 {
                let sep = self.emit_const_dmstr(", ");
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_str(ptr {buf}, ptr {})",
                    sep.reg
                )
                .unwrap();
            }
            let val = if ty.is_aggregate() {
                Val {
                    reg: pptr.clone(),
                    ty: ty.clone(),
                }
            } else {
                let lt = ty.llvm_name(self.opts.target);
                let ld = self.fresh_tmp();
                writeln!(self.body_ir, "  {ld} = load {lt}, ptr {pptr}").unwrap();
                Val {
                    reg: ld,
                    ty: ty.clone(),
                }
            };
            self.emit_push_formatted_val(&buf, &val, fctx);
        }
        Val {
            reg: buf,
            ty: CgTy::DmString,
        }
    }

    pub(crate) fn emit_push_formatted_val(&mut self, buf_ptr: &str, val: &Val, _fctx: &mut FnEmitCtx) {
        match &val.ty {
            CgTy::I1 => {
                let z = self.fresh_tmp();
                writeln!(self.body_ir, "  {z} = zext i1 {} to i32", val.reg).unwrap();
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_bool(ptr {buf_ptr}, i32 {z})"
                )
                .unwrap();
            }
            CgTy::I8 | CgTy::I16 | CgTy::I32 | CgTy::I64 => {
                let v64 = self.coerce_val(val.clone(), &CgTy::I64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_i64(ptr {buf_ptr}, i64 {})",
                    v64.reg
                )
                .unwrap();
            }
            CgTy::U8 | CgTy::U16 | CgTy::U32 | CgTy::U64 => {
                let v64 = self.coerce_val(val.clone(), &CgTy::U64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_u64(ptr {buf_ptr}, i64 {})",
                    v64.reg
                )
                .unwrap();
            }
            CgTy::F32 | CgTy::F64 => {
                let vf = self.coerce_val(val.clone(), &CgTy::F64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_f64(ptr {buf_ptr}, double {})",
                    vf.reg
                )
                .unwrap();
            }
            CgTy::DmString => {
                let q = self.emit_const_dmstr("\"");
                let sv = self.emit_dmstring_as_dmstr(val);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_str(ptr {buf_ptr}, ptr {})",
                    q.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_str(ptr {buf_ptr}, ptr {})",
                    sv.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_str(ptr {buf_ptr}, ptr {})",
                    q.reg
                )
                .unwrap();
            }
            CgTy::DmStr => {
                let q = self.emit_const_dmstr("\"");
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_str(ptr {buf_ptr}, ptr {})",
                    q.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_str(ptr {buf_ptr}, ptr {})",
                    val.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_str(ptr {buf_ptr}, ptr {})",
                    q.reg
                )
                .unwrap();
            }
            CgTy::Struct(sname) => {
                if let Some(to_s) = self.method_metas.get(&(sname.clone(), "to_s".to_string())).cloned() {
                    if matches!(to_s.ret, CgTy::DmString) && to_s.params.is_empty() {
                        let tmp_s = self.fresh_tmp();
                        let cc = self.fn_cc_prefix(&to_s);
                        writeln!(self.entry_allocas, "  {tmp_s} = alloca %DmString").unwrap();
                        writeln!(
                            self.body_ir,
                            "  call {cc}void @{}(ptr {tmp_s}, ptr {})",
                            to_s.llvm_name, val.reg
                        )
                        .unwrap();
                        let sv = self.emit_dmstring_as_dmstr(&Val {
                            reg: tmp_s.clone(),
                            ty: CgTy::DmString,
                        });
                        writeln!(
                            self.body_ir,
                            "  call void @dm_rt_string_push_str(ptr {buf_ptr}, ptr {})",
                            sv.reg
                        )
                        .unwrap();
                        self.emit_drop_call(&tmp_s, &CgTy::DmString);
                        return;
                    }
                }
                let unp = self.emit_const_dmstr("<unprintable>");
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_str(ptr {buf_ptr}, ptr {})",
                    unp.reg
                )
                .unwrap();
            }
            _ => {
                let unp = self.emit_const_dmstr("<unprintable>");
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_str(ptr {buf_ptr}, ptr {})",
                    unp.reg
                )
                .unwrap();
            }
        }
    }

    // ========================================================================
    // 5. Factory Codegen (`Factory.build`, `build_list`, `build_pair`, `Type.factory`, `reset_sequences!`)
    // ========================================================================

    pub(crate) fn try_emit_factory_field_access(
        &mut self,
        base: &Expr,
        field: &str,
    ) -> Option<Val> {
        if let ExprKind::Ident(bname) = &base.kind {
            if bname == "Factory" && field == "reset_sequences!" {
                writeln!(self.body_ir, "  call void @dm_factory_reset_sequences()").unwrap();
                return Some(Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                });
            }
        }
        None
    }

    pub(crate) fn try_emit_factory_call(
        &mut self,
        callee: &Expr,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        let ExprKind::FieldAccess { base, field, .. } = &callee.kind else {
            return None;
        };
        let ExprKind::Ident(bname) = &base.kind else {
            return None;
        };

        if bname == "Factory" && field == "reset_sequences!" {
            writeln!(self.body_ir, "  call void @dm_factory_reset_sequences()").unwrap();
            return Some(Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            });
        }

        if bname == "Factory" && matches!(field.as_str(), "build" | "build_list" | "build_pair") {
            let first = args.first()?;
            let factory_name = match &first.value.kind {
                ExprKind::Ident(s) | ExprKind::Symbol(s) => s.clone(),
                _ => return None,
            };
            return match field.as_str() {
                "build" => Some(self.emit_factory_build_one(&factory_name, &args[1..], fctx)),
                "build_list" => {
                    let count_v = self.emit_expr(&args[1].value, fctx);
                    let count_i64 = self.coerce_val(count_v, &CgTy::I64);
                    Some(self.emit_factory_build_list(&factory_name, count_i64, &args[2..], fctx))
                }
                "build_pair" => {
                    let a = self.emit_factory_build_one(&factory_name, &args[1..], fctx);
                    let b = self.emit_factory_build_one(&factory_name, &args[1..], fctx);
                    let tup_ty = CgTy::Tuple(vec![a.ty.clone(), b.ty.clone()]);
                    let out = self.zero_val(&tup_ty);
                    let tup_ll = tup_ty.llvm_name(self.opts.target);
                    let g0 = self.fresh_tmp();
                    let g1 = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {g0} = getelementptr inbounds {tup_ll}, ptr {}, i32 0, i32 0",
                        out.reg
                    )
                    .unwrap();
                    self.store_into_ptr(&g0, &a);
                    writeln!(
                        self.body_ir,
                        "  {g1} = getelementptr inbounds {tup_ll}, ptr {}, i32 0, i32 1",
                        out.reg
                    )
                    .unwrap();
                    self.store_into_ptr(&g1, &b);
                    Some(out)
                }
                _ => None,
            };
        }

        if field == "factory" && !fctx.locals.contains_key(bname) && self.factories.contains_key(bname) {
            return Some(self.emit_factory_build_one(bname, args, fctx));
        }

        None
    }

    pub(crate) fn resolve_factory_chain_cg(&self, name: &str) -> Vec<FactoryDecl> {
        let mut chain = Vec::new();
        let mut seen = HashSet::new();
        let mut cur = Some(name.to_string());
        while let Some(n) = cur {
            if !seen.insert(n.clone()) {
                break;
            }
            if let Some(fac) = self.factories.get(&n).cloned() {
                cur = fac.parent.clone();
                chain.push(fac);
            } else {
                break;
            }
        }
        chain.reverse();
        chain
    }

    pub(crate) fn emit_factory_build_list(
        &mut self,
        factory_name: &str,
        count: Val,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let Some(fac) = self.factories.get(factory_name).cloned() else {
            return Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            };
        };
        let elem_ty = CgTy::Struct(fac.target_struct.clone());
        let elem_sz = elem_ty.byte_size(self.opts.target, &self.structs, &self.payload_enums);
        let sz = self.opts.target.size_ty();
        let arr_slot = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {arr_slot} = alloca %DmArray").unwrap();
        writeln!(
            self.body_ir,
            "  call void @dm_rt_array_new(ptr {arr_slot}, {sz} {elem_sz})"
        )
        .unwrap();

        let idx_slot = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {idx_slot} = alloca i64").unwrap();
        writeln!(self.body_ir, "  store i64 0, ptr {idx_slot}").unwrap();

        let lbl_cond = self.fresh_lbl("fac_list_cond");
        let lbl_body = self.fresh_lbl("fac_list_body");
        let lbl_done = self.fresh_lbl("fac_list_done");

        writeln!(self.body_ir, "  br label %{lbl_cond}").unwrap();
        writeln!(self.body_ir, "{lbl_cond}:").unwrap();
        let cur = self.fresh_tmp();
        let cmp = self.fresh_tmp();
        writeln!(self.body_ir, "  {cur} = load i64, ptr {idx_slot}").unwrap();
        writeln!(self.body_ir, "  {cmp} = icmp slt i64 {cur}, {}", count.reg).unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{lbl_body}, label %{lbl_done}"
        )
        .unwrap();

        writeln!(self.body_ir, "{lbl_body}:").unwrap();
        let item = self.emit_factory_build_one(factory_name, args, fctx);
        writeln!(
            self.body_ir,
            "  call void @dm_array_push(ptr {arr_slot}, ptr {})",
            item.reg
        )
        .unwrap();
        let nxt = self.fresh_tmp();
        writeln!(self.body_ir, "  {nxt} = add i64 {cur}, 1").unwrap();
        writeln!(self.body_ir, "  store i64 {nxt}, ptr {idx_slot}").unwrap();
        writeln!(self.body_ir, "  br label %{lbl_cond}").unwrap();

        writeln!(self.body_ir, "{lbl_done}:").unwrap();
        Val {
            reg: arr_slot,
            ty: CgTy::DmArray(Box::new(elem_ty)),
        }
    }

    pub(crate) fn emit_factory_build_one(
        &mut self,
        factory_name: &str,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let Some(fac) = self.factories.get(factory_name).cloned() else {
            return Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            };
        };
        let target_struct = fac.target_struct.clone();
        let Some(layout) = self.structs.get(&target_struct).cloned() else {
            return Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            };
        };

        let chain = self.resolve_factory_chain_cg(factory_name);
        let mut available_traits: HashMap<String, FactoryTraitDecl> = HashMap::new();
        let mut effective_fields: HashMap<String, (String, FactoryFieldKind)> = HashMap::new();
        let mut effective_transients: Vec<(String, Expr)> = Vec::new();
        let mut transient_map: HashMap<String, Expr> = HashMap::new();
        let mut after_hooks: Vec<Block> = Vec::new();

        for anc in &chain {
            for f in &anc.fields {
                effective_fields.insert(f.name.clone(), (anc.name.clone(), f.kind.clone()));
            }
            for tr in &anc.transients {
                if !transient_map.contains_key(&tr.name) {
                    effective_transients.push((tr.name.clone(), tr.default.clone()));
                }
                transient_map.insert(tr.name.clone(), tr.default.clone());
            }
            for ftr in &anc.traits {
                available_traits.insert(ftr.name.clone(), ftr.clone());
            }
            after_hooks.extend(anc.after_build.clone());
        }

        // Apply selected traits in caller order & collect caller overrides
        let mut caller_overrides: HashMap<String, Expr> = HashMap::new();
        for arg in args {
            if let Some(ref aname) = arg.name {
                caller_overrides.insert(aname.clone(), arg.value.clone());
            } else if let ExprKind::Symbol(tname) = &arg.value.kind {
                if let Some(ftr) = available_traits.get(tname).cloned() {
                    for f in &ftr.fields {
                        effective_fields
                            .insert(f.name.clone(), (factory_name.to_string(), f.kind.clone()));
                    }
                    for tr in &ftr.transients {
                        if !transient_map.contains_key(&tr.name) {
                            effective_transients.push((tr.name.clone(), tr.default.clone()));
                        }
                        transient_map.insert(tr.name.clone(), tr.default.clone());
                    }
                    after_hooks.extend(ftr.after_build.clone());
                }
            }
        }

        // Build transient `ctx` struct if any transient params exist
        let ctx_slot: Option<(String, String, CgTy)> = if !effective_transients.is_empty() {
            let mut ctx_fields = Vec::new();
            let mut ctx_vals = Vec::new();
            for (tname, _) in &effective_transients {
                let expr = caller_overrides
                    .get(tname)
                    .or_else(|| transient_map.get(tname))
                    .unwrap()
                    .clone();
                let v = self.emit_expr(&expr, fctx);
                let owned = self.materialize_owned_sink(&expr, v, fctx);
                ctx_fields.push((tname.clone(), owned.ty.clone()));
                ctx_vals.push(owned);
            }
            let ctx_sname = format!("__DmFacCtx_{}_{}", factory_name, self.mock_helper_counter);
            self.mock_helper_counter += 1;
            let ctx_layout = self.compute_struct_layout(ctx_fields, None, false);
            self.structs.insert(ctx_sname.clone(), ctx_layout.clone());
            let ctx_ty = CgTy::Struct(ctx_sname.clone());
            let out_ctx = self.zero_val(&ctx_ty);
            for (idx, val) in ctx_vals.iter().enumerate() {
                let lidx = ctx_layout.llvm_field_idx(idx);
                let gep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {gep} = getelementptr inbounds %struct.{ctx_sname}, ptr {}, i32 0, i32 {lidx}",
                    out_ctx.reg
                )
                .unwrap();
                self.store_into_ptr(&gep, val);
            }
            Some((out_ctx.reg, ctx_sname, ctx_ty))
        } else {
            None
        };

        // Construct TargetStruct lazily
        let sty = CgTy::Struct(target_struct.clone());
        let out = self.zero_val(&sty);
        for (idx, (fname, fty)) in layout.fields.iter().enumerate() {
            if fname == "__dm_mock_id" {
                continue; // stays 0_u64 from zero_val
            }
            let val = if let Some(ov_expr) = caller_overrides.get(fname).cloned() {
                let prev = fctx.expected_ty.replace(fty.clone());
                let v = self.emit_expr(&ov_expr, fctx);
                fctx.expected_ty = prev;
                let cv = self.coerce_val(v, fty);
                self.materialize_owned_sink(&ov_expr, cv, fctx)
            } else if let Some((owner_fac, kind)) = effective_fields.get(fname).cloned() {
                match kind {
                    FactoryFieldKind::Expr(e) => {
                        let prev = fctx.expected_ty.replace(fty.clone());
                        let v = self.emit_expr(&e, fctx);
                        fctx.expected_ty = prev;
                        let cv = self.coerce_val(v, fty);
                        self.materialize_owned_sink(&e, cv, fctx)
                    }
                    FactoryFieldKind::LazyBlock(blk) => {
                        let saved_locals = fctx.locals.clone();
                        if let (Some(p0), Some((cptr, _, cty))) = (blk.params.first(), &ctx_slot) {
                            fctx.locals.insert(
                                p0.clone(),
                                LocalSlot {
                                    ptr: cptr.clone(),
                                    ty: cty.clone(),
                                },
                            );
                        }
                        let v = self.emit_inline_block_value(&blk.body, fty, fctx);
                        fctx.locals = saved_locals;
                        self.coerce_val(v, fty)
                    }
                    FactoryFieldKind::Sequence(blk) => {
                        let seq_id = factory_seq_hash(&owner_fac, fname);
                        let n_reg = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {n_reg} = call i64 @dm_factory_next_seq(i64 {seq_id})"
                        )
                        .unwrap();
                        let n_slot = self.fresh_tmp();
                        writeln!(self.entry_allocas, "  {n_slot} = alloca i64").unwrap();
                        writeln!(self.body_ir, "  store i64 {n_reg}, ptr {n_slot}").unwrap();

                        let saved_locals = fctx.locals.clone();
                        if let Some(p0) = blk.params.first() {
                            fctx.locals.insert(
                                p0.clone(),
                                LocalSlot {
                                    ptr: n_slot,
                                    ty: CgTy::I64,
                                },
                            );
                        }
                        if let (Some(p1), Some((cptr, _, cty))) = (blk.params.get(1), &ctx_slot) {
                            fctx.locals.insert(
                                p1.clone(),
                                LocalSlot {
                                    ptr: cptr.clone(),
                                    ty: cty.clone(),
                                },
                            );
                        }
                        let v = self.emit_inline_block_value(&blk.body, fty, fctx);
                        fctx.locals = saved_locals;
                        self.coerce_val(v, fty)
                    }
                }
            } else {
                self.zero_val(fty)
            };

            let lidx = layout.llvm_field_idx(idx);
            let gep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds %struct.{target_struct}, ptr {}, i32 0, i32 {lidx}",
                out.reg
            )
            .unwrap();
            self.store_into_ptr(&gep, &val);
        }

        // Run `after_build` hooks inline with mutable access to `out`
        for blk in &after_hooks {
            let saved_locals = fctx.locals.clone();
            if let Some(p0) = blk.params.first() {
                fctx.locals.insert(
                    p0.clone(),
                    LocalSlot {
                        ptr: out.reg.clone(),
                        ty: sty.clone(),
                    },
                );
            }
            if let (Some(p1), Some((cptr, _, cty))) = (blk.params.get(1), &ctx_slot) {
                fctx.locals.insert(
                    p1.clone(),
                    LocalSlot {
                        ptr: cptr.clone(),
                        ty: cty.clone(),
                    },
                );
            }
            fctx.drop_scopes.push(Vec::new());
            for s in &blk.body {
                if fctx.terminated {
                    break;
                }
                self.emit_stmt(s, fctx);
            }
            if let Some(vars) = fctx.drop_scopes.pop() {
                self.emit_drop_scope_vars(&vars);
            }
            fctx.locals = saved_locals;
        }

        if let Some((cptr, _, cty)) = ctx_slot {
            self.emit_drop_call(&cptr, &cty);
        }

        out
    }

    pub(crate) fn emit_inline_block_value(&mut self, stmts: &[Stmt], expected: &CgTy, fctx: &mut FnEmitCtx) -> Val {
        if stmts.is_empty() {
            return self.zero_val(expected);
        }
        fctx.drop_scopes.push(Vec::new());
        let last_idx = stmts.len() - 1;
        let mut result = self.zero_val(expected);
        for (i, s) in stmts.iter().enumerate() {
            if fctx.terminated {
                break;
            }
            if i == last_idx {
                if let StmtKind::Expr(e) = &s.kind {
                    let prev = fctx.expected_ty.replace(expected.clone());
                    let v = self.emit_expr(e, fctx);
                    fctx.expected_ty = prev;
                    let cv = self.coerce_val(v, expected);
                    result = self.materialize_owned_sink(e, cv, fctx);
                    self.mark_expr_escaped(e, fctx);
                    break;
                }
            }
            self.emit_stmt(s, fctx);
        }
        if let Some(vars) = fctx.drop_scopes.pop() {
            self.emit_drop_scope_vars(&vars);
        }
        result
    }
}
