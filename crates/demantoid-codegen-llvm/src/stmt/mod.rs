pub(crate) mod control;
pub(crate) mod loop_opt;
pub(crate) mod loops;
pub(crate) mod match_switch;

use std::fmt::Write as _;

use demantoid_ast::*;
use demantoid_opt::OptLevel;

use crate::*;

impl LlvmCodegen {
    // ==================== Statements ====================

    pub(crate) fn emit_stmt(&mut self, stmt: &Stmt, fctx: &mut FnEmitCtx) {
        if fctx.terminated {
            return;
        }
        match &stmt.kind {
            StmtKind::Expr(e) => {
                let _ = self.emit_expr(e, fctx);
            }
            StmtKind::TypedLet { name, ty, value } => {
                let target_ty = self.lower_type(ty, &fctx.subst);
                if let Some(slot) = self
                    .try_emit_stack_promoted_array(name, value, Some(&target_ty), fctx)
                    .or_else(|| {
                        self.try_emit_pre_reserved_container(name, value, Some(&target_ty), fctx)
                    })
                {
                    fctx.locals.insert(name.clone(), slot);
                    return;
                }
                let fresh = self.expr_produces_fresh_owned(value, fctx);
                let is_local_ident =
                    matches!(&value.kind, ExprKind::Ident(n) if fctx.locals.contains_key(n));
                let prev_exp = fctx.expected_ty.replace(target_ty.clone());
                let mut val = self.emit_expr(value, fctx);
                fctx.expected_ty = prev_exp;
                let mut owned = fresh;
                if self.is_droppable(&val.ty)
                    && !self.contains_custom_drop(&val.ty)
                    && (!fresh || is_local_ident)
                {
                    val = self.clone_val(&val);
                    owned = true;
                } else if fresh && self.is_droppable(&target_ty) {
                    self.mark_expr_escaped(value, fctx);
                }
                if !owned && val.ty != target_ty && self.is_droppable(&target_ty) {
                    owned = true;
                }
                let coerced = self.coerce_val(val, &target_ty);
                let slot = if matches!(coerced.ty, CgTy::DmArray(_))
                    && Self::is_fresh_array_ctor(value)
                    && coerced.reg.starts_with('%')
                {
                    LocalSlot {
                        ptr: coerced.reg.clone(),
                        ty: coerced.ty.clone(),
                    }
                } else {
                    self.alloc_and_init_slot(&coerced)
                };
                if owned {
                    self.register_owned_local(name, &slot, fctx);
                }
                fctx.locals.insert(name.clone(), slot);
            }
            StmtKind::Assign { target, op, value } => {
                // Lazy `??=` (CoalesceAssign): ONLY evaluate RHS when target Option[T] is None (tag == 0)!
                if *op == AssignOp::CoalesceAssign {
                    if let AssignTarget::Expr(lhs) = target {
                        if let Some((lptr, lty)) = self.emit_lvalue_ptr_for_option_assign(lhs, fctx) {
                            if let CgTy::Option(inner_ty) = lty.clone() {
                                let cur_opt = self.load_slot(&LocalSlot {
                                    ptr: lptr.clone(),
                                    ty: lty.clone(),
                                });
                                let is_none_v = self.emit_option_is_none(&cur_opt);
                                let set_lbl = self.fresh_lbl("ca_set");
                                let done_lbl = self.fresh_lbl("ca_done");
                                writeln!(
                                    self.body_ir,
                                    "  br i1 {}, label %{set_lbl}, label %{done_lbl}",
                                    is_none_v.reg
                                )
                                .unwrap();
                                writeln!(self.body_ir, "{set_lbl}:").unwrap();
                                let prev_exp = fctx.expected_ty.replace(lty.clone());
                                let rhs = self.emit_expr(value, fctx);
                                fctx.expected_ty = prev_exp;
                                if !fctx.terminated {
                                    if self.is_droppable(&inner_ty) {
                                        self.mark_expr_escaped(value, fctx);
                                    }
                                    let wrapped = if matches!(rhs.ty, CgTy::Option(_)) {
                                        self.coerce_val(rhs, &lty)
                                    } else {
                                        let ci = self.coerce_val(rhs, &inner_ty);
                                        self.make_some(ci)
                                    };
                                    self.store_into_ptr(&lptr, &wrapped);
                                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                                }
                                fctx.terminated = false;
                                writeln!(self.body_ir, "{done_lbl}:").unwrap();
                                return;
                            }
                        }
                    }
                }
                if *op == AssignOp::Assign {
                    if let AssignTarget::Expr(lhs) = target {
                        let lhs_ident = match &lhs.kind {
                            ExprKind::Ident(name) => Some(name.as_str()),
                            ExprKind::Unary {
                                op: UnaryOp::Mut,
                                expr: inner,
                            } => match &inner.kind {
                                ExprKind::Ident(name) => Some(name.as_str()),
                                _ => None,
                            },
                            _ => None,
                        };
                        if let Some(name) = lhs_ident {
                            if !fctx.locals.contains_key(name)
                                && !self.statics.contains_key(name)
                            {
                                if let Some(slot) = self
                                    .try_emit_stack_promoted_array(name, value, None, fctx)
                                    .or_else(|| {
                                        self.try_emit_pre_reserved_container(
                                            name, value, None, fctx,
                                        )
                                    })
                                {
                                    fctx.locals.insert(name.to_string(), slot);
                                    return;
                                }
                            }
                        }
                    }
                }
                let fresh = self.expr_produces_fresh_owned(value, fctx);
                let assign_exp = match target {
                    AssignTarget::Expr(lhs) if *op == AssignOp::Assign => {
                        let ident_name = match &lhs.kind {
                            ExprKind::Ident(name) => Some(name),
                            ExprKind::Unary {
                                op: UnaryOp::Mut,
                                expr: inner,
                            } => match &inner.kind {
                                ExprKind::Ident(name) => Some(name),
                                _ => None,
                            },
                            _ => None,
                        };
                        ident_name.and_then(|name| {
                            fctx.narrowed_option_origins
                                .get(name)
                                .or_else(|| fctx.locals.get(name))
                                .map(|s| s.ty.clone())
                                .or_else(|| self.statics.get(name).map(|(_, ty, _)| ty.clone()))
                        })
                    }
                    _ => None,
                };
                let prev_exp = fctx.expected_ty.take();
                fctx.expected_ty = assign_exp;
                let rhs = if *op == AssignOp::Assign
                    && self.opts.opt_level != OptLevel::O0
                    && self.analysis.non_wrapping_inc_spans.contains(&stmt.span)
                {
                    if let ExprKind::Binary {
                        op: BinOp::Add,
                        left,
                        right,
                    } = &value.kind
                    {
                        let lv = self.emit_expr(left, fctx);
                        let rv = self.emit_expr(right, fctx);
                        let target_ty = fctx.expected_ty.clone();
                        if lv.ty.is_int()
                            && rv.ty.is_int()
                            && target_ty.as_ref().is_none_or(|t| *t == lv.ty)
                            && Self::common_int_ty(BinOp::Add, &lv.ty, &rv.ty) == lv.ty
                        {
                            let (nsw, nuw) = if lv.ty.is_unsigned() {
                                (false, true)
                            } else {
                                (true, false)
                            };
                            self.stats.nsw_nuw_ops += 1;
                            self.emit_binop_with_flags(BinOp::Add, lv, rv, nsw, nuw)
                        } else {
                            self.emit_binop(BinOp::Add, lv, rv)
                        }
                    } else {
                        self.emit_expr(value, fctx)
                    }
                } else {
                    self.emit_expr(value, fctx)
                };
                fctx.expected_ty = prev_exp;
                match target {
                    AssignTarget::Tuple(names) => {
                        if fresh && self.is_droppable(&rhs.ty) {
                            self.mark_expr_escaped(value, fctx);
                        }
                        if let CgTy::Tuple(elems) = rhs.ty.clone() {
                            let lt = rhs.ty.llvm_name(self.opts.target);
                            // Extract all RHS values first before writing any LHS target (parallel swap!)
                            let mut extracted: Vec<(String, Val)> = Vec::new();
                            for (i, n) in names.iter().enumerate() {
                                if let Some(ety) = elems.get(i) {
                                    let gep = self.fresh_tmp();
                                    writeln!(
                                        self.body_ir,
                                        "  {gep} = getelementptr inbounds {lt}, ptr {}, i32 0, i32 {i}",
                                        rhs.reg
                                    )
                                    .unwrap();
                                    if n == "_" {
                                        if fresh && self.is_droppable(ety) {
                                            self.emit_drop_call(&gep, ety);
                                        }
                                        continue;
                                    }
                                    let ev = if ety.is_aggregate() {
                                        let tmp = self.alloc_agg(ety);
                                        self.emit_memcpy(&tmp.reg, &gep, ety);
                                        tmp
                                    } else {
                                        let t = self.fresh_tmp();
                                        let elt = ety.llvm_name(self.opts.target);
                                        writeln!(self.body_ir, "  {t} = load {elt}, ptr {gep}").unwrap();
                                        Val { reg: t, ty: ety.clone() }
                                    };
                                    extracted.push((n.clone(), ev));
                                }
                            }
                            for (n, ev) in extracted {
                                self.assign_val_to_ident(&n, ev, fresh, fctx);
                            }
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        if fresh && self.is_droppable(&rhs.ty) {
                            self.mark_expr_escaped(value, fctx);
                        }
                        if let CgTy::Tuple(elems) = rhs.ty.clone() {
                            let lt = rhs.ty.llvm_name(self.opts.target);
                            let mut extracted: Vec<(&Expr, Val)> = Vec::new();
                            for (i, texpr) in targets.iter().enumerate() {
                                if let Some(ety) = elems.get(i) {
                                    let gep = self.fresh_tmp();
                                    writeln!(
                                        self.body_ir,
                                        "  {gep} = getelementptr inbounds {lt}, ptr {}, i32 0, i32 {i}",
                                        rhs.reg
                                    )
                                    .unwrap();
                                    if matches!(&texpr.kind, ExprKind::Ident(n) if n == "_") {
                                        if fresh && self.is_droppable(ety) {
                                            self.emit_drop_call(&gep, ety);
                                        }
                                        continue;
                                    }
                                    let ev = if ety.is_aggregate() {
                                        let tmp = self.alloc_agg(ety);
                                        self.emit_memcpy(&tmp.reg, &gep, ety);
                                        tmp
                                    } else {
                                        let t = self.fresh_tmp();
                                        let elt = ety.llvm_name(self.opts.target);
                                        writeln!(self.body_ir, "  {t} = load {elt}, ptr {gep}").unwrap();
                                        Val { reg: t, ty: ety.clone() }
                                    };
                                    extracted.push((texpr, ev));
                                }
                            }
                            for (texpr, ev) in extracted {
                                if let ExprKind::Ident(n) = &texpr.kind {
                                    self.assign_val_to_ident(n, ev, fresh, fctx);
                                } else if let Some((lptr, lty)) = self.emit_lvalue_ptr(texpr, fctx) {
                                    let c = self.coerce_val(ev, &lty);
                                    self.store_into_ptr(&lptr, &c);
                                }
                            }
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        let is_borrowed_lvalue = matches!(
                            value.kind,
                            ExprKind::Ident(_)
                                | ExprKind::FieldRef(_)
                                | ExprKind::FieldAccess { .. }
                                | ExprKind::Index { .. }
                        );
                        if !is_borrowed_lvalue && fresh && self.is_droppable(&rhs.ty) {
                            self.mark_expr_escaped(value, fctx);
                        }
                        if let CgTy::Struct(sname) = rhs.ty.clone() {
                            if let Some(layout) = self.structs.get(&sname).cloned() {
                                for (fname, local_name) in fields {
                                    if local_name == "_" {
                                        continue;
                                    }
                                    if let Some((idx, (_, fty))) = layout
                                        .fields
                                        .iter()
                                        .enumerate()
                                        .find(|(_, (n, _))| n == fname)
                                    {
                                        let lidx = layout.llvm_field_idx(idx);
                                        let gep = self.fresh_tmp();
                                        writeln!(
                                            self.body_ir,
                                            "  {gep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {lidx}",
                                            rhs.reg
                                        )
                                        .unwrap();
                                        let (fval, owns_field) =
                                            if matches!(fty, CgTy::DmString) && is_borrowed_lvalue {
                                                let cloned = self.alloc_agg(&CgTy::DmString);
                                                self.emit_string_clone(&cloned.reg, &gep);
                                                (cloned, true)
                                            } else {
                                                let v = self.load_slot(&LocalSlot {
                                                    ptr: gep,
                                                    ty: fty.clone(),
                                                });
                                                (v, !is_borrowed_lvalue && fresh)
                                            };
                                        self.assign_val_to_ident(
                                            local_name,
                                            fval,
                                            owns_field,
                                            fctx,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    AssignTarget::Expr(lhs) => {
                        let eff_lhs = match &lhs.kind {
                            ExprKind::Unary {
                                op: UnaryOp::Mut,
                                expr: inner,
                            } if *op == AssignOp::Assign && matches!(inner.kind, ExprKind::Ident(_)) => {
                                inner.as_ref()
                            }
                            _ => lhs,
                        };
                        match (&eff_lhs.kind, op) {
                            (ExprKind::Ident(name), AssignOp::Assign) => {
                                if name == "_" {
                                    // Wildcard discard `_ = expr`: NEVER bind `_` into `fctx.locals`
                                    // so multiple `_ = ...` of different types never alias the same stack slot!
                                    if !matches!(rhs.ty, CgTy::Void) && self.is_droppable(&rhs.ty) {
                                        let is_explicit_take = matches!(
                                            value.kind,
                                            ExprKind::Unary {
                                                op: UnaryOp::Take,
                                                ..
                                            }
                                        );
                                        let is_fresh_temp = self.expr_produces_fresh_owned(value, fctx)
                                            && !matches!(&value.kind, ExprKind::Ident(n) if n != "None");
                                        if is_explicit_take || is_fresh_temp {
                                            self.mark_expr_escaped(value, fctx);
                                            let slot = self.store_to_slot(&rhs);
                                            self.emit_drop_call(&slot.ptr, &slot.ty);
                                        }
                                    }
                                } else if matches!(rhs.ty, CgTy::Void) {
                                    // Void expression assigned (e.g., `_ = try fn_returning_unit`) — nothing to store
                                } else {
                                    // If `name` was narrowed from Option[T] to T and RHS is Option[T] (e.g. `x = None`),
                                    // restore the original Option slot so the full `{ i8, T }` is overwritten!
                                    if matches!(rhs.ty, CgTy::Option(_)) {
                                        if let Some(orig) = fctx.narrowed_option_origins.remove(name)
                                        {
                                            fctx.locals.insert(name.clone(), orig);
                                        }
                                    }
                                    let is_local_ident = matches!(&value.kind, ExprKind::Ident(n) if fctx.locals.contains_key(n));
                                    if let Some(existing) = fctx.locals.get(name).cloned() {
                                        if existing.ptr == rhs.reg && existing.ty == rhs.ty {
                                            // Self-assignment `x = x` is a no-op
                                        } else {
                                            let mut owned = fresh;
                                            let mut rhs_val = rhs;
                                            if self.is_droppable(&rhs_val.ty)
                                                && !self.contains_custom_drop(&rhs_val.ty)
                                                && (!fresh || is_local_ident)
                                            {
                                                rhs_val = self.clone_val(&rhs_val);
                                                owned = true;
                                            } else if fresh && self.is_droppable(&existing.ty) {
                                                self.mark_expr_escaped(value, fctx);
                                            }
                                            if !owned
                                                && rhs_val.ty != existing.ty
                                                && self.is_droppable(&existing.ty)
                                            {
                                                owned = true;
                                            }
                                            let c = self.coerce_val(rhs_val, &existing.ty);
                                            // Copy into temp if needed before dropping old value (handles `s = s + "a"`)
                                            let is_locked_borrowed = fctx
                                                .lock_guards
                                                .iter()
                                                .any(|(_, _, bp)| bp.as_deref() == Some(name.as_str()));
                                            let existing_dv = self.find_drop_var(name, fctx);
                                            if is_locked_borrowed {
                                                if c.reg != existing.ptr && self.is_droppable(&existing.ty) {
                                                    self.emit_drop_call(&existing.ptr, &existing.ty);
                                                }
                                                self.store_into_ptr(&existing.ptr, &c);
                                            } else {
                                                if let Some(ref dv) = existing_dv {
                                                    if c.reg != dv.ptr {
                                                        self.emit_drop_var_if_live(dv);
                                                    }
                                                }
                                                self.store_into_ptr(&existing.ptr, &c);
                                                if let Some(ref dv) = existing_dv {
                                                    if owned {
                                                        writeln!(
                                                            self.body_ir,
                                                            "  store i1 true, ptr {}",
                                                            dv.flag_ptr
                                                        )
                                                        .unwrap();
                                                    }
                                                } else if owned {
                                                    self.register_owned_local_in_fn_scope(
                                                        name, &existing, fctx,
                                                    );
                                                }
                                            }
                                        }
                                    } else if let Some((sym, sty, _)) = self.statics.get(name).cloned() {
                                        let mut rhs_val = rhs;
                                        if self.is_droppable(&rhs_val.ty)
                                            && !self.contains_custom_drop(&rhs_val.ty)
                                            && (!fresh || is_local_ident)
                                        {
                                            rhs_val = self.clone_val(&rhs_val);
                                        } else if fresh && self.is_droppable(&sty) {
                                            self.mark_expr_escaped(value, fctx);
                                        }
                                        let c = self.coerce_val(rhs_val, &sty);
                                        self.store_into_ptr(&format!("@{sym}"), &c);
                                    } else {
                                        let mut owned = fresh;
                                        let mut rhs_val = rhs;
                                        if self.is_droppable(&rhs_val.ty)
                                            && !self.contains_custom_drop(&rhs_val.ty)
                                            && (!fresh || is_local_ident)
                                        {
                                            rhs_val = self.clone_val(&rhs_val);
                                            owned = true;
                                        } else if fresh && self.is_droppable(&rhs_val.ty) {
                                            self.mark_expr_escaped(value, fctx);
                                        }
                                        let slot = if matches!(rhs_val.ty, CgTy::DmArray(_))
                                            && Self::is_fresh_array_ctor(value)
                                            && rhs_val.reg.starts_with('%')
                                        {
                                            LocalSlot {
                                                ptr: rhs_val.reg.clone(),
                                                ty: rhs_val.ty.clone(),
                                            }
                                        } else {
                                            self.alloc_and_init_slot(&rhs_val)
                                        };
                                        if owned {
                                            self.register_owned_local(name, &slot, fctx);
                                        }
                                        fctx.locals.insert(name.clone(), slot);
                                    }
                                }
                            }
                            _ => {
                                if let Some((lptr, lty)) = self.emit_lvalue_ptr(lhs, fctx) {
                                    let new_val = if *op == AssignOp::Assign {
                                        self.coerce_val(rhs, &lty)
                                    } else {
                                        let cur = self.load_slot(&LocalSlot {
                                            ptr: lptr.clone(),
                                            ty: lty.clone(),
                                        });
                                        let bin = match op {
                                            AssignOp::AddAssign => BinOp::Add,
                                            AssignOp::SubAssign => BinOp::Sub,
                                            AssignOp::MulAssign => BinOp::Mul,
                                            AssignOp::DivAssign => BinOp::Div,
                                            AssignOp::CoalesceAssign => BinOp::Coalesce,
                                            AssignOp::Assign => unreachable!(),
                                        };
                                        if *op == AssignOp::AddAssign
                                            && self.opts.opt_level != OptLevel::O0
                                            && self.analysis.non_wrapping_inc_spans.contains(&stmt.span)
                                            && lty.is_int()
                                            && rhs.ty.is_int()
                                            && Self::common_int_ty(BinOp::Add, &lty, &rhs.ty) == lty
                                        {
                                            let (nsw, nuw) = if lty.is_unsigned() {
                                                (false, true)
                                            } else {
                                                (true, false)
                                            };
                                            self.stats.nsw_nuw_ops += 1;
                                            self.emit_binop_with_flags(bin, cur, rhs, nsw, nuw)
                                        } else if let CgTy::Struct(sname)
                                            | CgTy::Enum(sname)
                                            | CgTy::PayloadEnum(sname) = &lty
                                        {
                                            let mname = match bin {
                                                BinOp::Add => "add",
                                                BinOp::Sub => "sub",
                                                BinOp::Mul => "mul",
                                                BinOp::Div => "div",
                                                _ => "",
                                            };
                                            if !mname.is_empty() {
                                                if let Some(meta) = self
                                                    .method_metas
                                                    .get(&(sname.clone(), mname.to_string()))
                                                    .cloned()
                                                    .or_else(|| {
                                                        self.ensure_generic_method(sname, mname)
                                                    })
                                                {
                                                    let sp = self.self_ptr_for_val(&cur);
                                                    self.emit_direct_call_with_vals(
                                                        &meta,
                                                        Some(&sp),
                                                        vec![rhs],
                                                        fctx,
                                                    )
                                                } else {
                                                    self.emit_binop(bin, cur, rhs)
                                                }
                                            } else {
                                                self.emit_binop(bin, cur, rhs)
                                            }
                                        } else {
                                            if *op == AssignOp::DivAssign {
                                                self.emit_verified_div_assumes(&cur, &rhs, fctx);
                                            }
                                            self.emit_binop(bin, cur, rhs)
                                        }
                                    };
                                    let c = self.coerce_val(new_val, &lty);
                                    let owned_c = if *op == AssignOp::Assign {
                                        self.materialize_owned_sink(value, c, fctx)
                                    } else {
                                        c
                                    };
                                    if (*op == AssignOp::Assign
                                        || matches!(
                                            lty,
                                            CgTy::Struct(_) | CgTy::Enum(_) | CgTy::PayloadEnum(_)
                                        ))
                                        && self.is_droppable(&lty)
                                        && !self.contains_custom_drop(&lty)
                                        && !matches!(
                                            lty,
                                            CgTy::Option(_)
                                                | CgTy::Result(_, _)
                                                | CgTy::PayloadEnum(_)
                                        )
                                        && owned_c.reg != lptr
                                    {
                                        self.emit_drop_call(&lptr, &lty);
                                    }
                                    let alias_mds = if let ExprKind::Index { base, .. } = &lhs.kind {
                                        if let ExprKind::Ident(arr_name) = &base.kind {
                                            fctx.unchecked_arrays
                                                .get(arr_name)
                                                .and_then(|u| u.alias_mds)
                                        } else {
                                            None
                                        }
                                    } else {
                                        None
                                    };
                                    self.store_into_ptr_with_alias(&lptr, &owned_c, alias_mds);
                                } else if *op == AssignOp::Assign {
                                    // Map index assignment `m[k] = v` -> `m.set!(k, v)`
                                    if let ExprKind::Index { base, index } = &lhs.kind {
                                        let bval = if let Some((p, t)) = self.emit_lvalue_ptr(base, fctx) {
                                            Val { reg: p, ty: t }
                                        } else {
                                            self.emit_expr(base, fctx)
                                        };
                                        if let CgTy::Struct(sname) = &bval.ty {
                                            if let Some(meta) = self
                                                .method_metas
                                                .get(&(sname.clone(), "index_set!".to_string()))
                                                .cloned()
                                                .or_else(|| {
                                                    self.ensure_generic_method(sname, "index_set!")
                                                })
                                                .or_else(|| {
                                                    self.method_metas
                                                        .get(&(sname.clone(), "set!".to_string()))
                                                        .cloned()
                                                        .or_else(|| {
                                                            self.ensure_generic_method(sname, "set!")
                                                        })
                                                })
                                            {
                                                let kv = self.emit_expr(index, fctx);
                                                if self.is_droppable(&kv.ty) {
                                                    self.mark_expr_escaped(index, fctx);
                                                }
                                                if self.is_droppable(&rhs.ty) {
                                                    self.mark_expr_escaped(value, fctx);
                                                }
                                                let _ = self.emit_direct_call_with_vals(
                                                    &meta,
                                                    Some(&bval.reg),
                                                    vec![kv, rhs],
                                                    fctx,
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
            StmtKind::Return { value, guard } => {
                if let Some(g) = guard {
                    self.emit_guarded(g, fctx, |cg, fctx| {
                        let prev = fctx.expected_ty.replace(fctx.ret_ty.clone());
                        let v = value.as_ref().map(|e| {
                            let r = cg.emit_return_expr(e, fctx);
                            cg.materialize_return_val(e, r, fctx)
                        });
                        fctx.expected_ty = prev;
                        cg.emit_return_val(v, fctx);
                    });
                    // Control-flow Option[T] narrowing after early-return nil guard!
                    self.apply_post_exit_guard_narrowing(g, fctx);
                } else {
                    let prev = fctx.expected_ty.replace(fctx.ret_ty.clone());
                    let v = value.as_ref().map(|e| {
                        let r = self.emit_return_expr(e, fctx);
                        self.materialize_return_val(e, r, fctx)
                    });
                    fctx.expected_ty = prev;
                    self.emit_return_val(v, fctx);
                }
            }
            StmtKind::Break { guard } => {
                if let Some((break_lbl, drop_depth, _, _)) = fctx.loop_stack.last().cloned() {
                    if let Some(g) = guard {
                        self.emit_guarded(g, fctx, |cg, fctx| {
                            cg.emit_unlock_guards_from(fctx, drop_depth);
                            cg.emit_auto_join_task_scopes_from(fctx, drop_depth);
                            cg.emit_drop_scopes_from(fctx, drop_depth);
                            writeln!(cg.body_ir, "  br label %{break_lbl}").unwrap();
                            fctx.terminated = true;
                        });
                        self.apply_post_exit_guard_narrowing(g, fctx);
                    } else {
                        self.emit_unlock_guards_from(fctx, drop_depth);
                        self.emit_auto_join_task_scopes_from(fctx, drop_depth);
                        self.emit_drop_scopes_from(fctx, drop_depth);
                        writeln!(self.body_ir, "  br label %{break_lbl}").unwrap();
                        fctx.terminated = true;
                    }
                }
            }
            StmtKind::Next { guard } => {
                if let Some((_, _, cont_lbl, drop_depth)) = fctx.loop_stack.last().cloned() {
                    if let Some(g) = guard {
                        self.emit_guarded(g, fctx, |cg, fctx| {
                            cg.emit_unlock_guards_from(fctx, drop_depth);
                            cg.emit_auto_join_task_scopes_from(fctx, drop_depth);
                            cg.emit_drop_scopes_from(fctx, drop_depth);
                            writeln!(cg.body_ir, "  br label %{cont_lbl}").unwrap();
                            fctx.terminated = true;
                        });
                        self.apply_post_exit_guard_narrowing(g, fctx);
                    } else {
                        self.emit_unlock_guards_from(fctx, drop_depth);
                        self.emit_auto_join_task_scopes_from(fctx, drop_depth);
                        self.emit_drop_scopes_from(fctx, drop_depth);
                        writeln!(self.body_ir, "  br label %{cont_lbl}").unwrap();
                        fctx.terminated = true;
                    }
                }
            }
            StmtKind::While {
                cond,
                contracts,
                body,
            } => {
                let is_vec = self.analysis.vectorizable_loops.contains(&stmt.span);
                if self.opts.auto_parallel && self.opts.target.supports_pthreads() {
                    if let Some(par_info) = self.analysis.parallel_loops.get(&stmt.span).cloned() {
                        if self.try_emit_parallel_while(cond, body, &par_info, is_vec, fctx) {
                            return;
                        }
                    }
                }
                self.emit_sequential_while(cond, contracts, body, is_vec, fctx);
            }
            StmtKind::Defer(body) => {
                let flag = self.fresh_tmp();
                writeln!(self.entry_allocas, "  {flag} = alloca i1").unwrap();
                writeln!(self.entry_allocas, "  store i1 false, ptr {flag}").unwrap();
                writeln!(self.body_ir, "  store i1 true, ptr {flag}").unwrap();
                fctx.defers.push((flag, body.clone()));
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                self.emit_for_loop(pattern, iter, body, fctx);
            }
            StmtKind::Proof(_) => {
                // Ghost proof code: erased completely at runtime (0 overhead!)
            }
        }
    }

    pub(crate) fn assign_val_to_ident(
        &mut self,
        name: &str,
        ev: Val,
        fresh: bool,
        fctx: &mut FnEmitCtx,
    ) {
        if matches!(ev.ty, CgTy::Option(_)) {
            if let Some(orig) = fctx.narrowed_option_origins.remove(name) {
                fctx.locals.insert(name.to_string(), orig);
            }
        }
        let mut ev_val = ev;
        let mut owned = fresh;
        if !fresh && self.is_droppable(&ev_val.ty) && !self.contains_custom_drop(&ev_val.ty) {
            ev_val = self.clone_val(&ev_val);
            owned = true;
        }
        if let Some(existing) = fctx.locals.get(name).cloned() {
            if !owned && ev_val.ty != existing.ty && self.is_droppable(&existing.ty) {
                owned = true;
            }
            let c = self.coerce_val(ev_val, &existing.ty);
            let existing_dv = self.find_drop_var(name, fctx);
            if let Some(ref dv) = existing_dv {
                if c.reg != dv.ptr {
                    self.emit_drop_var_if_live(dv);
                }
            }
            self.store_into_ptr(&existing.ptr, &c);
            if let Some(ref dv) = existing_dv {
                if owned {
                    writeln!(self.body_ir, "  store i1 true, ptr {}", dv.flag_ptr).unwrap();
                }
            } else if owned {
                self.register_owned_local_in_fn_scope(name, &existing, fctx);
            }
        } else if let Some((sym, sty, _)) = self.statics.get(name).cloned() {
            let c = self.coerce_val(ev_val, &sty);
            self.store_into_ptr(&format!("@{sym}"), &c);
        } else {
            let slot = self.alloc_and_init_slot(&ev_val);
            if owned {
                self.register_owned_local(name, &slot, fctx);
            }
            fctx.locals.insert(name.to_string(), slot);
        }
    }

    pub(crate) fn is_nil_or_none_expr(expr: &Expr) -> bool {
        matches!(&expr.kind, ExprKind::Nil)
            || matches!(&expr.kind, ExprKind::Ident(n) if n == "None")
            || matches!(
                &expr.kind,
                ExprKind::Path { base, member }
                    if member == "None" && matches!(&base.kind, ExprKind::Ident(b) if b == "Option")
            )
    }

    /// Recognizes Option nil-guard expressions:
    /// Returns `Some((var_name, true))` if true implies `var` is Some (`x != nil`, `x.some?`, `!x.none?`),
    /// or `Some((var_name, false))` if true implies `var` is None (`x == nil`, `x.none?`, `!x.some?`).
    pub(crate) fn detect_option_nil_guard(expr: &Expr) -> Option<(String, bool)> {
        match &expr.kind {
            ExprKind::Binary {
                op: op @ (BinOp::Eq | BinOp::Ne),
                left,
                right,
            } => {
                let is_ne = *op == BinOp::Ne;
                if Self::is_nil_or_none_expr(right) {
                    if let ExprKind::Ident(name) = &left.kind {
                        return Some((name.clone(), is_ne));
                    }
                } else if Self::is_nil_or_none_expr(left) {
                    if let ExprKind::Ident(name) = &right.kind {
                        return Some((name.clone(), is_ne));
                    }
                }
                None
            }
            ExprKind::FieldAccess { base, field, safe_nav: false } => {
                if let ExprKind::Ident(name) = &base.kind {
                    match field.as_str() {
                        "some?" | "is_some?" => return Some((name.clone(), true)),
                        "none?" | "is_none?" => return Some((name.clone(), false)),
                        _ => {}
                    }
                }
                None
            }
            ExprKind::Call { callee, args, block: None, .. } if args.is_empty() => {
                Self::detect_option_nil_guard(callee)
            }
            ExprKind::Unary { op: UnaryOp::Not, expr: inner } => {
                let (name, is_some) = Self::detect_option_nil_guard(inner)?;
                Some((name, !is_some))
            }
            _ => None,
        }
    }

    pub(crate) fn narrow_option_local(
        &mut self,
        var_name: &str,
        fctx: &mut FnEmitCtx,
    ) -> Option<LocalSlot> {
        let slot = fctx.locals.get(var_name)?.clone();
        if let CgTy::Option(inner) = &slot.ty {
            if matches!(inner.as_ref(), CgTy::Void) {
                return None;
            }
            let narrowed_slot = if slot.ty.is_niche_option() {
                let opt_val = self.load_slot(&slot);
                let payload = self.emit_option_payload(&opt_val, inner);
                self.alloc_and_init_slot(&payload)
            } else {
                let opt_ll = slot.ty.llvm_name(self.opts.target);
                let gep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {gep} = getelementptr inbounds {opt_ll}, ptr {}, i32 0, i32 1",
                    slot.ptr
                )
                .unwrap();
                LocalSlot {
                    ptr: gep,
                    ty: (**inner).clone(),
                }
            };
            fctx.narrowed_option_origins
                .entry(var_name.to_string())
                .or_insert_with(|| slot.clone());
            fctx.locals.insert(var_name.to_string(), narrowed_slot);
            Some(slot)
        } else {
            None
        }
    }

    /// Extracts all Option local variable names guaranteed to be `Some` when `expr` evaluates to `true`.
    /// Mirrors `demantoid-typeck`'s `extract_narrowings_when_true` 1-to-1.
    pub(crate) fn extract_narrowings_when_true(expr: &Expr) -> Vec<String> {
        let mut out = Vec::new();
        match &expr.kind {
            ExprKind::Binary {
                op: BinOp::And,
                left,
                right,
            } => {
                out.extend(Self::extract_narrowings_when_true(left));
                out.extend(Self::extract_narrowings_when_true(right));
            }
            ExprKind::Unary {
                op: UnaryOp::Not,
                expr: inner,
            } => {
                out.extend(Self::extract_narrowings_when_false(inner));
            }
            _ => {
                if let Some((name, true)) = Self::detect_option_nil_guard(expr) {
                    out.push(name);
                }
            }
        }
        out
    }

    /// Extracts all Option local variable names guaranteed to be `Some` when `expr` evaluates to `false`.
    /// Mirrors `demantoid-typeck`'s `extract_narrowings_when_false` 1-to-1.
    pub(crate) fn extract_narrowings_when_false(expr: &Expr) -> Vec<String> {
        let mut out = Vec::new();
        match &expr.kind {
            ExprKind::Binary {
                op: BinOp::Or,
                left,
                right,
            } => {
                out.extend(Self::extract_narrowings_when_false(left));
                out.extend(Self::extract_narrowings_when_false(right));
            }
            ExprKind::Unary {
                op: UnaryOp::Not,
                expr: inner,
            } => {
                out.extend(Self::extract_narrowings_when_true(inner));
            }
            _ => {
                if let Some((name, false)) = Self::detect_option_nil_guard(expr) {
                    out.push(name);
                }
            }
        }
        out
    }

    pub(crate) fn push_option_narrowings(
        &mut self,
        names: &[String],
        fctx: &mut FnEmitCtx,
    ) -> Vec<(String, LocalSlot, Option<LocalSlot>)> {
        let mut saved = Vec::new();
        for vname in names {
            let prev_orig = fctx.narrowed_option_origins.get(vname).cloned();
            if let Some(old_slot) = self.narrow_option_local(vname, fctx) {
                saved.push((vname.clone(), old_slot, prev_orig));
            }
        }
        saved
    }

    pub(crate) fn pop_option_narrowings(
        saved: Vec<(String, LocalSlot, Option<LocalSlot>)>,
        fctx: &mut FnEmitCtx,
    ) {
        for (vname, old_slot, prev_orig) in saved.into_iter().rev() {
            fctx.locals.insert(vname.clone(), old_slot);
            if let Some(po) = prev_orig {
                fctx.narrowed_option_origins.insert(vname, po);
            } else {
                fctx.narrowed_option_origins.remove(&vname);
            }
        }
    }

    pub(crate) fn apply_post_exit_guard_narrowing(&mut self, guard: &PostfixGuard, fctx: &mut FnEmitCtx) {
        let narrows = match guard {
            PostfixGuard::If(cond) => Self::extract_narrowings_when_false(cond),
            PostfixGuard::Unless(cond) => Self::extract_narrowings_when_true(cond),
        };
        for var_name in narrows {
            let _ = self.narrow_option_local(&var_name, fctx);
        }
    }

    pub(crate) fn try_emit_narrowed_option_method(
        &mut self,
        base: &Expr,
        field: &str,
        fctx: &FnEmitCtx,
    ) -> Option<Val> {
        let ExprKind::Ident(name) = &base.kind else {
            return None;
        };
        if !fctx.narrowed_option_origins.contains_key(name) {
            return None;
        }
        match field {
            "unwrap_or" => {
                let slot = fctx.locals.get(name)?;
                Some(self.load_slot(slot))
            }
            "some?" | "is_some?" => Some(Val {
                reg: "true".to_string(),
                ty: CgTy::I1,
            }),
            "none?" | "is_none?" => Some(Val {
                reg: "false".to_string(),
                ty: CgTy::I1,
            }),
            _ => None,
        }
    }

    pub(crate) fn emit_lvalue_ptr_for_option_assign(
        &mut self,
        expr: &Expr,
        fctx: &mut FnEmitCtx,
    ) -> Option<(String, CgTy)> {
        if let ExprKind::Ident(name) = &expr.kind {
            if let Some(orig) = fctx.narrowed_option_origins.get(name) {
                return Some((orig.ptr.clone(), orig.ty.clone()));
            }
        }
        self.emit_lvalue_ptr(expr, fctx)
    }


    pub(crate) fn emit_guarded<F>(&mut self, guard: &PostfixGuard, fctx: &mut FnEmitCtx, action: F)
    where
        F: FnOnce(&mut Self, &mut FnEmitCtx),
    {
        let (cond_expr, invert) = match guard {
            PostfixGuard::If(c) => (c, false),
            PostfixGuard::Unless(c) => (c, true),
        };
        let cv = self.emit_expr(cond_expr, fctx);
        let mut ci1 = self.coerce_to_i1(&cv);
        if invert {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = xor i1 {}, true", ci1.reg).unwrap();
            ci1 = Val { reg: t, ty: CgTy::I1 };
        }
        let then_lbl = self.fresh_lbl("guard_do");
        let cont_lbl = self.fresh_lbl("guard_cont");
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{then_lbl}, label %{cont_lbl}",
            ci1.reg
        )
        .unwrap();
        writeln!(self.body_ir, "{then_lbl}:").unwrap();
        let taken_narrows = if invert {
            Self::extract_narrowings_when_false(cond_expr)
        } else {
            Self::extract_narrowings_when_true(cond_expr)
        };
        let guard_saved = self.push_option_narrowings(&taken_narrows, fctx);
        action(self, fctx);
        Self::pop_option_narrowings(guard_saved, fctx);
        if !fctx.terminated {
            writeln!(self.body_ir, "  br label %{cont_lbl}").unwrap();
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{cont_lbl}:").unwrap();
    }

}
