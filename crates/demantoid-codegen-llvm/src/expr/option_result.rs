use std::fmt::Write as _;

use demantoid_ast::*;

use crate::*;

impl LlvmCodegen {
    // ==================== Option / Result / Error Operators / If / Match ====================

    pub(crate) fn load_tag_i8(&mut self, agg_ll: &str, ptr: &str) -> String {
        let gep = self.fresh_tmp();
        let tag = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {gep} = getelementptr inbounds nuw {agg_ll}, ptr {ptr}, i32 0, i32 0"
        )
        .unwrap();
        writeln!(self.body_ir, "  {tag} = load i8, ptr {gep}").unwrap();
        tag
    }

    pub(crate) fn load_agg_field(&mut self, agg_ll: &str, ptr: &str, field_idx: usize, fty: &CgTy) -> Val {
        if matches!(fty, CgTy::Void) {
            return Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            };
        }
        let gep = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {gep} = getelementptr inbounds nuw {agg_ll}, ptr {ptr}, i32 0, i32 {field_idx}"
        )
        .unwrap();
        self.load_slot(&LocalSlot {
            ptr: gep,
            ty: fty.clone(),
        })
    }

    pub(crate) fn emit_option_is_some(&mut self, opt_val: &Val) -> Val {
        if opt_val.ty.is_niche_option_bool() {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = icmp ne i8 {}, 2", opt_val.reg).unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        if opt_val.ty.is_niche_option_enum() {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = icmp ne i32 {}, -1", opt_val.reg).unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        if opt_val.ty.is_niche_option_box() {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = icmp ne ptr {}, null", opt_val.reg).unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        if opt_val.ty.is_niche_option_handle() {
            let gep = self.fresh_tmp();
            let gen = self.fresh_tmp();
            let t = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds nuw %DmHandle, ptr {}, i32 0, i32 1",
                opt_val.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  {gen} = load i32, ptr {gep}").unwrap();
            writeln!(self.body_ir, "  {t} = icmp ne i32 {gen}, 0").unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        if opt_val.ty.is_niche_option_cursor() {
            let gep = self.fresh_tmp();
            let pptr = self.fresh_tmp();
            let t = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds nuw %DmPoolCursor, ptr {}, i32 0, i32 0",
                opt_val.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  {pptr} = load ptr, ptr {gep}").unwrap();
            writeln!(self.body_ir, "  {t} = icmp ne ptr {pptr}, null").unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        let opt_ll = opt_val.ty.llvm_name(self.opts.target);
        let tag = self.load_tag_i8(&opt_ll, &opt_val.reg);
        let t = self.fresh_tmp();
        writeln!(self.body_ir, "  {t} = icmp ne i8 {tag}, 0").unwrap();
        Val { reg: t, ty: CgTy::I1 }
    }

    pub(crate) fn emit_option_is_none(&mut self, opt_val: &Val) -> Val {
        if opt_val.ty.is_niche_option_bool() {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = icmp eq i8 {}, 2", opt_val.reg).unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        if opt_val.ty.is_niche_option_enum() {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = icmp eq i32 {}, -1", opt_val.reg).unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        if opt_val.ty.is_niche_option_box() {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = icmp eq ptr {}, null", opt_val.reg).unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        if opt_val.ty.is_niche_option_handle() {
            let gep = self.fresh_tmp();
            let gen = self.fresh_tmp();
            let t = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds nuw %DmHandle, ptr {}, i32 0, i32 1",
                opt_val.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  {gen} = load i32, ptr {gep}").unwrap();
            writeln!(self.body_ir, "  {t} = icmp eq i32 {gen}, 0").unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        if opt_val.ty.is_niche_option_cursor() {
            let gep = self.fresh_tmp();
            let pptr = self.fresh_tmp();
            let t = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds nuw %DmPoolCursor, ptr {}, i32 0, i32 0",
                opt_val.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  {pptr} = load ptr, ptr {gep}").unwrap();
            writeln!(self.body_ir, "  {t} = icmp eq ptr {pptr}, null").unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        let opt_ll = opt_val.ty.llvm_name(self.opts.target);
        let tag = self.load_tag_i8(&opt_ll, &opt_val.reg);
        let t = self.fresh_tmp();
        writeln!(self.body_ir, "  {t} = icmp eq i8 {tag}, 0").unwrap();
        Val { reg: t, ty: CgTy::I1 }
    }

    pub(crate) fn emit_option_payload(&mut self, opt_val: &Val, inner_ty: &CgTy) -> Val {
        if opt_val.ty.is_niche_option_bool() {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = trunc i8 {} to i1", opt_val.reg).unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        if opt_val.ty.is_niche_option_enum()
            || opt_val.ty.is_niche_option_box()
            || opt_val.ty.is_niche_option_handle()
            || opt_val.ty.is_niche_option_cursor()
        {
            return Val {
                reg: opt_val.reg.clone(),
                ty: inner_ty.clone(),
            };
        }
        let opt_ll = opt_val.ty.llvm_name(self.opts.target);
        self.load_agg_field(&opt_ll, &opt_val.reg, 1, inner_ty)
    }

    pub(crate) fn make_some(&mut self, val: Val) -> Val {
        if matches!(val.ty, CgTy::I1) {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = zext i1 {} to i8", val.reg).unwrap();
            return Val {
                reg: t,
                ty: CgTy::Option(Box::new(CgTy::I1)),
            };
        }
        if matches!(
            val.ty,
            CgTy::Enum(_) | CgTy::Box(_) | CgTy::DmHandle(_) | CgTy::PoolCursor(_)
        ) {
            return Val {
                reg: val.reg,
                ty: CgTy::Option(Box::new(val.ty)),
            };
        }
        let opt_ty = CgTy::Option(Box::new(val.ty.clone()));
        let opt_ll = opt_ty.llvm_name(self.opts.target);
        let out = self.zero_val(&opt_ty);
        let tgep = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {tgep} = getelementptr inbounds {opt_ll}, ptr {}, i32 0, i32 0",
            out.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store i8 1, ptr {tgep}").unwrap();
        if !matches!(val.ty, CgTy::Void) {
            let vgep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {vgep} = getelementptr inbounds {opt_ll}, ptr {}, i32 0, i32 1",
                out.reg
            )
            .unwrap();
            self.store_into_ptr(&vgep, &val);
        }
        out
    }

    pub(crate) fn make_result_ok(&mut self, ok_val: Val, err_ty: CgTy) -> Val {
        let res_ty = CgTy::Result(Box::new(ok_val.ty.clone()), Box::new(err_ty));
        self.register_nested_result_types(&res_ty);
        let res_ll = res_ty.llvm_name(self.opts.target);
        let out = self.zero_val(&res_ty);
        let tgep = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {tgep} = getelementptr inbounds {res_ll}, ptr {}, i32 0, i32 0",
            out.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store i8 1, ptr {tgep}").unwrap();
        if !matches!(ok_val.ty, CgTy::Void) {
            let vgep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {vgep} = getelementptr inbounds {res_ll}, ptr {}, i32 0, i32 1",
                out.reg
            )
            .unwrap();
            self.store_into_ptr(&vgep, &ok_val);
        }
        out
    }

    pub(crate) fn make_result_err(&mut self, ok_ty: CgTy, err_val: Val) -> Val {
        let res_ty = CgTy::Result(Box::new(ok_ty), Box::new(err_val.ty.clone()));
        self.register_nested_result_types(&res_ty);
        let res_ll = res_ty.llvm_name(self.opts.target);
        let out = self.zero_val(&res_ty);
        if !matches!(err_val.ty, CgTy::Void) {
            let egep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {egep} = getelementptr inbounds {res_ll}, ptr {}, i32 0, i32 1",
                out.reg
            )
            .unwrap();
            self.store_into_ptr(&egep, &err_val);
        }
        out
    }

    pub(crate) fn emit_option_or_result_unwrap_or(
        &mut self,
        bval: Val,
        payload_ty: &CgTy,
        fallback_expr: &Expr,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        if matches!(payload_ty, CgTy::Void) {
            return self.emit_expr(fallback_expr, fctx);
        }
        let is_ok = if matches!(bval.ty, CgTy::Option(_)) {
            self.emit_option_is_some(&bval).reg
        } else {
            let agg_ll = bval.ty.llvm_name(self.opts.target);
            let tag = self.load_tag_i8(&agg_ll, &bval.reg);
            let cmp = self.fresh_tmp();
            writeln!(self.body_ir, "  {cmp} = icmp ne i8 {tag}, 0").unwrap();
            cmp
        };

        let res_slot = self.alloc_agg(payload_ty);
        let ok_lbl = self.fresh_lbl("uor_ok");
        let fb_lbl = self.fresh_lbl("uor_fb");
        let end_lbl = self.fresh_lbl("uor_end");
        writeln!(
            self.body_ir,
            "  br i1 {is_ok}, label %{ok_lbl}, label %{fb_lbl}"
        )
        .unwrap();

        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
        let pv = if matches!(bval.ty, CgTy::Option(_)) {
            self.emit_option_payload(&bval, payload_ty)
        } else {
            let agg_ll = bval.ty.llvm_name(self.opts.target);
            self.load_agg_field(&agg_ll, &bval.reg, 1, payload_ty)
        };
        self.store_into_ptr(&res_slot.reg, &pv);
        writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();

        writeln!(self.body_ir, "{fb_lbl}:").unwrap();
        let prev_exp = fctx.expected_ty.replace(payload_ty.clone());
        let fv = self.emit_expr(fallback_expr, fctx);
        fctx.expected_ty = prev_exp;
        if !fctx.terminated {
            if self.is_droppable(payload_ty) {
                self.mark_expr_escaped(fallback_expr, fctx);
            }
            let cfv = self.coerce_val(fv, payload_ty);
            self.store_into_ptr(&res_slot.reg, &cfv);
            writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{end_lbl}:").unwrap();
        self.load_slot(&LocalSlot {
            ptr: res_slot.reg,
            ty: payload_ty.clone(),
        })
    }

    pub(crate) fn emit_coalesce(&mut self, left: &Expr, right: &Expr, fctx: &mut FnEmitCtx) -> Val {
        let prev_exp = fctx.expected_ty.take();
        let lv = self.emit_expr(left, fctx);
        fctx.expected_ty = prev_exp;
        match lv.ty.clone() {
            CgTy::Option(inner) => {
                if matches!(inner.as_ref(), CgTy::Void) {
                    return self.emit_expr(right, fctx);
                }
                self.emit_option_or_result_unwrap_or(lv, &inner, right, fctx)
            }
            CgTy::Result(ok, _) => {
                if matches!(ok.as_ref(), CgTy::Void) {
                    return self.emit_expr(right, fctx);
                }
                self.emit_option_or_result_unwrap_or(lv, &ok, right, fctx)
            }
            _ => lv,
        }
    }

    pub(crate) fn emit_safe_nav(
        &mut self,
        bval: Val,
        field: &str,
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let CgTy::Option(inner) = bval.ty.clone() else {
            return self.emit_field_or_method(bval, field, args, block, fctx);
        };
        if matches!(inner.as_ref(), CgTy::Void) {
            return self.zero_val(&CgTy::Option(Box::new(CgTy::Void)));
        }
        let is_some = self.emit_option_is_some(&bval);

        let some_lbl = self.fresh_lbl("snav_some");
        let none_lbl = self.fresh_lbl("snav_none");
        let end_lbl = self.fresh_lbl("snav_end");
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{some_lbl}, label %{none_lbl}",
            is_some.reg
        )
        .unwrap();

        writeln!(self.body_ir, "{some_lbl}:").unwrap();
        let inner_val = self.emit_option_payload(&bval, &inner);
        let rval = self.emit_field_or_method(inner_val, field, args, block, fctx);
        let out_ty = if matches!(rval.ty, CgTy::Option(_)) {
            rval.ty.clone()
        } else {
            CgTy::Option(Box::new(rval.ty.clone()))
        };
        let out_slot = self.alloc_agg(&out_ty);
        if !fctx.terminated {
            let wrapped = if matches!(rval.ty, CgTy::Option(_)) {
                rval
            } else {
                self.make_some(rval)
            };
            self.store_into_ptr(&out_slot.reg, &wrapped);
            writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{none_lbl}:").unwrap();
        let none_v = self.zero_val(&out_ty);
        self.store_into_ptr(&out_slot.reg, &none_v);
        writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();

        writeln!(self.body_ir, "{end_lbl}:").unwrap();
        self.load_slot(&LocalSlot {
            ptr: out_slot.reg,
            ty: out_ty,
        })
    }

    pub(crate) fn emit_try_expr(&mut self, inner: &Expr, fctx: &mut FnEmitCtx) -> Val {
        let prev_exp = fctx.expected_ty.take();
        let v = self.emit_expr(inner, fctx);
        fctx.expected_ty = prev_exp;
        match v.ty.clone() {
            CgTy::Result(ok, err) => {
                let res_ll = v.ty.llvm_name(self.opts.target);
                let tag = self.load_tag_i8(&res_ll, &v.reg);
                let is_ok = self.fresh_tmp();
                writeln!(self.body_ir, "  {is_ok} = icmp ne i8 {tag}, 0").unwrap();
                let ok_lbl = self.fresh_lbl("try_ok");
                let err_lbl = self.fresh_lbl("try_err");
                writeln!(
                    self.body_ir,
                    "  br i1 {is_ok}, label %{ok_lbl}, label %{err_lbl}"
                )
                .unwrap();

                writeln!(self.body_ir, "{err_lbl}:").unwrap();
                let eval = self.load_agg_field(&res_ll, &v.reg, 1, &err);
                let mut converted_by_borrow = false;
                let ret_err = if let CgTy::Result(ret_ok, ret_err_ty) = fctx.ret_ty.clone() {
                    let cev = if eval.ty != *ret_err_ty {
                        if let CgTy::Struct(ename)
                        | CgTy::Enum(ename)
                        | CgTy::PayloadEnum(ename) = ret_err_ty.as_ref()
                        {
                            if let Some(meta) = self
                                .method_metas
                                .get(&(ename.clone(), "from".to_string()))
                                .cloned()
                                .or_else(|| self.ensure_generic_method(ename, "from"))
                                .filter(|m| m.params.len() == 1 && m.params[0].2 == eval.ty)
                            {
                                converted_by_borrow = meta.params[0].0 != ParamMode::Take;
                                let sp = if meta.is_method_of.is_some() {
                                    Some("null")
                                } else {
                                    None
                                };
                                self.emit_direct_call_with_vals(&meta, sp, vec![eval], fctx)
                            } else {
                                self.coerce_val(eval, &ret_err_ty)
                            }
                        } else {
                            self.coerce_val(eval, &ret_err_ty)
                        }
                    } else {
                        self.coerce_val(eval, &ret_err_ty)
                    };
                    self.make_result_err(*ret_ok, cev)
                } else {
                    self.zero_val(&fctx.ret_ty.clone())
                };
                if self.is_droppable(&err) && !converted_by_borrow {
                    self.mark_expr_escaped(inner, fctx);
                    self.mark_ptr_moved(&v.reg, fctx);
                }
                self.emit_return_val(Some(ret_err), fctx);

                writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                fctx.terminated = false;
                self.load_agg_field(&res_ll, &v.reg, 1, &ok)
            }
            CgTy::Option(inner_ty) => {
                let is_some = self.emit_option_is_some(&v);
                let ok_lbl = self.fresh_lbl("try_some");
                let none_lbl = self.fresh_lbl("try_none");
                writeln!(
                    self.body_ir,
                    "  br i1 {}, label %{ok_lbl}, label %{none_lbl}",
                    is_some.reg
                )
                .unwrap();

                writeln!(self.body_ir, "{none_lbl}:").unwrap();
                let none_ret = self.zero_val(&fctx.ret_ty.clone());
                self.emit_return_val(Some(none_ret), fctx);

                writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                fctx.terminated = false;
                self.emit_option_payload(&v, &inner_ty)
            }
            _ => v,
        }
    }

    pub(crate) fn emit_or_control(&mut self, inner: &Expr, fallback: &OrFallback, fctx: &mut FnEmitCtx) -> Val {
        let prev_exp = fctx.expected_ty.take();
        let v = self.emit_expr(inner, fctx);
        fctx.expected_ty = prev_exp;

        let (is_ok, payload_ty, is_wrapped) = match v.ty.clone() {
            CgTy::Option(t) => (self.emit_option_is_some(&v), *t, true),
            CgTy::Result(ok, _) => {
                let ll = v.ty.llvm_name(self.opts.target);
                let tag = self.load_tag_i8(&ll, &v.reg);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp ne i8 {tag}, 0").unwrap();
                (Val { reg: cmp, ty: CgTy::I1 }, *ok, true)
            }
            other => (self.coerce_to_i1(&v), other, false),
        };

        if let OrFallback::Expr(fb_expr) = fallback {
            if is_wrapped {
                if matches!(payload_ty, CgTy::Void) {
                    return self.emit_expr(fb_expr, fctx);
                }
                return self.emit_option_or_result_unwrap_or(v, &payload_ty, fb_expr, fctx);
            }
        }

        if let OrFallback::Block(stmts) = fallback {
            let ok_lbl = self.fresh_lbl("or_ok");
            let fail_lbl = self.fresh_lbl("or_fail");
            let merge_lbl = self.fresh_lbl("or_merge");
            let mut res_slot = if !matches!(payload_ty, CgTy::Void) {
                Some(self.alloc_agg(&payload_ty))
            } else {
                None
            };
            writeln!(
                self.body_ir,
                "  br i1 {}, label %{ok_lbl}, label %{fail_lbl}",
                is_ok.reg
            )
            .unwrap();

            writeln!(self.body_ir, "{ok_lbl}:").unwrap();
            let ok_val = if is_wrapped {
                if matches!(v.ty, CgTy::Option(_)) {
                    self.emit_option_payload(&v, &payload_ty)
                } else {
                    let ll = v.ty.llvm_name(self.opts.target);
                    self.load_agg_field(&ll, &v.reg, 1, &payload_ty)
                }
            } else {
                v.clone()
            };
            if let Some(ref rs) = res_slot {
                self.store_into_ptr(&rs.reg, &ok_val);
            }
            writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();

            writeln!(self.body_ir, "{fail_lbl}:").unwrap();
            fctx.terminated = false;
            let prev_exp = if !matches!(payload_ty, CgTy::Void) {
                fctx.expected_ty.replace(payload_ty.clone())
            } else {
                fctx.expected_ty.clone()
            };
            let fb_val = self.emit_branch_stmts(stmts, fctx);
            fctx.expected_ty = prev_exp;
            if !fctx.terminated {
                if let Some(ref rs) = res_slot {
                    if !matches!(fb_val.ty, CgTy::Void) {
                        let c = self.coerce_val(fb_val, &rs.ty);
                        self.store_into_ptr(&rs.reg, &c);
                    }
                } else if !matches!(fb_val.ty, CgTy::Void) {
                    let s = self.alloc_and_init_slot(&fb_val);
                    res_slot = Some(Val {
                        reg: s.ptr,
                        ty: s.ty,
                    });
                }
                writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();
            }
            fctx.terminated = false;
            writeln!(self.body_ir, "{merge_lbl}:").unwrap();
            return if let Some(rs) = res_slot {
                self.load_slot(&LocalSlot {
                    ptr: rs.reg,
                    ty: rs.ty,
                })
            } else {
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            };
        }

        let ok_lbl = self.fresh_lbl("or_ok");
        let fail_lbl = self.fresh_lbl("or_fail");
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{ok_lbl}, label %{fail_lbl}",
            is_ok.reg
        )
        .unwrap();

        writeln!(self.body_ir, "{fail_lbl}:").unwrap();
        match fallback {
            OrFallback::Return(opt_e) => {
                let prev = fctx.expected_ty.replace(fctx.ret_ty.clone());
                let rv = opt_e.as_ref().map(|e| {
                    let r = self.emit_expr(e, fctx);
                    self.mark_expr_escaped(e, fctx);
                    r
                });
                fctx.expected_ty = prev;
                self.emit_return_val(rv, fctx);
            }
            OrFallback::Break => {
                if let Some((break_lbl, drop_depth, _, _)) = fctx.loop_stack.last().cloned() {
                    self.emit_unlock_guards_from(fctx, drop_depth);
                    self.emit_auto_join_task_scopes_from(fctx, drop_depth);
                    self.emit_drop_scopes_from(fctx, drop_depth);
                    writeln!(self.body_ir, "  br label %{break_lbl}").unwrap();
                    fctx.terminated = true;
                }
            }
            OrFallback::Next => {
                if let Some((_, _, cont_lbl, drop_depth)) = fctx.loop_stack.last().cloned() {
                    self.emit_unlock_guards_from(fctx, drop_depth);
                    self.emit_auto_join_task_scopes_from(fctx, drop_depth);
                    self.emit_drop_scopes_from(fctx, drop_depth);
                    writeln!(self.body_ir, "  br label %{cont_lbl}").unwrap();
                    fctx.terminated = true;
                }
            }
            OrFallback::Expr(fb_expr) => {
                let _ = self.emit_expr(fb_expr, fctx);
                if !fctx.terminated {
                    writeln!(self.body_ir, "  br label %{ok_lbl}").unwrap();
                }
            }
            OrFallback::Block(_) => unreachable!(),
        }

        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
        fctx.terminated = false;
        if is_wrapped {
            if matches!(v.ty, CgTy::Option(_)) {
                self.emit_option_payload(&v, &payload_ty)
            } else {
                let ll = v.ty.llvm_name(self.opts.target);
                self.load_agg_field(&ll, &v.reg, 1, &payload_ty)
            }
        } else {
            v
        }
    }

}
