use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use demantoid_ast::*;
use demantoid_opt::{is_safe_assume_expr, split_conjunctions, AssumeBaseTy, OptLevel};

use crate::*;

impl LlvmCodegen {
    pub(crate) fn emit_for_loop(
        &mut self,
        pattern: &Pattern,
        iter: &Expr,
        body: &[Stmt],
        fctx: &mut FnEmitCtx,
    ) {
        // Fast path 1: Range literal `for i in a..b` / `a..=b` / `a...b`
        if let ExprKind::Range {
            start,
            end,
            inclusive,
        } = &iter.kind
        {
            let start_val = start
                .as_ref()
                .map(|e| self.emit_expr(e, fctx))
                .unwrap_or(Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
            let end_val = if let Some(ee) = end {
                let ev = self.emit_expr(ee, fctx);
                self.coerce_val(ev, &start_val.ty)
            } else {
                let max_str = match &start_val.ty {
                    CgTy::I8 => i8::MAX.to_string(),
                    CgTy::I16 => i16::MAX.to_string(),
                    CgTy::I32 => i32::MAX.to_string(),
                    CgTy::I64 => i64::MAX.to_string(),
                    CgTy::U8 => u8::MAX.to_string(),
                    CgTy::U16 => u16::MAX.to_string(),
                    CgTy::U32 => u32::MAX.to_string(),
                    CgTy::U64 => u64::MAX.to_string(),
                    _ => i64::MAX.to_string(),
                };
                Val {
                    reg: max_str,
                    ty: start_val.ty.clone(),
                }
            };
            let idx_slot = self.alloc_and_init_slot(&start_val);
            let idx_ll = start_val.ty.llvm_name(self.opts.target);
            let cmp_op = if start_val.ty.is_unsigned() {
                if *inclusive { "icmp ule" } else { "icmp ult" }
            } else if *inclusive {
                "icmp sle"
            } else {
                "icmp slt"
            };

            let cond_l = self.fresh_lbl("for_c");
            let body_l = self.fresh_lbl("for_b");
            let step_l = self.fresh_lbl("for_s");
            let end_l = self.fresh_lbl("for_e");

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
            let pre_locals = fctx.locals.clone();
            let saved_narrowed = fctx.narrowed_option_origins.clone();
            let mut saved_binds = Vec::new();
            self.bind_runtime_pattern(pattern, cur, fctx, &mut saved_binds);
            let drop_depth = fctx.drop_scopes.len();
            fctx.drop_scopes.push(Vec::new());
            fctx.loop_stack
                .push((end_l.clone(), drop_depth, step_l.clone(), drop_depth));
            for s in body {
                self.emit_stmt(s, fctx);
            }
            fctx.loop_stack.pop();
            let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
            Self::restore_pattern_bindings(fctx, saved_binds);
            Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
            if !fctx.terminated {
                self.emit_drop_scope_vars(&iter_drops);
                writeln!(self.body_ir, "  br label %{step_l}").unwrap();
            }
            fctx.terminated = false;

            writeln!(self.body_ir, "{step_l}:").unwrap();
            let cur2 = self.load_slot(&idx_slot);
            if *inclusive && end.is_some() {
                // Guard against wraparound infinite loop when `end == TYPE::MAX` (e.g. `0_u8..=255_u8`).
                let at_end = self.fresh_tmp();
                let inc_l = self.fresh_lbl("for_inc");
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
            let nxt = self.fresh_tmp();
            let step_flags = if self.opts.opt_level != OptLevel::O0 && end.is_some() {
                self.stats.nsw_nuw_ops += 1;
                if start_val.ty.is_unsigned() {
                    " nuw"
                } else {
                    " nsw"
                }
            } else {
                ""
            };
            writeln!(
                self.body_ir,
                "  {nxt} = add{step_flags} {idx_ll} {}, 1",
                cur2.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  store {idx_ll} {nxt}, ptr {}", idx_slot.ptr).unwrap();
            writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

            writeln!(self.body_ir, "{end_l}:").unwrap();
            return;
        }

        // Evaluate iter (prefer lvalue ptr so we don't copy aggregates or lose mutability for iterators!)
        let is_lvalue_iter = matches!(
            iter.kind,
            ExprKind::Ident(_)
                | ExprKind::FieldRef(_)
                | ExprKind::FieldAccess { .. }
                | ExprKind::Index { .. }
        );
        let (iter_val, drop_temp_iter) = if let Some((ptr, ty)) = self.emit_lvalue_ptr(iter, fctx) {
            let v = if ty.is_aggregate() {
                Val { reg: ptr, ty }
            } else {
                self.load_slot(&LocalSlot { ptr, ty })
            };
            (v, false)
        } else {
            let v = self.emit_expr(iter, fctx);
            let should_drop = !is_lvalue_iter && self.is_droppable(&v.ty);
            (v, should_drop)
        };

        match iter_val.ty.clone() {
            // Fast path 2: Array[T] (reload len/data each iteration so mutating `arr` inside body cannot UAF;
            // LLVM LICM hoists both loads automatically when the loop body does not mutate `arr`.)
            CgTy::DmArray(elem_ty) => {
                let sz = self.opts.target.size_ty();
                let idx = self.alloc_and_init_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
                let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
                let direct_gep = Self::can_direct_gep_array_elem(&elem_ty);

                let cond_l = self.fresh_lbl("for_arr_c");
                let body_l = self.fresh_lbl("for_arr_b");
                let step_l = self.fresh_lbl("for_arr_s");
                let end_l = self.fresh_lbl("for_arr_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let i = self.load_slot(&idx);
                let len_gep = self.fresh_tmp();
                let len = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {len_gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                    iter_val.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {len} = load {sz}, ptr {len_gep}").unwrap();
                let len64 = self.from_size_val(len);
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
                let isz = self.coerce_size(i);
                let eptr = self.fresh_tmp();
                if direct_gep {
                    let data_ptr = self.fresh_tmp();
                    writeln!(self.body_ir, "  {data_ptr} = load ptr, ptr {}", iter_val.reg)
                        .unwrap();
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
                        iter_val.reg, isz.reg
                    )
                    .unwrap();
                }
                let eval = self.load_slot(&LocalSlot {
                    ptr: eptr,
                    ty: *elem_ty,
                });
                let pre_locals = fctx.locals.clone();
                let saved_narrowed = fctx.narrowed_option_origins.clone();
                let mut saved_binds = Vec::new();
                self.bind_runtime_pattern(pattern, eval, fctx, &mut saved_binds);
                let drop_depth = fctx.drop_scopes.len();
                fctx.drop_scopes.push(Vec::new());
                fctx.loop_stack
                    .push((end_l.clone(), drop_depth, step_l.clone(), drop_depth));
                for s in body {
                    self.emit_stmt(s, fctx);
                }
                fctx.loop_stack.pop();
                let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
                Self::restore_pattern_bindings(fctx, saved_binds);
                Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
                if !fctx.terminated {
                    self.emit_drop_scope_vars(&iter_drops);
                    writeln!(self.body_ir, "  br label %{step_l}").unwrap();
                }
                fctx.terminated = false;

                writeln!(self.body_ir, "{step_l}:").unwrap();
                let i2 = self.load_slot(&idx);
                let ni = self.fresh_tmp();
                let step_flags = if self.opts.opt_level != OptLevel::O0 {
                    self.stats.nsw_nuw_ops += 1;
                    " nsw nuw"
                } else {
                    ""
                };
                writeln!(self.body_ir, "  {ni} = add{step_flags} i64 {}, 1", i2.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

                writeln!(self.body_ir, "{end_l}:").unwrap();
            }
            // Fast path 3b: BitOnesIter (`for bit in mask.ones` -> TZCNT + BLSR zero-alloc loop!)
            CgTy::BitOnesIter => {
                let rem_slot = self.alloc_and_init_slot(&Val {
                    reg: iter_val.reg.clone(),
                    ty: CgTy::U64,
                });
                let cond_l = self.fresh_lbl("for_ones_c");
                let body_l = self.fresh_lbl("for_ones_b");
                let step_l = self.fresh_lbl("for_ones_s");
                let end_l = self.fresh_lbl("for_ones_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let rem = self.load_slot(&rem_slot);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp ne i64 {}, 0", rem.reg).unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {cmp}, label %{body_l}, label %{end_l}"
                )
                .unwrap();

                writeln!(self.body_ir, "{body_l}:").unwrap();
                let bit_idx = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {bit_idx} = call i64 @llvm.cttz.i64(i64 {}, i1 true)",
                    rem.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                let eval = Val {
                    reg: bit_idx,
                    ty: CgTy::U64,
                };
                let pre_locals = fctx.locals.clone();
                let saved_narrowed = fctx.narrowed_option_origins.clone();
                let mut saved_binds = Vec::new();
                self.bind_runtime_pattern(pattern, eval, fctx, &mut saved_binds);
                let drop_depth = fctx.drop_scopes.len();
                fctx.drop_scopes.push(Vec::new());
                fctx.loop_stack
                    .push((end_l.clone(), drop_depth, step_l.clone(), drop_depth));
                for s in body {
                    self.emit_stmt(s, fctx);
                }
                fctx.loop_stack.pop();
                let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
                Self::restore_pattern_bindings(fctx, saved_binds);
                Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
                if !fctx.terminated {
                    self.emit_drop_scope_vars(&iter_drops);
                    writeln!(self.body_ir, "  br label %{step_l}").unwrap();
                }
                fctx.terminated = false;

                writeln!(self.body_ir, "{step_l}:").unwrap();
                let rem2 = self.load_slot(&rem_slot);
                let m1 = self.fresh_tmp();
                let next_rem = self.fresh_tmp();
                writeln!(self.body_ir, "  {m1} = add i64 {}, -1", rem2.reg).unwrap();
                writeln!(self.body_ir, "  {next_rem} = and i64 {}, {m1}", rem2.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {next_rem}, ptr {}", rem_slot.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

                writeln!(self.body_ir, "{end_l}:").unwrap();
            }
            // Fast path 3: FixedArray[T, N]
            CgTy::FixedArray(elem_ty, n) => {
                let idx = self.alloc_and_init_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
                let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);

                let cond_l = self.fresh_lbl("for_fa_c");
                let body_l = self.fresh_lbl("for_fa_b");
                let step_l = self.fresh_lbl("for_fa_s");
                let end_l = self.fresh_lbl("for_fa_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let i = self.load_slot(&idx);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {n}", i.reg).unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {cmp}, label %{body_l}, label %{end_l}"
                )
                .unwrap();

                writeln!(self.body_ir, "{body_l}:").unwrap();
                let eptr = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {eptr} = getelementptr inbounds [{n} x {elem_slot_ll}], ptr {}, i64 0, i64 {}",
                    iter_val.reg, i.reg
                )
                .unwrap();
                let eval = self.load_slot(&LocalSlot {
                    ptr: eptr,
                    ty: *elem_ty,
                });
                let pre_locals = fctx.locals.clone();
                let saved_narrowed = fctx.narrowed_option_origins.clone();
                let mut saved_binds = Vec::new();
                self.bind_runtime_pattern(pattern, eval, fctx, &mut saved_binds);
                let drop_depth = fctx.drop_scopes.len();
                fctx.drop_scopes.push(Vec::new());
                fctx.loop_stack
                    .push((end_l.clone(), drop_depth, step_l.clone(), drop_depth));
                for s in body {
                    self.emit_stmt(s, fctx);
                }
                fctx.loop_stack.pop();
                let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
                Self::restore_pattern_bindings(fctx, saved_binds);
                Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
                if !fctx.terminated {
                    self.emit_drop_scope_vars(&iter_drops);
                    writeln!(self.body_ir, "  br label %{step_l}").unwrap();
                }
                fctx.terminated = false;

                writeln!(self.body_ir, "{step_l}:").unwrap();
                let i2 = self.load_slot(&idx);
                let ni = self.fresh_tmp();
                let step_flags = if self.opts.opt_level != OptLevel::O0 {
                    self.stats.nsw_nuw_ops += 1;
                    " nsw nuw"
                } else {
                    ""
                };
                writeln!(self.body_ir, "  {ni} = add{step_flags} i64 {}, 1", i2.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

                writeln!(self.body_ir, "{end_l}:").unwrap();
            }
            // Fast path 4: Str / String / Bytes -> byte loop yielding UInt8
            CgTy::DmStr | CgTy::DmString | CgTy::DmBytes => {
                let sv = self.string_to_str(&iter_val);
                let sz = self.opts.target.size_ty();
                let len = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {len} = call {sz} @dm_rt_str_len(ptr {})",
                    sv.reg
                )
                .unwrap();
                let len64 = self.from_size_val(len);
                let idx = self.alloc_and_init_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });

                let cond_l = self.fresh_lbl("for_str_c");
                let body_l = self.fresh_lbl("for_str_b");
                let step_l = self.fresh_lbl("for_str_s");
                let end_l = self.fresh_lbl("for_str_e");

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
                let isz = self.coerce_size(i);
                let bval = self.emit_str_checked_byte_at(&sv.reg, &isz.reg);
                let pre_locals = fctx.locals.clone();
                let saved_narrowed = fctx.narrowed_option_origins.clone();
                let mut saved_binds = Vec::new();
                self.bind_runtime_pattern(pattern, bval, fctx, &mut saved_binds);
                let drop_depth = fctx.drop_scopes.len();
                fctx.drop_scopes.push(Vec::new());
                fctx.loop_stack
                    .push((end_l.clone(), drop_depth, step_l.clone(), drop_depth));
                for s in body {
                    self.emit_stmt(s, fctx);
                }
                fctx.loop_stack.pop();
                let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
                Self::restore_pattern_bindings(fctx, saved_binds);
                Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
                if !fctx.terminated {
                    self.emit_drop_scope_vars(&iter_drops);
                    writeln!(self.body_ir, "  br label %{step_l}").unwrap();
                }
                fctx.terminated = false;

                writeln!(self.body_ir, "{step_l}:").unwrap();
                let i2 = self.load_slot(&idx);
                let ni = self.fresh_tmp();
                let step_flags = if self.opts.opt_level != OptLevel::O0 {
                    self.stats.nsw_nuw_ops += 1;
                    " nsw nuw"
                } else {
                    ""
                };
                writeln!(self.body_ir, "  {ni} = add{step_flags} i64 {}, 1", i2.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

                writeln!(self.body_ir, "{end_l}:").unwrap();
            }
            // Fast path 4b: Generational `Pool[T]` (`for (h, node) in pool`)
            CgTy::DmPool(elem_ty) => {
                let cur_idx = self.fresh_tmp();
                writeln!(self.entry_allocas, "  {cur_idx} = alloca i32").unwrap();
                writeln!(self.body_ir, "  store i32 0, ptr {cur_idx}").unwrap();
                let h_slot = self.alloc_agg(&CgTy::DmHandle(elem_ty.clone()));

                let cond_l = self.fresh_lbl("for_pool_c");
                let body_l = self.fresh_lbl("for_pool_b");
                let end_l = self.fresh_lbl("for_pool_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let ep = self.fresh_tmp();
                let live = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {ep} = call ptr @dm_rt_pool_next_live(ptr {}, ptr {cur_idx}, ptr {})",
                    iter_val.reg, h_slot.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {live} = icmp ne ptr {ep}, null").unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {live}, label %{body_l}, label %{end_l}"
                )
                .unwrap();

                writeln!(self.body_ir, "{body_l}:").unwrap();
                let elem_val = self.load_slot(&LocalSlot {
                    ptr: ep,
                    ty: (*elem_ty).clone(),
                });
                let pre_locals = fctx.locals.clone();
                let saved_narrowed = fctx.narrowed_option_origins.clone();
                let mut saved_binds = Vec::new();
                if let Pattern::Tuple(subpats) = pattern {
                    if let Some(p0) = subpats.first() {
                        self.bind_runtime_pattern(p0, h_slot.clone(), fctx, &mut saved_binds);
                    }
                    if let Some(p1) = subpats.get(1) {
                        self.bind_runtime_pattern(p1, elem_val, fctx, &mut saved_binds);
                    }
                } else {
                    let tup_ty = CgTy::Tuple(vec![CgTy::DmHandle(elem_ty.clone()), (*elem_ty).clone()]);
                    let tup = self.alloc_agg(&tup_ty);
                    let tup_ll = tup_ty.llvm_name(self.opts.target);
                    let g0 = self.fresh_tmp();
                    let g1 = self.fresh_tmp();
                    writeln!(self.body_ir, "  {g0} = getelementptr inbounds {tup_ll}, ptr {}, i32 0, i32 0", tup.reg).unwrap();
                    self.store_into_ptr(&g0, &h_slot);
                    writeln!(self.body_ir, "  {g1} = getelementptr inbounds {tup_ll}, ptr {}, i32 0, i32 1", tup.reg).unwrap();
                    self.store_into_ptr(&g1, &elem_val);
                    self.bind_runtime_pattern(pattern, tup, fctx, &mut saved_binds);
                }
                let drop_depth = fctx.drop_scopes.len();
                fctx.drop_scopes.push(Vec::new());
                fctx.loop_stack
                    .push((end_l.clone(), drop_depth, cond_l.clone(), drop_depth));
                for s in body {
                    self.emit_stmt(s, fctx);
                }
                fctx.loop_stack.pop();
                let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
                Self::restore_pattern_bindings(fctx, saved_binds);
                Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
                if !fctx.terminated {
                    self.emit_drop_scope_vars(&iter_drops);
                    writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                }
                fctx.terminated = false;

                writeln!(self.body_ir, "{end_l}:").unwrap();
            }
            // Fast path 5: Struct implementing `next!`, `.iter` -> `next!`, or `each` (Enumerable!)
            CgTy::Struct(sname) => {
                // 5a: Direct `next! -> Option[T]`
                if let Some(next_meta) = self
                    .method_metas
                    .get(&(sname.clone(), "next!".to_string()))
                    .cloned()
                    .or_else(|| self.ensure_generic_method(&sname, "next!"))
                {
                    if let CgTy::Option(inner_ty) = next_meta.ret.clone() {
                        self.emit_for_next_loop(&iter_val.reg, &next_meta, &inner_ty, pattern, body, fctx);
                    }
                } else if let Some((emod, edecl, esubst)) = self.find_block_method(&sname, "each") {
                    // 5b: `Enumerable#each` via zero-GC inline yield expansion!
                    let synth_blk = Self::pattern_and_body_to_block(pattern, body);
                    let _ = self.emit_inline_yield_call(
                        &edecl,
                        Some((iter_val.reg.clone(), CgTy::Struct(sname))),
                        &[],
                        &[],
                        Some(&synth_blk),
                        &esubst,
                        &emod,
                        fctx,
                    );
                } else if let Some(iter_meta) = self
                    .method_metas
                    .get(&(sname.clone(), "iter".to_string()))
                    .cloned()
                    .or_else(|| self.ensure_generic_method(&sname, "iter"))
                {
                    // 5c: `.iter` returning an Iterator struct with `next! -> Option[T]`
                    let it_val = self.emit_direct_call_with_vals(
                        &iter_meta,
                        Some(&iter_val.reg),
                        Vec::new(),
                        fctx,
                    );
                    if let CgTy::Struct(it_sname) = it_val.ty.clone() {
                        if let Some(next_meta) = self
                            .method_metas
                            .get(&(it_sname.clone(), "next!".to_string()))
                            .cloned()
                            .or_else(|| self.ensure_generic_method(&it_sname, "next!"))
                        {
                            if let CgTy::Option(inner_ty) = next_meta.ret.clone() {
                                self.emit_for_next_loop(
                                    &it_val.reg,
                                    &next_meta,
                                    &inner_ty,
                                    pattern,
                                    body,
                                    fctx,
                                );
                            }
                        }
                        if self.is_droppable(&it_val.ty) {
                            self.emit_drop_call(&it_val.reg, &it_val.ty);
                        }
                    }
                }
            }
            _ => {}
        }

        if drop_temp_iter {
            self.emit_drop_call(&iter_val.reg, &iter_val.ty);
        }
    }

    pub(crate) fn emit_for_next_loop(
        &mut self,
        iter_ptr: &str,
        next_meta: &FnMeta,
        elem_ty: &CgTy,
        pattern: &Pattern,
        body: &[Stmt],
        fctx: &mut FnEmitCtx,
    ) {
        let cond_l = self.fresh_lbl("for_it_c");
        let body_l = self.fresh_lbl("for_it_b");
        let end_l = self.fresh_lbl("for_it_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let opt_val = self.emit_direct_call_with_vals(next_meta, Some(iter_ptr), Vec::new(), fctx);
        let has_val = self.emit_option_is_some(&opt_val);
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{body_l}, label %{end_l}",
            has_val.reg
        )
        .unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let eval = self.emit_option_payload(&opt_val, elem_ty);
        let pre_locals = fctx.locals.clone();
        let saved_narrowed = fctx.narrowed_option_origins.clone();
        let mut saved_binds = Vec::new();
        self.bind_runtime_pattern(pattern, eval, fctx, &mut saved_binds);
        let drop_depth = fctx.drop_scopes.len();
        fctx.drop_scopes.push(Vec::new());
        fctx.loop_stack
            .push((end_l.clone(), drop_depth, cond_l.clone(), drop_depth));
        for s in body {
            self.emit_stmt(s, fctx);
        }
        fctx.loop_stack.pop();
        let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
        Self::restore_pattern_bindings(fctx, saved_binds);
        Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
        if !fctx.terminated {
            self.emit_drop_scope_vars(&iter_drops);
            writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{end_l}:").unwrap();
    }

    pub(crate) fn pattern_and_body_to_block(pattern: &Pattern, body: &[Stmt]) -> Block {
        let params = match pattern {
            Pattern::Ident(n) => vec![n.clone()],
            Pattern::Wildcard => vec!["_".to_string()],
            Pattern::Tuple(pats) => pats
                .iter()
                .map(|p| match p {
                    Pattern::Ident(n) => n.clone(),
                    _ => "_".to_string(),
                })
                .collect(),
            _ => vec!["_".to_string()],
        };
        Block {
            params,
            body: body.to_vec(),
            span: Span::default(),
        }
    }

    pub(crate) fn emit_sequential_while(
        &mut self,
        cond: &Expr,
        contracts: &[ContractClause],
        body: &[Stmt],
        vectorize: bool,
        fctx: &mut FnEmitCtx,
    ) {
        if self.opts.opt_level.llvm_numeric() >= 2
            && !fctx.in_trusted_block
            && !fctx.in_versioned_loop
            && !(self.opts.runtime_contracts && !contracts.is_empty())
            && self.try_emit_versioned_while(cond, contracts, body, vectorize, fctx)
        {
            return;
        }
        self.emit_sequential_while_raw(cond, contracts, body, vectorize, fctx);
    }

    pub(crate) fn emit_sequential_while_raw(
        &mut self,
        cond: &Expr,
        contracts: &[ContractClause],
        body: &[Stmt],
        vectorize: bool,
        fctx: &mut FnEmitCtx,
    ) {
        let cond_lbl = self.fresh_lbl("while_cond");
        let body_lbl = self.fresh_lbl("while_body");
        let end_lbl = self.fresh_lbl("while_end");
        let loop_md = if vectorize {
            self.alloc_loop_vectorize_md()
        } else {
            String::new()
        };
        writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
        writeln!(self.body_ir, "{cond_lbl}:").unwrap();
        // Emit proven loop `invariant` assumptions in the loop header for verified functions!
        if !self.opts.runtime_contracts
            && fctx.is_verified
            && !fctx.in_trusted_block
            && self.opts.opt_level.llvm_numeric() >= 2
            && !contracts.is_empty()
        {
            let allowed_types: HashMap<String, AssumeBaseTy> = fctx
                .locals
                .iter()
                .map(|(k, s)| (k.clone(), Self::cgty_to_assume_base_ty(&s.ty)))
                .collect();
            let const_names: HashSet<String> = self.consts.keys().cloned().collect();
            for c in contracts {
                if matches!(c.kind, ContractKind::Invariant) {
                    for part in split_conjunctions(&c.expr) {
                        if is_safe_assume_expr(
                            part,
                            &allowed_types,
                            &self.analysis.struct_field_types,
                            &const_names,
                            &self.analysis.spec_fns,
                        ) {
                            let iv = self.emit_expr(part, fctx);
                            self.emit_assume_i1(&iv);
                        }
                    }
                }
            }
        }
        let cv = self.emit_expr(cond, fctx);
        let ci1 = self.coerce_to_i1(&cv);
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{body_lbl}, label %{end_lbl}",
            ci1.reg
        )
        .unwrap();
        writeln!(self.body_ir, "{body_lbl}:").unwrap();
        let pre_locals = fctx.locals.clone();
        let saved_narrowed = fctx.narrowed_option_origins.clone();
        let saved_verified_in_bounds = fctx.verified_in_bounds.clone();
        // Item #10: In a verified function with `allow_verified_opts`, if `while i < arr.len`
        // has a verified `invariant` proving `0 <= i` (or `i` is unsigned), `arr` is not mutated
        // in the loop, and `i` is only incremented as the last statement of `body`, elide the
        // redundant bounds check on `arr[i]` inside the loop body!
        if fctx.allow_verified_opts && !fctx.in_trusted_block {
            if let ExprKind::Binary {
                op: BinOp::Lt,
                left,
                right,
            } = &cond.kind
            {
                if let (ExprKind::Ident(iv), Some(arr)) =
                    (&left.kind, Self::match_arr_len_ident(right))
                {
                    let iv_nonneg = fctx
                        .locals
                        .get(iv)
                        .is_some_and(|s| s.ty.is_unsigned())
                        || contracts.iter().any(|c| {
                            matches!(c.kind, ContractKind::Invariant)
                                && split_conjunctions(&c.expr).into_iter().any(|part| {
                                    matches!(
                                        &part.kind,
                                        ExprKind::Binary { op: BinOp::Ge, left: l, right: r }
                                            if matches!(&l.kind, ExprKind::Ident(n) if n == iv)
                                                && self.eval_const_i64(r).is_some_and(|k| k >= 0)
                                    ) || matches!(
                                        &part.kind,
                                        ExprKind::Binary { op: BinOp::Le, left: l, right: r }
                                            if matches!(&r.kind, ExprKind::Ident(n) if n == iv)
                                                && self.eval_const_i64(l).is_some_and(|k| k >= 0)
                                    )
                                })
                        });
                    if iv_nonneg
                        && fctx
                            .locals
                            .get(arr)
                            .is_some_and(|s| matches!(s.ty, CgTy::DmArray(_)))
                        && !body.is_empty()
                        && Self::loop_body_preserves_verified_bounds(body, iv, arr)
                    {
                        fctx.verified_in_bounds
                            .insert((arr.to_string(), iv.clone()));
                    }
                }
            }
        }
        let while_narrow_saved =
            self.push_option_narrowings(&Self::extract_narrowings_when_true(cond), fctx);
        let drop_depth = fctx.drop_scopes.len();
        fctx.drop_scopes.push(Vec::new());
        fctx.loop_stack
            .push((end_lbl.clone(), drop_depth, cond_lbl.clone(), drop_depth));
        for s in body {
            self.emit_stmt(s, fctx);
        }
        fctx.loop_stack.pop();
        let loop_drops = fctx.drop_scopes.pop().unwrap_or_default();
        Self::pop_option_narrowings(while_narrow_saved, fctx);
        fctx.verified_in_bounds = saved_verified_in_bounds;
        Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
        if !fctx.terminated {
            self.emit_drop_scope_vars(&loop_drops);
            writeln!(self.body_ir, "  br label %{cond_lbl}{loop_md}").unwrap();
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{end_lbl}:").unwrap();
    }

    /// Returns true if `body` does not mutate `iv` anywhere except possibly in its final
    /// statement (e.g. `i += 1`) and does not reassign or shrink `arr`.
    pub(crate) fn loop_body_preserves_verified_bounds(body: &[Stmt], iv: &str, arr: &str) -> bool {
        fn stmt_mutates_var(s: &Stmt, var: &str) -> bool {
            match &s.kind {
                StmtKind::TypedLet { name, .. } => name == var,
                StmtKind::Assign { target, .. } => match target {
                    AssignTarget::Expr(e) => match &e.kind {
                        ExprKind::Ident(n) => n == var,
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            expr: inner,
                        } => matches!(&inner.kind, ExprKind::Ident(n) if n == var),
                        _ => false,
                    },
                    AssignTarget::Tuple(ns) => ns.iter().any(|n| n == var),
                    AssignTarget::Multi(es) => es
                        .iter()
                        .any(|e| matches!(&e.kind, ExprKind::Ident(n) if n == var)),
                    AssignTarget::StructFields(fs) => fs.iter().any(|(_, b)| b == var),
                },
                StmtKind::While { body, .. }
                | StmtKind::For { body, .. }
                | StmtKind::Defer(body) => body.iter().any(|st| stmt_mutates_var(st, var)),
                StmtKind::Expr(e) => match &e.kind {
                    ExprKind::If {
                        then_branch,
                        elsifs,
                        else_branch,
                        ..
                    } => {
                        then_branch.iter().any(|st| stmt_mutates_var(st, var))
                            || elsifs
                                .iter()
                                .any(|(_, b)| b.iter().any(|st| stmt_mutates_var(st, var)))
                            || else_branch
                                .as_ref()
                                .is_some_and(|eb| eb.iter().any(|st| stmt_mutates_var(st, var)))
                    }
                    _ => false,
                },
                _ => false,
            }
        }
        fn stmt_may_change_arr_len(s: &Stmt, arr: &str) -> bool {
            if stmt_mutates_var(s, arr) {
                return true;
            }
            fn expr_changes_len(e: &Expr, arr: &str) -> bool {
                match &e.kind {
                    ExprKind::Call { callee, args, .. } => {
                        if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                            if matches!(&base.kind, ExprKind::Ident(n) if n == arr)
                                && field.ends_with('!')
                            {
                                return true;
                            }
                        }
                        // Passing `arr` as a bare argument to a mutating call
                        if args
                            .iter()
                            .any(|a| matches!(&a.value.kind, ExprKind::Ident(n) if n == arr))
                        {
                            return true;
                        }
                        expr_changes_len(callee, arr)
                            || args.iter().any(|a| expr_changes_len(&a.value, arr))
                    }
                    ExprKind::Binary { left, right, .. } => {
                        expr_changes_len(left, arr) || expr_changes_len(right, arr)
                    }
                    ExprKind::Unary { expr, .. } => expr_changes_len(expr, arr),
                    ExprKind::If {
                        then_branch,
                        elsifs,
                        else_branch,
                        ..
                    } => {
                        then_branch.iter().any(|st| stmt_may_change_arr_len(st, arr))
                            || elsifs
                                .iter()
                                .any(|(_, b)| b.iter().any(|st| stmt_may_change_arr_len(st, arr)))
                            || else_branch.as_ref().is_some_and(|eb| {
                                eb.iter().any(|st| stmt_may_change_arr_len(st, arr))
                            })
                    }
                    _ => false,
                }
            }
            match &s.kind {
                StmtKind::Expr(e)
                | StmtKind::TypedLet { value: e, .. }
                | StmtKind::Assign { value: e, .. } => expr_changes_len(e, arr),
                StmtKind::While { body, .. }
                | StmtKind::For { body, .. }
                | StmtKind::Defer(body) => body.iter().any(|st| stmt_may_change_arr_len(st, arr)),
                _ => false,
            }
        }
        let non_last = &body[..body.len().saturating_sub(1)];
        if non_last.iter().any(|s| stmt_mutates_var(s, iv)) {
            return false;
        }
        if body.iter().any(|s| stmt_may_change_arr_len(s, arr)) {
            return false;
        }
        true
    }

}
