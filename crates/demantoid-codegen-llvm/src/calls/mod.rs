pub(crate) mod arrays;
pub(crate) mod closures_ffi;
pub(crate) mod hw_simd;
pub(crate) mod intrinsics;
pub(crate) mod method_dispatch;

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use demantoid_ast::*;

use crate::*;

impl LlvmCodegen {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn emit_inline_yield_call(
        &mut self,
        fdecl: &FnDecl,
        receiver: Option<(String, CgTy)>,
        type_args: &[TypeArg],
        args: &[Arg],
        block: Option<&Block>,
        base_subst: &HashMap<String, CgTy>,
        mod_ctx: &str,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        // 1. Evaluate call arguments (with named arg & default param support) in CALLER context
        let regular_params: Vec<(ParamMode, String, TypeExpr, Option<Expr>)> = fdecl
            .params
            .iter()
            .filter_map(|p| match p {
                Param::Regular {
                    mode,
                    name,
                    ty,
                    default,
                    ..
                } => Some((*mode, name.clone(), ty.clone(), default.clone())),
                Param::Uses { .. } => None,
            })
            .collect();
        let mut ordered: Vec<Option<&Arg>> = vec![None; regular_params.len()];
        let mut pos_idx = 0usize;
        for a in args {
            if let Some(ref aname) = a.name {
                if let Some(idx) = regular_params.iter().position(|(_, n, _, _)| n == aname) {
                    ordered[idx] = Some(a);
                }
            } else {
                while pos_idx < ordered.len() && ordered[pos_idx].is_some() {
                    pos_idx += 1;
                }
                if pos_idx < ordered.len() {
                    ordered[pos_idx] = Some(a);
                    pos_idx += 1;
                }
            }
        }
        let mut eval_args: Vec<(String, ParamMode, Val)> = Vec::new();
        for (i, (mode, pname, _, def_expr)) in regular_params.iter().enumerate() {
            let av = if let Some(a) = ordered.get(i).copied().flatten() {
                if *mode == ParamMode::Mut {
                    let inner = match &a.value.kind {
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            expr,
                        } => expr.as_ref(),
                        _ => &a.value,
                    };
                    if let Some((ptr, ty)) = self.emit_lvalue_ptr(inner, fctx) {
                        Val { reg: ptr, ty }
                    } else {
                        self.emit_expr(&a.value, fctx)
                    }
                } else {
                    let v = self.emit_expr(&a.value, fctx);
                    if *mode == ParamMode::Take {
                        self.mark_expr_escaped(&a.value, fctx);
                    }
                    v
                }
            } else if let Some(de) = def_expr {
                self.emit_expr(de, fctx)
            } else {
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                }
            };
            eval_args.push((pname.clone(), *mode, av));
        }

        // 2. Build callee substitution map
        let mut callee_subst = base_subst.clone();
        let mut generic_names = HashSet::new();
        for (i, gp) in fdecl.generics.iter().enumerate() {
            if let GenericParam::Type { name, .. } = gp {
                generic_names.insert(name.clone());
                if let Some(TypeArg::Type(t)) = type_args.get(i) {
                    let cty = self.lower_type(t, &fctx.subst);
                    callee_subst.insert(name.clone(), cty);
                }
            }
        }
        for ((_, _, pty, _), (_, _, av)) in regular_params.iter().zip(eval_args.iter()) {
            self.unify_type_expr(pty, &av.ty, &generic_names, &mut callee_subst);
        }
        if let Some((_, ref rty)) = receiver {
            callee_subst.insert("Self".to_string(), rty.clone());
        }
        // Infer remaining method-level generics (e.g. `map[U]`, `flat_map[U]`, `min_by[K]`) from caller's block!
        if let Some(blk) = block {
            let elem_guess: Vec<CgTy> = if let Some(t) = callee_subst.get("T") {
                vec![t.clone()]
            } else {
                Vec::new()
            };
            let unresolved: Vec<String> = generic_names
                .iter()
                .filter(|g| !callee_subst.contains_key(*g))
                .cloned()
                .collect();
            if !unresolved.is_empty() {
                if let Some(blk_ret) = self.infer_block_ret_ty(blk, &elem_guess, fctx) {
                    for g in unresolved {
                        let inferred = if fdecl.name == "flat_map" {
                            match &blk_ret {
                                CgTy::DmArray(inner) | CgTy::FixedArray(inner, _) => {
                                    (**inner).clone()
                                }
                                other => other.clone(),
                            }
                        } else {
                            blk_ret.clone()
                        };
                        callee_subst.insert(g, inferred);
                    }
                }
            }
        }

        let ret_ty = fdecl
            .ret
            .as_ref()
            .map(|r| self.lower_type(&r.ty, &callee_subst))
            .unwrap_or(CgTy::Void);
        let end_lbl = self.fresh_lbl(&format!("inl_{}_end", sanitize_sym(&fdecl.name)));
        let res_slot = if !matches!(ret_ty, CgTy::Void) {
            let z = self.zero_val(&ret_ty);
            Some(self.alloc_and_init_slot(&z))
        } else {
            None
        };

        // 3. Save caller context & set up callee context
        let caller_locals = std::mem::take(&mut fctx.locals);
        let caller_narrowed = std::mem::take(&mut fctx.narrowed_option_origins);
        let caller_owner = fctx.owner.take();
        let caller_subst = std::mem::replace(&mut fctx.subst, callee_subst.clone());
        let caller_mod = std::mem::replace(&mut self.current_module, mod_ctx.to_string());
        let caller_loop_stack = std::mem::take(&mut fctx.loop_stack);
        let caller_inline_ret_stack = fctx.inline_ret_stack.clone();

        let callee_owner = receiver.as_ref().and_then(|(_, ty)| match ty {
            CgTy::Struct(s) => Some(s.clone()),
            other => Self::cgty_builtin_name(other).map(|s| s.to_string()),
        });
        fctx.owner = callee_owner;

        if let Some((rptr, rty)) = receiver {
            fctx.locals.insert(
                "self".to_string(),
                LocalSlot {
                    ptr: rptr,
                    ty: rty,
                },
            );
        }
        let base_drop_depth = fctx.drop_scopes.len();
        fctx.drop_scopes.push(Vec::new());
        for ((_, _, pty_ast, _), (pname, mode, av)) in regular_params.iter().zip(eval_args)
        {
            let pty = self.lower_type(pty_ast, &callee_subst);
            let slot = if mode == ParamMode::Mut {
                LocalSlot {
                    ptr: av.reg,
                    ty: pty,
                }
            } else {
                let cv = self.coerce_val(av, &pty);
                self.alloc_and_init_slot(&cv)
            };
            if mode == ParamMode::Take {
                self.register_owned_local(&pname, &slot, fctx);
            }
            fctx.locals.insert(pname, slot);
        }

        // Push YieldTarget if a caller block was passed
        let pushed_yield = if let Some(blk) = block {
            fctx.yield_stack.push(YieldTarget {
                block: blk.clone(),
                caller_locals: caller_locals.clone(),
                caller_narrowed: caller_narrowed.clone(),
                caller_owner: caller_owner.clone(),
                caller_subst: caller_subst.clone(),
                caller_mod: caller_mod.clone(),
                caller_loop_stack: caller_loop_stack.clone(),
                caller_inline_ret_stack: caller_inline_ret_stack.clone(),
            });
            true
        } else {
            false
        };

        fctx.inline_ret_stack.push(InlineRetFrame {
            end_lbl: end_lbl.clone(),
            res_slot: res_slot.clone(),
            ret_ty: ret_ty.clone(),
            base_drop_depth,
        });

        // 4. Emit callee body inline!
        if let Some(body) = &fdecl.body {
            match body {
                FnBody::Expr(expr) => {
                    let prev_exp = fctx.expected_ty.replace(ret_ty.clone());
                    let v = self.emit_expr(expr, fctx);
                    fctx.expected_ty = prev_exp;
                    if !fctx.terminated {
                        if let Some(ref rslot) = res_slot {
                            self.mark_expr_escaped(expr, fctx);
                            self.mark_ptr_moved(&v.reg, fctx);
                            let c = self.coerce_val(v, &ret_ty);
                            self.store_into_ptr(&rslot.ptr, &c);
                        }
                    }
                }
                FnBody::Block(stmts) => {
                    let len = stmts.len();
                    for (idx, stmt) in stmts.iter().enumerate() {
                        if fctx.terminated {
                            break;
                        }
                        if idx + 1 == len && !matches!(ret_ty, CgTy::Void) {
                            if let StmtKind::Expr(e) = &stmt.kind {
                                let prev_exp = fctx.expected_ty.replace(ret_ty.clone());
                                let v = self.emit_expr(e, fctx);
                                fctx.expected_ty = prev_exp;
                                if !fctx.terminated {
                                    if let Some(ref rslot) = res_slot {
                                        self.mark_expr_escaped(e, fctx);
                                        self.mark_ptr_moved(&v.reg, fctx);
                                        let c = self.coerce_val(v, &ret_ty);
                                        self.store_into_ptr(&rslot.ptr, &c);
                                    }
                                }
                                continue;
                            }
                        }
                        self.emit_stmt(stmt, fctx);
                    }
                }
            }
        }

        // 5. Clean up callee scope & branch to `end_lbl`
        fctx.inline_ret_stack.pop();
        if pushed_yield {
            fctx.yield_stack.pop();
        }
        let callee_drops = fctx.drop_scopes.pop().unwrap_or_default();
        if !fctx.terminated {
            self.emit_drop_scope_vars(&callee_drops);
            writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{end_lbl}:").unwrap();

        // 6. Restore caller context
        fctx.locals = caller_locals;
        fctx.narrowed_option_origins = caller_narrowed;
        fctx.owner = caller_owner;
        fctx.subst = caller_subst;
        fctx.loop_stack = caller_loop_stack;
        self.current_module = caller_mod;

        if let Some(rslot) = res_slot {
            self.load_slot(&rslot)
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        }
    }

    pub(crate) fn emit_yield(&mut self, yargs: &[Expr], fctx: &mut FnEmitCtx) -> Val {
        // 1. Evaluate yield arguments in CALLEE context
        let mut arg_vals: Vec<Val> = Vec::with_capacity(yargs.len());
        for a in yargs {
            arg_vals.push(self.emit_expr(a, fctx));
        }

        // 2. Pop top YieldTarget
        let Some(yt) = fctx.yield_stack.pop() else {
            return Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            };
        };

        // 3. Swap to CALLER context (hiding callee's inline_ret_stack so `return` in caller block targets caller!)
        let callee_locals = std::mem::replace(&mut fctx.locals, yt.caller_locals.clone());
        let callee_narrowed =
            std::mem::replace(&mut fctx.narrowed_option_origins, yt.caller_narrowed.clone());
        let callee_owner = std::mem::replace(&mut fctx.owner, yt.caller_owner.clone());
        let callee_subst = std::mem::replace(&mut fctx.subst, yt.caller_subst.clone());
        let callee_mod = std::mem::replace(&mut self.current_module, yt.caller_mod.clone());
        let callee_loop_stack =
            std::mem::replace(&mut fctx.loop_stack, yt.caller_loop_stack.clone());
        let callee_inline_ret_stack =
            std::mem::replace(&mut fctx.inline_ret_stack, yt.caller_inline_ret_stack.clone());

        // 4. Bind block parameters (with auto-destructuring of single Tuple arg across `|k, v|`!)
        let mut bound_vals: Vec<Val> = Vec::new();
        if arg_vals.len() == 1 && yt.block.params.len() > 1 {
            if let CgTy::Tuple(elems) = arg_vals[0].ty.clone() {
                let lt = arg_vals[0].ty.llvm_name(self.opts.target);
                for (i, ety) in elems.iter().enumerate() {
                    bound_vals.push(self.load_agg_field(&lt, &arg_vals[0].reg, i, ety));
                }
            } else {
                bound_vals = arg_vals;
            }
        } else {
            bound_vals = arg_vals;
        }
        for (pname, bval) in yt.block.params.iter().zip(bound_vals) {
            if pname != "_" {
                let slot = self.alloc_and_init_slot(&bval);
                fctx.locals.insert(pname.clone(), slot);
            }
        }

        // 5. Wire `break` (exits yielding method) and `next` (continues to next iteration of yielding method)
        let yield_next_lbl = self.fresh_lbl("yield_next");
        let block_drop_depth = fctx.drop_scopes.len();
        let break_target = callee_inline_ret_stack
            .last()
            .map(|f| (f.end_lbl.clone(), f.base_drop_depth))
            .or_else(|| {
                fctx.loop_stack
                    .last()
                    .map(|(bl, bd, _, _)| (bl.clone(), *bd))
            })
            .unwrap_or_else(|| (yield_next_lbl.clone(), block_drop_depth));
        fctx.loop_stack.push((
            break_target.0,
            break_target.1,
            yield_next_lbl.clone(),
            block_drop_depth,
        ));

        let prev_exp = fctx.expected_ty.take();
        let res_val = self.emit_branch_stmts(&yt.block.body, fctx);
        fctx.expected_ty = prev_exp;
        fctx.loop_stack.pop();

        let block_res_slot = if !matches!(res_val.ty, CgTy::Void) {
            let z = self.zero_val(&res_val.ty);
            let s = self.alloc_and_init_slot(&z);
            if !fctx.terminated {
                self.store_into_ptr(&s.ptr, &res_val);
            }
            Some(s)
        } else {
            None
        };
        if !fctx.terminated {
            writeln!(self.body_ir, "  br label %{yield_next_lbl}").unwrap();
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{yield_next_lbl}:").unwrap();

        // 6. Restore CALLEE context and push YieldTarget back for the next `yield` in callee's loop!
        fctx.locals = callee_locals;
        fctx.narrowed_option_origins = callee_narrowed;
        fctx.owner = callee_owner;
        fctx.subst = callee_subst;
        fctx.loop_stack = callee_loop_stack;
        fctx.inline_ret_stack = callee_inline_ret_stack;
        self.current_module = callee_mod;
        fctx.yield_stack.push(yt);

        if let Some(s) = block_res_slot {
            self.load_slot(&s)
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        }
    }

    pub(crate) fn try_emit_locked_block(
        &mut self,
        callee: &Expr,
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        let ExprKind::FieldAccess { base, field, .. } = &callee.kind else {
            return None;
        };
        if field != "lock!" || !args.is_empty() {
            return None;
        }
        let blk = block?;

        // Check receiver type without emitting unless it is a `Locked[T]` struct.
        let env_tys: HashMap<String, CgTy> = fctx
            .locals
            .iter()
            .map(|(k, v)| (k.clone(), v.ty.clone()))
            .collect();
        let recv_ty = self.infer_expr_cgty(base, &env_tys, &fctx.subst, fctx.owner.as_deref())?;
        let CgTy::Struct(sname) = &recv_ty else {
            return None;
        };
        if !sname.starts_with("Locked__") && sname != "Locked" {
            return None;
        }
        let layout = self.structs.get(sname)?.clone();
        if layout.fields.len() < 2 {
            return None;
        }
        let mtx_ty = layout.fields[0].1.clone();
        let slot_ty = layout.fields[1].1.clone();
        let CgTy::DmArray(elem_ty) = slot_ty.clone() else {
            return None;
        };

        let recv_val = self.emit_expr(base, fctx);
        let struct_lt = recv_val.ty.llvm_name(self.opts.target);
        let mtx_idx = layout.llvm_field_indices.first().copied().unwrap_or(0);
        let slot_idx = layout.llvm_field_indices.get(1).copied().unwrap_or(1);

        let mtx_val = self.load_agg_field(&struct_lt, &recv_val.reg, mtx_idx, &mtx_ty);
        let mtx_lt = mtx_ty.llvm_name(self.opts.target);
        let mtx_ptr_val = self.load_agg_field(&mtx_lt, &mtx_val.reg, 0, &CgTy::RawPtr);

        let slot_val = self.load_agg_field(&struct_lt, &recv_val.reg, slot_idx, &slot_ty);
        let data_ptr = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {data_ptr} = load ptr, ptr {}",
            slot_val.reg
        )
        .unwrap();

        writeln!(
            self.body_ir,
            "  call void @dm_sync_mutex_lock(ptr {})",
            mtx_ptr_val.reg
        )
        .unwrap();

        let drop_depth = fctx.drop_scopes.len();
        fctx.drop_scopes.push(Vec::new());
        let bound_param_name = blk
            .params
            .first()
            .filter(|p| p.as_str() != "_")
            .cloned();
        fctx.lock_guards
            .push((mtx_ptr_val.reg.clone(), drop_depth, bound_param_name));

        let mut saved_local: Option<(String, Option<LocalSlot>)> = None;
        if let Some(pname) = blk.params.first() {
            if pname != "_" {
                let prev = fctx.locals.insert(
                    pname.clone(),
                    LocalSlot {
                        ptr: data_ptr,
                        ty: (*elem_ty).clone(),
                    },
                );
                saved_local = Some((pname.clone(), prev));
            }
        }

        let res_val = self.emit_branch_stmts(&blk.body, fctx);

        if let Some((pname, prev)) = saved_local {
            if let Some(old_slot) = prev {
                fctx.locals.insert(pname, old_slot);
            } else {
                fctx.locals.remove(&pname);
            }
        }

        let blk_drops = fctx.drop_scopes.pop().unwrap_or_default();
        let popped_guard = fctx.lock_guards.pop();
        if !fctx.terminated {
            self.emit_drop_scope_vars(&blk_drops);
            if let Some((mp, _, _)) = popped_guard {
                writeln!(self.body_ir, "  call void @dm_sync_mutex_unlock(ptr {mp})").unwrap();
            }
        }

        Some(res_val)
    }

    pub(crate) fn emit_call(
        &mut self,
        callee: &Expr,
        type_args: &[TypeArg],
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        if let Some(v) = self.try_emit_factory_call(callee, args, fctx) {
            return v;
        }
        if let Some(v) = self.try_emit_testing_call(callee, args, block, fctx) {
            return v;
        }
        if let Some(v) = self.try_emit_locked_block(callee, args, block, fctx) {
            return v;
        }
        // 0. Payload enum variant constructor: `Shape::Circle(2.5)` / `mod.Shape::Rect(3.0, 4.0)`
        if let ExprKind::Path { base, member } = &callee.kind {
            if let Some(ename) = self.resolve_type_expr_ident(base, Some(fctx)) {
                if (ename == "Option" && member == "Some")
                    || (ename == "Result" && matches!(member.as_str(), "Ok" | "Err"))
                {
                    let ctor_expr = Expr {
                        kind: ExprKind::Ident(member.clone()),
                        span: callee.span,
                    };
                    return self.emit_call(&ctor_expr, type_args, args, block, fctx);
                }
                if member == "from_bits" && !args.is_empty() {
                    if let Some(val) = self.try_emit_float_from_bits(&ename, args, fctx) {
                        return val;
                    }
                }
                if let Some(elayout) = self.payload_enums.get(&ename).cloned() {
                    if let Some(vlayout) = elayout.variants.get(member).cloned() {
                        let pty = CgTy::PayloadEnum(ename.clone());
                        let out = self.zero_val(&pty);
                        let tag_ty = elayout.tag_llvm_ty();
                        writeln!(
                            self.body_ir,
                            "  store {tag_ty} {}, ptr {}",
                            vlayout.tag, out.reg
                        )
                        .unwrap();
                        for (a, (fty, &foff)) in args
                            .iter()
                            .zip(vlayout.field_tys.iter().zip(vlayout.field_offsets.iter()))
                        {
                            let prev_exp = fctx.expected_ty.replace(fty.clone());
                            let av = self.emit_expr(&a.value, fctx);
                            fctx.expected_ty = prev_exp;
                            let cv = self.coerce_and_materialize_sink(&a.value, av, fty, fctx);
                            let fptr = self.emit_byte_offset_gep(&out.reg, foff);
                            self.store_into_ptr(&fptr, &cv);
                        }
                        return out;
                    }
                }
            }
        }

        // 1. Free function or built-in call (or local `Fn(...)` variable indirect call!)
        if let ExprKind::Ident(name) = &callee.kind {
            if let Some(slot) = fctx.locals.get(name).cloned() {
                if let CgTy::Fn { params, ret } = slot.ty.clone() {
                    let fn_val = self.load_slot(&slot);
                    return self.emit_indirect_call(fn_val, &params, &ret, args, fctx);
                }
            }
            // Option / Result constructors: `Some(v)`, `Ok(v)`, `Err(e)`
            if name == "Some" {
                let target_inner = match &fctx.expected_ty {
                    Some(CgTy::Option(t)) if !matches!(t.as_ref(), CgTy::Void) => {
                        Some(t.as_ref().clone())
                    }
                    _ => None,
                };
                let prev_exp = fctx.expected_ty.take();
                fctx.expected_ty = target_inner.clone();
                let v = if let Some(a0) = args.first() {
                    self.emit_expr(&a0.value, fctx)
                } else {
                    Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    }
                };
                fctx.expected_ty = prev_exp;
                let inner_val = if let Some(a0) = args.first() {
                    if let Some(ti) = target_inner {
                        self.coerce_and_materialize_sink(&a0.value, v, &ti, fctx)
                    } else {
                        self.materialize_owned_sink(&a0.value, v, fctx)
                    }
                } else {
                    v
                };
                return self.make_some(inner_val);
            }
            if name == "Ok" {
                let (target_ok, target_err) = match &fctx.expected_ty {
                    Some(CgTy::Result(ok, err)) => (Some(ok.as_ref().clone()), err.as_ref().clone()),
                    _ => match &fctx.ret_ty {
                        CgTy::Result(ok, err) => (Some(ok.as_ref().clone()), err.as_ref().clone()),
                        _ => (None, CgTy::Void),
                    },
                };
                let prev_exp = fctx.expected_ty.take();
                fctx.expected_ty = target_ok.clone();
                let v = if let Some(a0) = args.first() {
                    self.emit_expr(&a0.value, fctx)
                } else {
                    Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    }
                };
                fctx.expected_ty = prev_exp;
                let ok_val = match target_ok {
                    Some(tok) if !matches!(tok, CgTy::Void) => self.coerce_val(v, &tok),
                    _ => v,
                };
                let ok_val = if let Some(a0) = args.first() {
                    self.materialize_owned_sink(&a0.value, ok_val, fctx)
                } else {
                    ok_val
                };
                return self.make_result_ok(ok_val, target_err);
            }
            if name == "Err" {
                let (target_ok, target_err) = match &fctx.expected_ty {
                    Some(CgTy::Result(ok, err)) => (ok.as_ref().clone(), Some(err.as_ref().clone())),
                    _ => match &fctx.ret_ty {
                        CgTy::Result(ok, err) => (ok.as_ref().clone(), Some(err.as_ref().clone())),
                        _ => (CgTy::Void, None),
                    },
                };
                let prev_exp = fctx.expected_ty.take();
                fctx.expected_ty = target_err.clone();
                let ev = if let Some(a0) = args.first() {
                    self.emit_expr(&a0.value, fctx)
                } else {
                    Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    }
                };
                fctx.expected_ty = prev_exp;
                let err_val = match target_err {
                    Some(terr) if !matches!(terr, CgTy::Void) => self.coerce_val(ev, &terr),
                    _ => ev,
                };
                let err_val = if let Some(a0) = args.first() {
                    self.materialize_owned_sink(&a0.value, err_val, fctx)
                } else {
                    err_val
                };
                return self.make_result_err(target_ok, err_val);
            }
            // `old(expr)` inside `ensures`
            if name == "old" && args.len() == 1 {
                let key = format!("{:?}", args[0].value.kind);
                if let Some(snap) = fctx.old_snapshots.get(&key).cloned() {
                    return snap;
                }
                return self.emit_expr(&args[0].value, fctx);
            }

            // `task_scope do |s| ... end` (Real POSIX pthreads structured concurrency!)
            if name == "task_scope" {
                if let Some(blk) = block {
                    return self.emit_task_scope(blk, false, fctx);
                }
            }

            // `io_scope do |io| ... end` (Cooperative single-threaded executor — zero extra OS threads!)
            if name == "io_scope" {
                if let Some(blk) = block {
                    return self.emit_task_scope(blk, true, fctx);
                }
            }

            // `region do |arena| ... end`
            if name == "region" {
                if let Some(blk) = block {
                    let sz = self.opts.target.size_ty();
                    let arena = self.fresh_tmp();
                    writeln!(self.body_ir, "  {arena} = call ptr @dm_region_new({sz} 4096)")
                        .unwrap();
                    let arena_slot = self.alloc_and_init_slot(&Val {
                        reg: arena.clone(),
                        ty: CgTy::DmRegion,
                    });
                    // Register arena in an outer drop scope so inner locals drop BEFORE @dm_region_free,
                    // and early `return`/`break`/`next` still frees the region safely!
                    fctx.drop_scopes.push(Vec::new());
                    self.register_owned_local("__region_arena", &arena_slot, fctx);
                    fctx.drop_scopes.push(Vec::new());
                    let pre_locals = fctx.locals.clone();
                    let saved_narrowed = fctx.narrowed_option_origins.clone();
                    if let Some(p) = blk.params.first() {
                        fctx.locals.insert(p.clone(), arena_slot);
                    }
                    let mut last = Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                    for (i, s) in blk.body.iter().enumerate() {
                        if fctx.terminated {
                            break;
                        }
                        if i + 1 == blk.body.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                last = self.emit_expr(e, fctx);
                                self.mark_expr_escaped(e, fctx);
                                self.mark_ptr_moved(&last.reg, fctx);
                                continue;
                            }
                        }
                        self.emit_stmt(s, fctx);
                    }
                    Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
                    let inner_drops = fctx.drop_scopes.pop().unwrap_or_default();
                    let arena_drops = fctx.drop_scopes.pop().unwrap_or_default();
                    if !fctx.terminated {
                        self.emit_drop_scope_vars(&inner_drops);
                        self.emit_drop_scope_vars(&arena_drops);
                    }
                    return last;
                }
            }

            // Ruby-style IO & assertions
            if matches!(name.as_str(), "puts" | "print" | "eputs" | "eprint") {
                if let Some(arg) = args.first() {
                    let v = self.emit_expr(&arg.value, fctx);
                    self.emit_io_print(name, v, fctx);
                } else if name == "puts" || name == "eputs" {
                    let empty = self.make_static_str("");
                    let rt = if name == "eputs" {
                        "@dm_rt_eputs_str"
                    } else {
                        "@dm_rt_puts_str"
                    };
                    writeln!(self.body_ir, "  call void {rt}(ptr {})", empty.reg).unwrap();
                }
                return Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
            }
            if name == "assert" && !args.is_empty() {
                let v = self.emit_expr(&args[0].value, fctx);
                let fname = fctx.fn_name.clone();
                self.emit_contract_assert("assert", &fname, &v);
                return Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
            }

            // Struct constructor `Point(x: 1, y: 2)` or `Box[Int64](val: 42)` or `Box(val: 42)`
            if self.structs.contains_key(name) {
                return self.emit_struct_init(name, args, fctx);
            }
            if self.generic_structs.contains_key(name) {
                if !type_args.is_empty() {
                    let mangled =
                        self.instantiate_struct_from_type_args(name, type_args, &fctx.subst);
                    return self.emit_struct_init(&mangled, args, fctx);
                } else {
                    return self.emit_inferred_generic_struct_init(name, args, fctx);
                }
            }

            // `self.method(args)` implicit call inside `impl`
            if let Some(owner) = fctx.owner.clone() {
                let self_ptr = fctx
                    .locals
                    .get("self")
                    .map(|s| s.ptr.clone())
                    .unwrap_or_else(|| "%self".to_string());
                if let Some((bmod, bmdecl, bsubst)) = self.find_block_method(&owner, name) {
                    let sty = self.owner_cgty(&owner);
                    return self.emit_inline_yield_call(
                        &bmdecl,
                        Some((self_ptr, sty)),
                        type_args,
                        args,
                        block,
                        &bsubst,
                        &bmod,
                        fctx,
                    );
                }
                if let Some(meta) = self
                    .method_metas
                    .get(&(owner.clone(), name.clone()))
                    .cloned()
                    .or_else(|| self.ensure_generic_method(&owner, name))
                {
                    return self.emit_direct_call_with_block(&meta, Some(&self_ptr), args, block, fctx);
                }
            }

            // Free block/yielding function (`def repeat(n: Int64); ... yield i ... end`)
            if let Some((bmod, bfdecl)) = self
                .module_block_fns
                .get(&(self.current_module.clone(), name.clone()))
                .cloned()
                .map(|f| (self.current_module.clone(), f))
                .or_else(|| self.block_fns.get(name).cloned())
            {
                return self.emit_inline_yield_call(
                    &bfdecl,
                    None,
                    type_args,
                    args,
                    block,
                    &HashMap::new(),
                    &bmod,
                    fctx,
                );
            }

            // Regular function: check module-local first (private + public), then global public
            if let Some(meta) = self
                .module_fn_metas
                .get(&(self.current_module.clone(), name.clone()))
                .cloned()
                .or_else(|| self.fn_metas.get(name).cloned())
            {
                return self.emit_direct_call_with_block(&meta, None, args, block, fctx);
            }

            // Generic or trait-polymorphic function -> monomorphize on demand!
            if let Some((gmod, gdecl)) = self
                .module_generic_fns
                .get(&(self.current_module.clone(), name.clone()))
                .cloned()
                .map(|g| (self.current_module.clone(), g))
                .or_else(|| self.generic_fns.get(name).cloned())
            {
                return self.emit_generic_fn_call(
                    &gdecl,
                    None,
                    type_args,
                    args,
                    fctx,
                    &gmod,
                );
            }
        }

        // 2. Method / Type constructor call: `base.method(args) [block]`
        if let ExprKind::FieldAccess {
            base,
            field,
            safe_nav,
        } = &callee.kind
        {
            if *safe_nav {
                let prev_exp = fctx.expected_ty.take();
                let bval = self.emit_expr(base, fctx);
                fctx.expected_ty = prev_exp;
                return self.emit_safe_nav(bval, field, args, block, fctx);
            }
            // Static namespace builtins: `File.*`, `Math.*`, `Bits.*`, `Simd.*`, `Clock.*`, `Env.*`, `Ffi.*`, `extern_spec` libs, and qualified module calls (`fs.read_string`)!
            if let ExprKind::Ident(bname) = &base.kind {
                match bname.as_str() {
                    "File"
                        if matches!(
                            field.as_str(),
                            "read" | "write" | "exists?" | "append" | "remove" | "size"
                        ) =>
                    {
                        return self.emit_file_call(field, args, fctx);
                    }
                    "Math" => return self.emit_math_call(field, args, fctx),
                    "Bits" => return self.emit_bits_call(field, args, fctx),
                    "Simd" => return self.emit_simd_call(field, args, fctx),
                    "Clock" => return self.emit_clock_call(field, args, fctx),
                    "Env" => return self.emit_env_call(field, args, fctx),
                    "Ffi" => return self.emit_ffi_call(field, type_args, args, fctx),
                    "Target" => return self.emit_target_call(field),
                    "Mem" => return self.emit_mem_call(field, type_args, args, fctx),
                    "Atomic" => return self.emit_atomic_call(field, args, fctx),
                    "Cpu" => return self.emit_cpu_call(field, args, fctx),
                    "Gpu" => return self.emit_gpu_call(field, args, fctx),
                    "Float4x2" | "FP4x2" if field == "pack" => {
                        return self.emit_gpu_call("fp4x2_pack", args, fctx);
                    }
                    "Float32" | "F32" | "Float64" | "F64" | "Float" | "Float16" | "F16"
                    | "BFloat16" | "BF16"
                        if field == "from_bits" && !args.is_empty() =>
                    {
                        if let Some(val) = self.try_emit_float_from_bits(bname, args, fctx) {
                            return val;
                        }
                    }
                    "CryptoHw" => return self.emit_crypto_hw_call(field, args, fctx),
                    _ => {
                        if let Some(vty) = Self::simd_vec_alias_cgty(bname) {
                            return self.emit_simd_vec_static_call(&vty, field, args, fctx);
                        }
                    }
                }
                // Static methods on generic type param (e.g. `K.default` inside `impl[K, V]`)
                if let Some(sub_ty) = fctx.subst.get(bname).cloned() {
                    let concrete_name = match &sub_ty {
                        CgTy::Struct(s) => Some(s.clone()),
                        other => Self::cgty_builtin_name(other).map(|s| s.to_string()),
                    };
                    if let Some(cname) = concrete_name {
                        if let Some(meta) = self
                            .method_metas
                            .get(&(cname.clone(), field.clone()))
                            .cloned()
                            .or_else(|| self.ensure_generic_method(&cname, field))
                        {
                            return self.emit_direct_call(&meta, Some("null"), args, fctx);
                        }
                    }
                }
            }
            // Qualified module function call: e.g. `json.parse(s)`, `std.fs.read_string(p)`, `map.group_by(...) { ... }`
            if let ExprKind::Call {
                callee: inner_callee,
                type_args: base_targs,
                ..
            } = &base.kind
            {
                if let Some(bname) = self.resolve_type_expr_ident(inner_callee, Some(fctx)) {
                    if bname == "Vec" && !self.structs.contains_key("Vec") && base_targs.len() == 2 {
                        let vty = self.lower_vec_type_args(base_targs, &fctx.subst);
                        return self.emit_simd_vec_static_call(&vty, field, args, fctx);
                    }
                }
            }
            if let Some(target_mod) = self.resolve_module_expr(base, Some(fctx)) {
                if let Some(bfdecl) = self
                    .module_block_fns
                    .get(&(target_mod.clone(), field.clone()))
                    .cloned()
                {
                    return self.emit_inline_yield_call(
                        &bfdecl,
                        None,
                        type_args,
                        args,
                        block,
                        &HashMap::new(),
                        &target_mod,
                        fctx,
                    );
                }
                if let Some(meta) = self
                    .module_fn_metas
                    .get(&(target_mod.clone(), field.clone()))
                    .cloned()
                {
                    return self.emit_direct_call_with_block(&meta, None, args, block, fctx);
                }
                if let Some(gdecl) = self
                    .module_generic_fns
                    .get(&(target_mod.clone(), field.clone()))
                    .cloned()
                {
                    return self.emit_generic_fn_call(
                        &gdecl,
                        Some(&target_mod),
                        type_args,
                        args,
                        fctx,
                        &target_mod,
                    );
                }
            }
            // Static methods / extern calls on bare or module-qualified types (e.g. `GraphNode.root(...)`, `sqlite.SqliteDb.open(...)`, `process.Command.new("true")`)
            if let Some(bname) = self.resolve_type_expr_ident(base, Some(fctx)) {
                if let Some(emeta) = self
                    .extern_fns
                    .get(&(bname.clone(), field.clone()))
                    .cloned()
                {
                    return self.emit_extern_call(&emeta, args, fctx);
                }
                let has_named = args.iter().any(|a| a.name.is_some());
                if !(field == "new" && has_named) {
                    if let Some(meta) = self
                        .method_metas
                        .get(&(bname.clone(), field.clone()))
                        .cloned()
                    {
                        return self.emit_direct_call_with_block(&meta, Some("null"), args, block, fctx);
                    }
                }
            }
            // Static methods on generic structs: e.g. `Box[Int64].wrap(42)`, `mod.Box[Int64].wrap(42)`
            if let ExprKind::Call {
                callee: inner_callee,
                type_args: base_targs,
                ..
            } = &base.kind
            {
                if let Some(bname) = self.resolve_type_expr_ident(inner_callee, Some(fctx)) {
                    if self.generic_structs.contains_key(&bname) {
                        let mangled = self.instantiate_struct_from_type_args(
                            &bname,
                            base_targs,
                            &fctx.subst,
                        );
                        let has_named = args.iter().any(|a| a.name.is_some());
                        if !(field == "new" && has_named) {
                            if let Some(meta) = self.ensure_generic_method(&mangled, field) {
                                return self.emit_direct_call(&meta, Some("null"), args, fctx);
                            }
                        }
                        if field == "new" {
                            return self.emit_struct_init(&mangled, args, fctx);
                        }
                    }
                }
            }
            // Constructors: `Struct.new(...)`, `Box.new(...)`, `String.with_capacity(...)`, `Array[T].new`, `Pool[T].new`, `FixedArray.filled(v)`
            if matches!(field.as_str(), "new" | "with_capacity" | "filled") {
                if let Some(v) = self.try_emit_type_constructor(base, field, args, fctx) {
                    return v;
                }
            }

            // Never silently lower an unresolved associated call on a struct/enum type to `i64 0`!
            if let Some(bname) = self.resolve_type_expr_ident(base, Some(fctx)) {
                let is_known_type = self.structs.contains_key(&bname)
                    || self.generic_structs.contains_key(&bname)
                    || self.enums.contains_key(&bname)
                    || self.payload_enums.contains_key(&bname);
                if is_known_type
                    && !self.is_const_name(&bname)
                    && !self.statics.contains_key(&bname)
                    && !self.fn_metas.contains_key(&bname)
                {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "codegen error: unresolved associated function or method `{bname}.{field}`"
                            ),
                            callee.span,
                        )
                        .with_code("C0002"),
                    );
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::I64,
                    };
                }
            }

            // If `base` is an Option[T] narrowed to T, still allow explicit `.unwrap()` / `.unwrap_or(...)` / `.some?` / `.none?`!
            if let Some(v) = self.try_emit_narrowed_option_method(base, field, fctx) {
                return v;
            }

            // Special receiver-mutating methods need lvalue pointer if available
            let bval = if let Some((ptr, ty)) = self.emit_lvalue_ptr(base, fctx) {
                if ty.is_aggregate() {
                    Val { reg: ptr, ty }
                } else {
                    self.load_slot(&LocalSlot { ptr, ty })
                }
            } else {
                self.emit_expr(base, fctx)
            };
            // Calling a `Fn(...)` struct field directly: e.g. `route.handler(req)`
            if let CgTy::Struct(ref sname) = bval.ty {
                if !self.method_metas.contains_key(&(sname.clone(), field.clone())) {
                    if let Some(layout) = self.structs.get(sname).cloned() {
                        if let Some((fidx, (_, CgTy::Fn { params, ret }))) = layout
                            .fields
                            .iter()
                            .enumerate()
                            .find(|(_, (n, _))| n == field)
                        {
                            let lidx = layout.llvm_field_idx(fidx);
                            let gep = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {gep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {lidx}",
                                bval.reg
                            )
                            .unwrap();
                            let fptr = self.fresh_tmp();
                            writeln!(self.body_ir, "  {fptr} = load ptr, ptr {gep}").unwrap();
                            let fn_val = Val {
                                reg: fptr,
                                ty: CgTy::Fn {
                                    params: params.clone(),
                                    ret: ret.clone(),
                                },
                            };
                            return self.emit_indirect_call(fn_val, params, ret, args, fctx);
                        }
                    }
                }
            }
            return self.emit_field_or_method(bval, field, args, block, fctx);
        }

        // Calling `@handler(args...)` (struct field of type `Fn`) or arbitrary expression returning `Fn`
        // (e.g. `handlers[i](x)`, `make_handler()(x)`, `(|x: Int64| x + 1)(41)`).
        let cval = self.emit_expr(callee, fctx);
        if let CgTy::Fn { params, ret } = cval.ty.clone() {
            return self.emit_indirect_call(cval, &params, &ret, args, fctx);
        }

        Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        }
    }

    pub(crate) fn emit_file_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "read" if !args.is_empty() => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let ps = self.string_to_str(&pv);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_file_read(ptr {}, ptr {})",
                    out.reg, ps.reg
                )
                .unwrap();
                out
            }
            "write" if args.len() >= 2 => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let cv = self.emit_expr(&args[1].value, fctx);
                let ps = self.string_to_str(&pv);
                let cs = self.string_to_str(&cv);
                let r = self.fresh_tmp();
                let b = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {r} = call i32 @dm_rt_file_write(ptr {}, ptr {})",
                    ps.reg, cs.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {b} = icmp ne i32 {r}, 0").unwrap();
                Val { reg: b, ty: CgTy::I1 }
            }
            "exists?" if !args.is_empty() => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let ps = self.string_to_str(&pv);
                let r = self.fresh_tmp();
                let b = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {r} = call i32 @dm_rt_file_exists(ptr {})",
                    ps.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {b} = icmp ne i32 {r}, 0").unwrap();
                Val { reg: b, ty: CgTy::I1 }
            }
            "append" if args.len() >= 2 => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let cv = self.emit_expr(&args[1].value, fctx);
                let ps = self.string_to_str(&pv);
                let cs = self.string_to_str(&cv);
                let r = self.fresh_tmp();
                let b = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {r} = call i32 @dm_rt_file_append(ptr {}, ptr {})",
                    ps.reg, cs.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {b} = icmp ne i32 {r}, 0").unwrap();
                Val { reg: b, ty: CgTy::I1 }
            }
            "remove" if !args.is_empty() => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let ps = self.string_to_str(&pv);
                let r = self.fresh_tmp();
                let b = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {r} = call i32 @dm_rt_file_remove(ptr {})",
                    ps.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {b} = icmp ne i32 {r}, 0").unwrap();
                Val { reg: b, ty: CgTy::I1 }
            }
            "size" if !args.is_empty() => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let ps = self.string_to_str(&pv);
                let r = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {r} = call i64 @dm_rt_file_size(ptr {})",
                    ps.reg
                )
                .unwrap();
                Val {
                    reg: r,
                    ty: CgTy::I64,
                }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::I1,
            },
        }
    }

    pub(crate) fn emit_math_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "sqrt" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let t = self.fresh_tmp();
                let fmf = self.fmf();
                writeln!(
                    self.body_ir,
                    "  {t} = call {fmf}double @llvm.sqrt.f64(double {})",
                    fv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::F64,
                }
            }
            "abs" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let t = self.fresh_tmp();
                let fmf = self.fmf();
                writeln!(
                    self.body_ir,
                    "  {t} = call {fmf}double @llvm.fabs.f64(double {})",
                    fv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::F64,
                }
            }
            "floor" | "ceil" | "round" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call double @llvm.{method}.f64(double {})",
                    fv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::F64,
                }
            }
            "cbrt" | "sin" | "cos" | "tan" | "exp" | "ln" | "log2" | "log10"
                if !args.is_empty() =>
            {
                let v = self.emit_expr(&args[0].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call double @dm_f64_{method}(double {})",
                    fv.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::F64,
                }
            }
            "atan2" | "pow" | "fmod" if args.len() >= 2 => {
                let v0 = self.emit_expr(&args[0].value, fctx);
                let v1 = self.emit_expr(&args[1].value, fctx);
                let f0 = self.coerce_val(v0, &CgTy::F64);
                let f1 = self.coerce_val(v1, &CgTy::F64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call double @dm_f64_{method}(double {}, double {})",
                    f0.reg, f1.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::F64,
                }
            }
            "nan?" | "is_nan?" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = fcmp uno double {}, {}",
                    fv.reg, fv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::I1,
                }
            }
            "finite?" | "is_finite?" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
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
                Val {
                    reg: t,
                    ty: CgTy::I1,
                }
            }
            "fmt_f64" if args.len() >= 2 => {
                let v = self.emit_expr(&args[0].value, fctx);
                let p = self.emit_expr(&args[1].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let pv = self.coerce_val(p, &CgTy::I32);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_f64_format(ptr {}, double {}, i32 {})",
                    out.reg, fv.reg, pv.reg
                )
                .unwrap();
                out
            }
            _ => Val {
                reg: "0.0".to_string(),
                ty: CgTy::F64,
            },
        }
    }

    pub(crate) fn emit_bits_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "popcount" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let uv = self.coerce_val(v, &CgTy::U64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i64 @llvm.ctpop.i64(i64 {})",
                    uv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::U64,
                }
            }
            "clz" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let uv = self.coerce_val(v, &CgTy::U64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i64 @llvm.ctlz.i64(i64 {}, i1 false)",
                    uv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::U64,
                }
            }
            "ctz" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let uv = self.coerce_val(v, &CgTy::U64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i64 @llvm.cttz.i64(i64 {}, i1 false)",
                    uv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::U64,
                }
            }
            "bswap64" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let uv = self.coerce_val(v, &CgTy::U64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i64 @llvm.bswap.i64(i64 {})",
                    uv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::U64,
                }
            }
            "bswap32" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let uv = self.coerce_val(v, &CgTy::U32);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i32 @llvm.bswap.i32(i32 {})",
                    uv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::U32,
                }
            }
            "rotl64" | "rotr64" if args.len() >= 2 => {
                let x = self.emit_expr(&args[0].value, fctx);
                let n = self.emit_expr(&args[1].value, fctx);
                self.emit_int_rotate(x, n, CgTy::U64, method == "rotl64")
            }
            "rotl32" | "rotr32" if args.len() >= 2 => {
                let x = self.emit_expr(&args[0].value, fctx);
                let n = self.emit_expr(&args[1].value, fctx);
                self.emit_int_rotate(x, n, CgTy::U32, method == "rotl32")
            }
            "bit_reverse64" if !args.is_empty() => {
                let x = self.emit_expr(&args[0].value, fctx);
                self.emit_bit_reverse(x, CgTy::U64)
            }
            "bit_reverse32" if !args.is_empty() => {
                let x = self.emit_expr(&args[0].value, fctx);
                self.emit_bit_reverse(x, CgTy::U32)
            }
            "pext64" | "pdep64" if args.len() >= 2 => {
                let x = self.emit_expr(&args[0].value, fctx);
                let m = self.emit_expr(&args[1].value, fctx);
                self.emit_bmi2_pext_pdep(x, m, CgTy::U64, method == "pext64", fctx)
            }
            "pext32" | "pdep32" if args.len() >= 2 => {
                let x = self.emit_expr(&args[0].value, fctx);
                let m = self.emit_expr(&args[1].value, fctx);
                self.emit_bmi2_pext_pdep(x, m, CgTy::U32, method == "pext32", fctx)
            }
            "clmul64" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                self.emit_clmul64(a, b, fctx)
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::U64,
            },
        }
    }

    pub(crate) fn emit_generic_fn_call(
        &mut self,
        gdecl: &FnDecl,
        mod_prefix: Option<&str>,
        type_args: &[TypeArg],
        args: &[Arg],
        fctx: &mut FnEmitCtx,
        mod_ctx: &str,
    ) -> Val {
        let regular_params: Vec<(ParamMode, &str, &TypeExpr, Option<&Expr>)> = gdecl
            .params
            .iter()
            .filter_map(|p| match p {
                Param::Regular {
                    mode,
                    name,
                    ty,
                    default,
                    ..
                } => Some((*mode, name.as_str(), ty, default.as_ref())),
                Param::Uses { .. } => None,
            })
            .collect();
        let mut ordered: Vec<Option<&Arg>> = vec![None; regular_params.len()];
        let mut pos_idx = 0usize;
        for a in args {
            if let Some(ref aname) = a.name {
                if let Some(idx) = regular_params.iter().position(|(_, n, _, _)| n == aname) {
                    ordered[idx] = Some(a);
                }
            } else {
                while pos_idx < ordered.len() && ordered[pos_idx].is_some() {
                    pos_idx += 1;
                }
                if pos_idx < ordered.len() {
                    ordered[pos_idx] = Some(a);
                    pos_idx += 1;
                }
            }
        }
        let mut eval_args = Vec::new();
        for (i, (mode, _, _, def_expr)) in regular_params.iter().enumerate() {
            if let Some(a) = ordered.get(i).copied().flatten() {
                if *mode == ParamMode::Mut {
                    let inner = match &a.value.kind {
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            expr,
                        } => expr.as_ref(),
                        _ => &a.value,
                    };
                    if let Some((ptr, ty)) = self.emit_lvalue_ptr(inner, fctx) {
                        eval_args.push((Val { reg: ptr, ty }, true));
                        continue;
                    }
                    let v = self.emit_expr(&a.value, fctx);
                    let slot = self.store_to_slot(&v);
                    eval_args.push((
                        Val {
                            reg: slot.ptr,
                            ty: slot.ty,
                        },
                        true,
                    ));
                    continue;
                }
                eval_args.push((self.emit_expr(&a.value, fctx), false));
                if *mode == ParamMode::Take {
                    self.mark_expr_escaped(&a.value, fctx);
                }
            } else if let Some(de) = def_expr {
                eval_args.push((self.emit_expr(de, fctx), false));
            }
        }
        let mut subst = HashMap::new();
        let mut generic_names = HashSet::new();
        for (i, gp) in gdecl.generics.iter().enumerate() {
            if let GenericParam::Type { name: gp_name, .. } = gp {
                generic_names.insert(gp_name.clone());
                if let Some(TypeArg::Type(t)) = type_args.get(i) {
                    let cty = self.lower_type(t, &fctx.subst);
                    subst.insert(gp_name.clone(), cty);
                }
            }
        }
        for ((_, _, pty, _), (av, _)) in regular_params.iter().zip(eval_args.iter()) {
            self.unify_type_expr(pty, &av.ty, &generic_names, &mut subst);
        }
        // Infer remaining generic params from expected return type (if any)
        if let (Some(ret_spec), Some(exp_ty)) = (&gdecl.ret, &fctx.expected_ty) {
            self.unify_type_expr(&ret_spec.ty, exp_ty, &generic_names, &mut subst);
        }
        // Infer remaining generic params from parameterized trait bounds (e.g. `I: Iterator[T]`)
        // by inspecting the concrete struct's trait impls or `next! -> Option[Item]` method.
        for gp in &gdecl.generics {
            if let GenericParam::Type {
                name: gp_name,
                bounds,
                ..
            } = gp
            {
                if let Some(CgTy::Struct(sname)) = subst.get(gp_name).cloned() {
                    for bound in bounds {
                        if let TypeKind::Named { path, args: bargs } = &bound.kind {
                            if let Some(tr_name) = path.last() {
                                if !bargs.is_empty() {
                                    if let Some(impls) = self.struct_trait_impls.get(&sname).cloned()
                                    {
                                        for (tn, tr_ty, _) in impls {
                                            if tn == *tr_name {
                                                if let TypeKind::Named { args: iargs, .. } =
                                                    &tr_ty.kind
                                                {
                                                    for (ba, ia) in bargs.iter().zip(iargs.iter()) {
                                                        if let (
                                                            TypeArg::Type(bty),
                                                            TypeArg::Type(ity),
                                                        ) = (ba, ia)
                                                        {
                                                            let concrete =
                                                                self.lower_type(ity, &HashMap::new());
                                                            self.unify_type_expr(
                                                                bty,
                                                                &concrete,
                                                                &generic_names,
                                                                &mut subst,
                                                            );
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if let Some((base, struct_subst)) =
                                        self.struct_generics_origin.get(&sname).cloned()
                                    {
                                        if let Some(gimpls) = self.generic_impls.get(&base).cloned()
                                        {
                                            for (_, id) in gimpls {
                                                if let Some(tr_ty) = &id.trait_ty {
                                                    if let TypeKind::Named {
                                                        path: ipath,
                                                        args: iargs,
                                                    } = &tr_ty.kind
                                                    {
                                                        if ipath.last().map(|s| s.as_str())
                                                            == Some(tr_name.as_str())
                                                        {
                                                            for (ba, ia) in
                                                                bargs.iter().zip(iargs.iter())
                                                            {
                                                                if let (
                                                                    TypeArg::Type(bty),
                                                                    TypeArg::Type(ity),
                                                                ) = (ba, ia)
                                                                {
                                                                    let concrete = self.lower_type(
                                                                        ity,
                                                                        &struct_subst,
                                                                    );
                                                                    self.unify_type_expr(
                                                                        bty,
                                                                        &concrete,
                                                                        &generic_names,
                                                                        &mut subst,
                                                                    );
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if tr_name == "Iterator" {
                                        if let Some(TypeArg::Type(bty)) = bargs.first() {
                                            if let Some(next_meta) = self
                                                .method_metas
                                                .get(&(sname.clone(), "next!".to_string()))
                                                .cloned()
                                                .or_else(|| {
                                                    self.ensure_generic_method(&sname, "next!")
                                                })
                                            {
                                                if let CgTy::Option(item_ty) = next_meta.ret {
                                                    self.unify_type_expr(
                                                        bty,
                                                        &item_ty,
                                                        &generic_names,
                                                        &mut subst,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut suffix_parts = Vec::new();
        if !gdecl.generics.is_empty() {
            for gp in &gdecl.generics {
                if let GenericParam::Type { name: gp_name, .. } = gp {
                    let cty = subst.get(gp_name).cloned().unwrap_or(CgTy::I64);
                    suffix_parts.push(cty.mangle());
                }
            }
        } else {
            for p in &gdecl.params {
                if let Param::Regular { ty, .. } = p {
                    let tname = self.type_ident(ty);
                    if self.traits.contains_key(&tname) {
                        if let Some(cty) = subst.get(&tname) {
                            suffix_parts.push(cty.mangle());
                        }
                    }
                }
            }
        }
        let mono_name = if let Some(mp) = mod_prefix {
            format!(
                "dm_mod_{}__{}__{}",
                sanitize_sym(mp),
                sanitize_sym(&gdecl.name),
                suffix_parts.join("_")
            )
        } else {
            format!(
                "dm_fn_{}__{}",
                sanitize_sym(&gdecl.name),
                suffix_parts.join("_")
            )
        };
        let meta = self.build_fn_meta(gdecl, None, Some(&mono_name), &subst);
        if self.monomorphized.insert(mono_name.clone()) {
            self.pending_monos
                .push((mono_name, gdecl.clone(), None, subst, mod_ctx.to_string()));
        }
        self.emit_direct_call_with_lvalue_vals(&meta, None, eval_args, fctx)
    }

    pub(crate) fn try_emit_float_from_bits(
        &mut self,
        ty_name: &str,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        let (int_ty, int_ll, float_ty, float_ll) = match ty_name {
            "Float32" | "F32" => (CgTy::U32, "i32", CgTy::F32, "float"),
            "Float64" | "F64" | "Float" => (CgTy::U64, "i64", CgTy::F64, "double"),
            "Float16" | "F16" => (CgTy::U16, "i16", CgTy::F16, "half"),
            "BFloat16" | "BF16" => (CgTy::U16, "i16", CgTy::BF16, "bfloat"),
            _ => return None,
        };
        let av = self.emit_expr(&args[0].value, fctx);
        let iv = self.coerce_val(av, &int_ty);
        let t = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {t} = bitcast {int_ll} {} to {float_ll}",
            iv.reg
        )
        .unwrap();
        self.stats.intrinsics_lowered += 1;
        Some(Val {
            reg: t,
            ty: float_ty,
        })
    }

}
