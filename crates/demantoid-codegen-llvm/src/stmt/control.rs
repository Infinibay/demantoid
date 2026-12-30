use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use demantoid_ast::*;

use crate::*;

impl LlvmCodegen {
    pub(crate) fn bind_runtime_pattern(
        &mut self,
        pat: &Pattern,
        val: Val,
        fctx: &mut FnEmitCtx,
        saved: &mut Vec<(String, Option<LocalSlot>)>,
    ) {
        self.bind_runtime_pattern_inner(pat, val, fctx, saved, false);
    }

    pub(crate) fn bind_runtime_pattern_inner(
        &mut self,
        pat: &Pattern,
        val: Val,
        fctx: &mut FnEmitCtx,
        saved: &mut Vec<(String, Option<LocalSlot>)>,
        skip_consts: bool,
    ) {
        match pat {
            Pattern::Wildcard | Pattern::Literal(_) => {}
            Pattern::Ident(name) => {
                if skip_consts && self.is_const_name(name) {
                    return;
                }
                saved.push((name.clone(), fctx.locals.get(name).cloned()));
                let slot = self.alloc_and_init_slot(&val);
                fctx.locals.insert(name.clone(), slot);
            }
            Pattern::Tuple(pats) => {
                if let CgTy::Tuple(elems) = val.ty.clone() {
                    let lt = val.ty.llvm_name(self.opts.target);
                    for (i, p) in pats.iter().enumerate() {
                        if let Some(ety) = elems.get(i) {
                            let ev = self.load_agg_field(&lt, &val.reg, i, ety);
                            self.bind_runtime_pattern_inner(p, ev, fctx, saved, skip_consts);
                        }
                    }
                }
            }
            Pattern::Variant { path, args } => {
                let vname = path.last().map(|s| s.as_str()).unwrap_or("");
                match val.ty.clone() {
                    CgTy::Option(inner) => {
                        if vname == "Some" {
                            if let Some(p0) = args.first() {
                                let pv = self.emit_option_payload(&val, &inner);
                                self.bind_runtime_pattern_inner(p0, pv, fctx, saved, skip_consts);
                            }
                        }
                    }
                    CgTy::Result(ok, err) => {
                        if let Some(p0) = args.first() {
                            let res_ll = val.ty.llvm_name(self.opts.target);
                            if vname == "Ok" {
                                let pv = self.load_agg_field(&res_ll, &val.reg, 1, &ok);
                                self.bind_runtime_pattern_inner(p0, pv, fctx, saved, skip_consts);
                            } else if vname == "Err" {
                                let pv = self.load_agg_field(&res_ll, &val.reg, 1, &err);
                                self.bind_runtime_pattern_inner(p0, pv, fctx, saved, skip_consts);
                            }
                        }
                    }
                    CgTy::PayloadEnum(ename) if !args.is_empty() => {
                        if let Some(vlayout) = self
                            .payload_enums
                            .get(&ename)
                            .and_then(|l| l.variants.get(vname))
                            .cloned()
                        {
                            for (p, (fty, &foff)) in args.iter().zip(
                                vlayout
                                    .field_tys
                                    .iter()
                                    .zip(vlayout.field_offsets.iter()),
                            ) {
                                if matches!(p, Pattern::Wildcard | Pattern::Literal(_)) {
                                    continue;
                                }
                                let raw_fv = self.load_payload_enum_field(&val.reg, foff, fty);
                                let fv = if let CgTy::Box(inner) = fty {
                                    self.emit_unbox_borrow(&raw_fv, inner)
                                } else {
                                    raw_fv
                                };
                                self.bind_runtime_pattern_inner(
                                    p,
                                    fv,
                                    fctx,
                                    saved,
                                    skip_consts,
                                );
                            }
                        }
                    }
                    _ => {
                        if !args.is_empty() {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "codegen error: cannot bind variant pattern `{}` on non-variant type `{:?}`",
                                        path.join("::"),
                                        val.ty
                                    ),
                                    Span::default(),
                                )
                                .with_code("C0002"),
                            );
                        }
                    }
                }
            }
            Pattern::Or(_) | Pattern::Range { .. } => {}
        }
    }

    pub(crate) fn restore_pattern_bindings(
        fctx: &mut FnEmitCtx,
        saved: Vec<(String, Option<LocalSlot>)>,
    ) {
        for (name, old) in saved.into_iter().rev() {
            if let Some(s) = old {
                fctx.locals.insert(name, s);
            } else {
                fctx.locals.remove(&name);
            }
        }
    }

    pub(crate) fn stmts_tail_is_dmstr(&mut self, stmts: &[Stmt], fctx: &FnEmitCtx) -> bool {
        let mut env: HashMap<String, CgTy> = fctx
            .locals
            .iter()
            .map(|(k, v)| (k.clone(), v.ty.clone()))
            .collect();
        for s in stmts {
            match &s.kind {
                StmtKind::TypedLet { name, ty, .. } => {
                    let cty = self.lower_type(ty, &fctx.subst);
                    env.insert(name.clone(), cty);
                }
                StmtKind::Assign {
                    target: AssignTarget::Expr(lhs),
                    value,
                    ..
                } => {
                    let ident = match &lhs.kind {
                        ExprKind::Ident(n) => Some(n),
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            expr: inner,
                        } => match &inner.kind {
                            ExprKind::Ident(n) => Some(n),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some(n) = ident {
                        if let Some(t) =
                            self.infer_expr_cgty(value, &env, &fctx.subst, fctx.owner.as_deref())
                        {
                            env.insert(n.clone(), t);
                        }
                    }
                }
                _ => {}
            }
        }
        stmts.last().is_some_and(|s| match &s.kind {
            StmtKind::Expr(e) => matches!(
                self.infer_expr_cgty(e, &env, &fctx.subst, fctx.owner.as_deref()),
                Some(CgTy::DmStr)
            ),
            _ => false,
        })
    }

    pub(crate) fn emit_if(
        &mut self,
        cond: &IfCond,
        then_branch: &[Stmt],
        elsifs: &[(IfCond, Vec<Stmt>)],
        else_branch: Option<&[Stmt]>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        if let Some(v) = self.try_emit_if_switch(cond, then_branch, elsifs, else_branch, fctx) {
            return v;
        }
        let saved_exp_for_view = fctx.expected_ty.clone();
        if !matches!(saved_exp_for_view, Some(CgTy::DmString))
            && else_branch.is_some()
            && (self.stmts_tail_is_dmstr(then_branch, fctx)
                || elsifs.iter().any(|(_, b)| self.stmts_tail_is_dmstr(b, fctx))
                || else_branch.is_some_and(|eb| self.stmts_tail_is_dmstr(eb, fctx)))
        {
            fctx.expected_ty = Some(CgTy::DmStr);
        }
        let (ci1, binding_info) = match cond {
            IfCond::Expr(e) => {
                let prev = fctx.expected_ty.take();
                let cv = self.emit_expr(e, fctx);
                fctx.expected_ty = prev;
                (self.coerce_to_i1(&cv), None)
            }
            IfCond::Binding { pattern, value } => {
                let prev = fctx.expected_ty.take();
                let cv = self.emit_expr(value, fctx);
                fctx.expected_ty = prev;
                match cv.ty.clone() {
                    CgTy::Option(inner) => {
                        let cmp = self.emit_option_is_some(&cv);
                        let ll = cv.ty.llvm_name(self.opts.target);
                        let inner_pat = match pattern {
                            Pattern::Variant { path, args }
                                if path.last().map(String::as_str) == Some("Some")
                                    && args.len() == 1 =>
                            {
                                args[0].clone()
                            }
                            _ => pattern.clone(),
                        };
                        (cmp, Some((inner_pat, cv, Some((*inner, ll)))))
                    }
                    CgTy::Result(ok, err) => {
                        let is_err_pat = matches!(
                            pattern,
                            Pattern::Variant { path, .. }
                                if path.last().map(String::as_str) == Some("Err")
                        );
                        let ll = cv.ty.llvm_name(self.opts.target);
                        let tag = self.load_tag_i8(&ll, &cv.reg);
                        let cmp = self.fresh_tmp();
                        if is_err_pat {
                            writeln!(self.body_ir, "  {cmp} = icmp eq i8 {tag}, 0").unwrap();
                        } else {
                            writeln!(self.body_ir, "  {cmp} = icmp ne i8 {tag}, 0").unwrap();
                        }
                        let payload_ty = if is_err_pat { *err } else { *ok };
                        let inner_pat = match pattern {
                            Pattern::Variant { path, args }
                                if matches!(
                                    path.last().map(String::as_str),
                                    Some("Ok" | "Err")
                                ) && args.len() == 1 =>
                            {
                                args[0].clone()
                            }
                            _ => pattern.clone(),
                        };
                        (
                            Val { reg: cmp, ty: CgTy::I1 },
                            Some((inner_pat, cv, Some((payload_ty, ll)))),
                        )
                    }
                    _ => (self.coerce_to_i1(&cv), Some((pattern.clone(), cv, None))),
                }
            }
        };

        let then_lbl = self.fresh_lbl("if_then");
        let else_lbl = self.fresh_lbl("if_else");
        let merge_lbl = self.fresh_lbl("if_merge");

        writeln!(
            self.body_ir,
            "  br i1 {}, label %{then_lbl}, label %{else_lbl}",
            ci1.reg
        )
        .unwrap();

        let (then_narrows, else_narrows) = match cond {
            IfCond::Expr(e) => (
                Self::extract_narrowings_when_true(e),
                Self::extract_narrowings_when_false(e),
            ),
            IfCond::Binding { .. } => (Vec::new(), Vec::new()),
        };

        // Emit `then`
        writeln!(self.body_ir, "{then_lbl}:").unwrap();
        fctx.terminated = false;
        let mut saved_binds = Vec::new();
        if let Some((pat, cv, wrapped)) = binding_info {
            let payload = if let Some((inner_ty, ll)) = wrapped {
                if matches!(cv.ty, CgTy::Option(_)) {
                    self.emit_option_payload(&cv, &inner_ty)
                } else {
                    self.load_agg_field(&ll, &cv.reg, 1, &inner_ty)
                }
            } else {
                cv
            };
            self.bind_runtime_pattern(&pat, payload, fctx, &mut saved_binds);
        }
        let then_narrow_saved = self.push_option_narrowings(&then_narrows, fctx);
        let mut then_val = self.emit_branch_stmts(then_branch, fctx);
        Self::pop_option_narrowings(then_narrow_saved, fctx);
        Self::restore_pattern_bindings(fctx, saved_binds);
        if let Some(exp) = fctx.expected_ty.clone() {
            if !matches!(exp, CgTy::Void)
                && !matches!(then_val.ty, CgTy::Void)
                && (matches!(exp, CgTy::Option(_) | CgTy::Result(_, _))
                    || matches!(then_val.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
                        && matches!(exp, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes))
            {
                then_val = self.coerce_val(then_val, &exp);
            }
        } else if matches!(then_val.ty, CgTy::DmString)
            && matches!(fctx.ret_ty, CgTy::DmStr | CgTy::DmBytes)
        {
            then_val = self.string_to_str(&then_val);
        } else if matches!(then_val.ty, CgTy::DmStr | CgTy::DmBytes)
            && matches!(fctx.ret_ty, CgTy::DmString)
        {
            then_val = self.coerce_val(then_val, &CgTy::DmString);
        }
        let then_term = fctx.terminated;
        let then_was_untyped_none =
            !then_term && matches!(&then_val.ty, CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Void));
        let took_then_flag = if then_was_untyped_none {
            let f = self.fresh_tmp();
            writeln!(self.entry_allocas, "  {f} = alloca i1").unwrap();
            writeln!(self.body_ir, "  store i1 true, ptr {f}").unwrap();
            Some(f)
        } else {
            None
        };
        let then_end_slot = if !then_term && !matches!(then_val.ty, CgTy::Void) && !then_was_untyped_none {
            Some(self.alloc_and_init_slot(&then_val))
        } else {
            None
        };
        if !then_term {
            writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();
        }

        // Emit `else` / `elsif`
        writeln!(self.body_ir, "{else_lbl}:").unwrap();
        fctx.terminated = false;
        let else_narrow_saved = self.push_option_narrowings(&else_narrows, fctx);
        let else_val = if !elsifs.is_empty() {
            let (ec, eb) = &elsifs[0];
            self.emit_if(ec, eb, &elsifs[1..], else_branch, fctx)
        } else if let Some(eb) = else_branch {
            self.emit_branch_stmts(eb, fctx)
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        };
        Self::pop_option_narrowings(else_narrow_saved, fctx);
        let else_term = fctx.terminated;
        let mut res_slot = then_end_slot;
        let mut upgraded_slot: Option<LocalSlot> = None;
        let mut view_downgrade: Option<(String, LocalSlot)> = None;
        if !else_term {
            if let Some(ref flag) = took_then_flag {
                writeln!(self.body_ir, "  store i1 false, ptr {flag}").unwrap();
                let target_opt_ty = if matches!(else_val.ty, CgTy::Option(_)) {
                    else_val.ty.clone()
                } else if !matches!(else_val.ty, CgTy::Void) {
                    CgTy::Option(Box::new(else_val.ty.clone()))
                } else {
                    CgTy::Option(Box::new(CgTy::Void))
                };
                let c = self.coerce_val(else_val, &target_opt_ty);
                let s = self.alloc_and_init_slot(&c);
                upgraded_slot = Some(s);
            } else if let Some(ref slot) = res_slot {
                if matches!(slot.ty, CgTy::DmString)
                    && matches!(else_val.ty, CgTy::DmStr)
                    && !matches!(saved_exp_for_view, Some(CgTy::DmString))
                {
                    let vflag = self.fresh_tmp();
                    writeln!(self.entry_allocas, "  {vflag} = alloca i1").unwrap();
                    writeln!(self.entry_allocas, "  store i1 false, ptr {vflag}").unwrap();
                    let vslot = self.alloc_agg(&CgTy::DmStr);
                    self.store_into_ptr(&vslot.reg, &else_val);
                    writeln!(self.body_ir, "  store i1 true, ptr {vflag}").unwrap();
                    view_downgrade = Some((
                        vflag,
                        LocalSlot {
                            ptr: vslot.reg,
                            ty: CgTy::DmStr,
                        },
                    ));
                } else {
                    let c = self.coerce_val(else_val, &slot.ty);
                    self.store_into_ptr(&slot.ptr, &c);
                }
            } else if then_term && !matches!(else_val.ty, CgTy::Void) {
                let mut ev = else_val;
                if let Some(exp) = fctx.expected_ty.clone() {
                    if !matches!(exp, CgTy::Void)
                        && (matches!(exp, CgTy::Option(_) | CgTy::Result(_, _))
                            || matches!(ev.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
                                && matches!(exp, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes))
                    {
                        ev = self.coerce_val(ev, &exp);
                    }
                } else if matches!(ev.ty, CgTy::DmString)
                    && matches!(fctx.ret_ty, CgTy::DmStr | CgTy::DmBytes)
                {
                    ev = self.string_to_str(&ev);
                } else if matches!(ev.ty, CgTy::DmStr | CgTy::DmBytes)
                    && matches!(fctx.ret_ty, CgTy::DmString)
                {
                    ev = self.coerce_val(ev, &CgTy::DmString);
                }
                res_slot = Some(self.alloc_and_init_slot(&ev));
            }
            writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();
        }

        fctx.expected_ty = saved_exp_for_view;

        if then_term && else_term {
            fctx.terminated = true;
            return Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            };
        }

        fctx.terminated = false;
        writeln!(self.body_ir, "{merge_lbl}:").unwrap();
        // Post-guard narrowing: `if x == nil; return ...; end` or `if x == nil || y == nil; return; end`
        if elsifs.is_empty() {
            if then_term && !else_term {
                for vname in &else_narrows {
                    let _ = self.narrow_option_local(vname, fctx);
                }
            } else if else_term && !then_term {
                for vname in &then_narrows {
                    let _ = self.narrow_option_local(vname, fctx);
                }
            }
        }
        if let (Some((vflag, vslot)), Some(ref slot)) = (view_downgrade, &res_slot) {
            let fv = self.fresh_tmp();
            let conv_lbl = self.fresh_lbl("if_str_to_view");
            let done_lbl = self.fresh_lbl("if_view_done");
            writeln!(self.body_ir, "  {fv} = load i1, ptr {vflag}").unwrap();
            writeln!(self.body_ir, "  store i1 false, ptr {vflag}").unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {fv}, label %{done_lbl}, label %{conv_lbl}"
            )
            .unwrap();
            writeln!(self.body_ir, "{conv_lbl}:").unwrap();
            self.emit_string_to_str_into(&vslot.ptr, &slot.ptr);
            writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
            writeln!(self.body_ir, "{done_lbl}:").unwrap();
            return self.load_slot(&vslot);
        }
        if let (Some(flag), Some(uslot)) = (took_then_flag, upgraded_slot) {
            let fv = self.fresh_tmp();
            let zero_lbl = self.fresh_lbl("if_zero_none");
            let done_lbl = self.fresh_lbl("if_done_none");
            writeln!(self.body_ir, "  {fv} = load i1, ptr {flag}").unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {fv}, label %{zero_lbl}, label %{done_lbl}"
            )
            .unwrap();
            writeln!(self.body_ir, "{zero_lbl}:").unwrap();
            let lt = uslot.ty.llvm_name(self.opts.target);
            writeln!(
                self.body_ir,
                "  store {lt} zeroinitializer, ptr {}",
                uslot.ptr
            )
            .unwrap();
            writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
            writeln!(self.body_ir, "{done_lbl}:").unwrap();
            return self.load_slot(&uslot);
        }
        if let Some(slot) = res_slot {
            self.load_slot(&slot)
        } else if then_was_untyped_none {
            self.zero_val(&CgTy::Option(Box::new(CgTy::Void)))
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        }
    }

    /// Restores lexical scope upon exiting a branch/loop/block:
    /// removes locals first introduced inside the scope (preventing stale slot reuse
    /// across sibling `if`/`elsif`/`else`/loop scopes, e.g. UInt32 -> UInt64 truncation)
    /// and restores any outer locals shadowed by an inner `TypedLet` or inner Option narrowing,
    /// while preserving explicit Option un-narrowing (`x = None` on an already-narrowed outer local).
    pub(crate) fn restore_scoped_locals(
        pre_locals: &HashMap<String, LocalSlot>,
        pre_narrowed: &HashMap<String, LocalSlot>,
        fctx: &mut FnEmitCtx,
    ) {
        fctx.locals.retain(|k, _| pre_locals.contains_key(k));
        fctx.narrowed_option_origins
            .retain(|k, _| pre_locals.contains_key(k));
        for (k, old_slot) in pre_locals {
            let was_unnarrowed =
                pre_narrowed.contains_key(k) && !fctx.narrowed_option_origins.contains_key(k);
            if was_unnarrowed {
                continue;
            }
            let inner_narrowed =
                !pre_narrowed.contains_key(k) && fctx.narrowed_option_origins.contains_key(k);
            if inner_narrowed
                || fctx
                    .locals
                    .get(k)
                    .is_none_or(|cur| cur.ptr != old_slot.ptr || cur.ty != old_slot.ty)
            {
                fctx.locals.insert(k.clone(), old_slot.clone());
                if !pre_narrowed.contains_key(k) {
                    fctx.narrowed_option_origins.remove(k);
                }
            }
        }
    }

    pub(crate) fn emit_branch_stmts(&mut self, stmts: &[Stmt], fctx: &mut FnEmitCtx) -> Val {
        let pre_locals = fctx.locals.clone();
        let saved_narrowed = fctx.narrowed_option_origins.clone();
        fctx.drop_scopes.push(Vec::new());
        let mut last = Val {
            reg: "0".to_string(),
            ty: CgTy::Void,
        };
        for (i, s) in stmts.iter().enumerate() {
            if fctx.terminated {
                break;
            }
            if i + 1 == stmts.len() {
                if let StmtKind::Expr(e) = &s.kind {
                    last = self.emit_expr(e, fctx);
                    self.mark_expr_escaped(e, fctx);
                    self.mark_ptr_moved(&last.reg, fctx);
                    continue;
                }
            }
            self.emit_stmt(s, fctx);
        }
        let branch_drops = fctx.drop_scopes.pop().unwrap_or_default();
        if !fctx.terminated {
            self.emit_drop_scope_vars(&branch_drops);
        }
        Self::restore_scoped_locals(&pre_locals, &saved_narrowed, fctx);
        last
    }

    // ==================== Structured Concurrency (`task_scope` on pthreads) ====================

    pub(crate) fn emit_task_scope(
        &mut self,
        blk: &Block,
        is_io: bool,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let prev_io = fctx.in_io_scope;
        fctx.in_io_scope = is_io;
        let sz = self.opts.target.size_ty();
        let ptr_sz = self.opts.target.ptr_bytes();
        let scope_arr = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {scope_arr} = alloca %DmArray").unwrap();
        writeln!(
            self.body_ir,
            "  call void @dm_rt_array_new(ptr {scope_arr}, {sz} {ptr_sz})"
        )
        .unwrap();
        let drop_depth_at_entry = fctx.drop_scopes.len();
        fctx.task_scopes
            .push((scope_arr.clone(), drop_depth_at_entry));
        fctx.drop_scopes.push(Vec::new());
        let pre_locals = fctx.locals.clone();
        let saved_narrowed = fctx.narrowed_option_origins.clone();
        if let Some(p) = blk.params.first() {
            fctx.locals.insert(
                p.clone(),
                LocalSlot {
                    ptr: "null".to_string(),
                    ty: CgTy::TaskScope,
                },
            );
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
        let (popped_arr, _) = fctx
            .task_scopes
            .pop()
            .unwrap_or((scope_arr, drop_depth_at_entry));
        let scope_drops = fctx.drop_scopes.pop().unwrap_or_default();
        if !fctx.terminated {
            self.emit_join_and_free_task_scope(&popped_arr);
            self.emit_drop_scope_vars(&scope_drops);
        }
        fctx.in_io_scope = prev_io;
        last
    }

    pub(crate) fn emit_task_spawn(&mut self, args: &[Arg], blk: &Block, fctx: &mut FnEmitCtx) -> Val {
        // Explicit `take` move arguments: `s.spawn(take buf) do |mut b| ... end`
        let mut explicit_moves: Vec<(String, Val)> = Vec::new();
        let mut explicit_param_names: HashSet<String> = HashSet::new();
        for (idx, arg) in args.iter().enumerate() {
            let inner_expr = match &arg.value.kind {
                ExprKind::Unary {
                    op: UnaryOp::Take | UnaryOp::Mut,
                    expr: inner,
                } => inner.as_ref(),
                _ => &arg.value,
            };
            let pname = blk
                .params
                .get(idx)
                .cloned()
                .or_else(|| match &inner_expr.kind {
                    ExprKind::Ident(id) => Some(id.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| format!("__task_arg_{idx}"));
            let val = if matches!(
                arg.value.kind,
                ExprKind::Unary {
                    op: UnaryOp::Take,
                    ..
                }
            ) {
                self.emit_expr(&arg.value, fctx)
            } else {
                let v = self.emit_expr(inner_expr, fctx);
                self.mark_expr_escaped(inner_expr, fctx);
                v
            };
            self.mark_ptr_moved(&val.reg, fctx);
            explicit_param_names.insert(pname.clone());
            explicit_moves.push((pname, val));
        }

        let mut ref_names: HashSet<String> = HashSet::new();
        for s in &blk.body {
            Self::collect_stmt_idents(s, &mut ref_names);
        }
        let mut captures: Vec<(String, LocalSlot)> = ref_names
            .into_iter()
            .filter(|n| !explicit_param_names.contains(n))
            .filter_map(|n| {
                let slot = fctx.locals.get(&n)?;
                if matches!(slot.ty, CgTy::TaskScope | CgTy::TaskHandle(_) | CgTy::Void) {
                    return None;
                }
                Some((n, slot.clone()))
            })
            .collect();
        captures.sort_by(|a, b| a.0.cmp(&b.0));

        let task_id = self.task_counter;
        self.task_counter += 1;
        let parent_tag = sanitize_sym(&fctx.llvm_name);
        let env_ty_name = format!("%task_env_{parent_tag}_{task_id}");
        let node_ty_name = format!("%task_node_{parent_tag}_{task_id}");
        let task_fn_name = format!("dm_task_{parent_tag}_{task_id}");

        let parent_body = std::mem::take(&mut self.body_ir);
        let parent_allocas = std::mem::take(&mut self.entry_allocas);

        let mut task_fctx = FnEmitCtx {
            fn_name: task_fn_name.clone(),
            llvm_name: task_fn_name.clone(),
            is_tail_recursive: false,
            is_verified: false,
            in_trusted_block: false,
            saturating_mode: false,
            active_cpu_features: Vec::new(),
            task_env_ty: Some(env_ty_name.clone()),
            immutable_param_bounds: HashMap::new(),
            owner: None,
            ret_ty: CgTy::Void,
            ret_binding: "result".to_string(),
            locals: HashMap::new(),
            old_snapshots: HashMap::new(),
            contracts: Vec::new(),
            defers: Vec::new(),
            drop_scopes: vec![Vec::new()],
            task_scopes: Vec::new(),
            in_io_scope: false,
            lock_guards: Vec::new(),
            loop_stack: Vec::new(),
            yield_stack: Vec::new(),
            inline_ret_stack: Vec::new(),
            narrowed_option_origins: HashMap::new(),
            terminated: false,
            subst: fctx.subst.clone(),
            expected_ty: None,
            mock_builders: HashMap::new(),
            coalesced_array_bounds: HashMap::new(),
            unchecked_arrays: HashMap::new(),
            unchecked_push_arrays: HashMap::new(),
            in_versioned_loop: false,
            in_assume_guarded_loop: false,
            ret_by_val: false,
            ret_int_abi_ty: None,
            rvo_dest: None,
            allow_verified_opts: false,
            verified_in_bounds: HashSet::new(),
            stack_promoted_arrays: HashMap::new(),
            active_stack_promoted_arrays: HashSet::new(),
            container_alloc_hints: HashMap::new(),
            mut_params: HashSet::new(),
        };

        for (i, (pname, val)) in explicit_moves.iter().enumerate() {
            let gep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 {}",
                i + 1
            )
            .unwrap();
            let move_slot = LocalSlot {
                ptr: gep,
                ty: val.ty.clone(),
            };
            if self.is_droppable(&val.ty) {
                self.register_owned_local(pname, &move_slot, &mut task_fctx);
            }
            task_fctx.locals.insert(pname.clone(), move_slot);
        }
        let move_count = explicit_moves.len();
        for (i, (cname, slot)) in captures.iter().enumerate() {
            let gep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 {}",
                move_count + i + 1
            )
            .unwrap();
            let cap_slot = LocalSlot {
                ptr: gep,
                ty: slot.ty.clone(),
            };
            // Cloned droppable captures are owned by the worker task and dropped when it exits
            if self.is_droppable(&slot.ty) && !self.contains_custom_drop(&slot.ty) {
                self.register_owned_local(cname, &cap_slot, &mut task_fctx);
            }
            task_fctx.locals.insert(cname.clone(), cap_slot);
        }

        let mut res_val = Val {
            reg: "0".to_string(),
            ty: CgTy::Void,
        };
        for (i, s) in blk.body.iter().enumerate() {
            if task_fctx.terminated {
                break;
            }
            if i + 1 == blk.body.len() {
                if let StmtKind::Expr(e) = &s.kind {
                    res_val = self.emit_expr(e, &mut task_fctx);
                    self.mark_expr_escaped(e, &mut task_fctx);
                    self.mark_ptr_moved(&res_val.reg, &mut task_fctx);
                    continue;
                }
            }
            self.emit_stmt(s, &mut task_fctx);
        }
        let res_ty = if !matches!(res_val.ty, CgTy::Void) {
            res_val.ty.clone()
        } else {
            task_fctx.ret_ty.clone()
        };
        if !task_fctx.terminated {
            if !matches!(res_ty, CgTy::Void) {
                let res_gep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {res_gep} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 0"
                )
                .unwrap();
                let rv = self.coerce_val(res_val, &res_ty);
                self.store_into_ptr(&res_gep, &rv);
            }
            self.emit_run_defers(&mut task_fctx);
            self.emit_auto_join_all_task_scopes(&task_fctx);
            self.emit_drop_all_scopes(&task_fctx);
            writeln!(self.body_ir, "  ret ptr null").unwrap();
        }

        let task_body = std::mem::replace(&mut self.body_ir, parent_body);
        let task_allocas = std::mem::replace(&mut self.entry_allocas, parent_allocas);

        let mut env_fields = vec![res_ty.llvm_slot_name(self.opts.target)];
        for (_, val) in &explicit_moves {
            env_fields.push(val.ty.llvm_slot_name(self.opts.target));
        }
        for (_, slot) in &captures {
            env_fields.push(slot.ty.llvm_slot_name(self.opts.target));
        }
        self.extra_types
            .push(format!("{env_ty_name} = type {{ {} }}", env_fields.join(", ")));
        self.extra_types
            .push(format!("{node_ty_name} = type {{ ptr, {env_ty_name} }}"));

        writeln!(
            self.outlined_fns,
            "\ndefine internal ptr @{task_fn_name}(ptr %env) #0 {{"
        )
        .unwrap();
        writeln!(self.outlined_fns, "entry:").unwrap();
        self.outlined_fns.push_str(&task_allocas);
        self.outlined_fns.push_str(&task_body);
        writeln!(self.outlined_fns, "}}").unwrap();

        // Heap-allocate a per-invocation TaskNode `{ ptr task_handle, %task_env_N }` so calling
        // `s.spawn` inside `while`/`for` loops gives every spawned task its own independent env & handle!
        let sz = self.opts.target.size_ty();
        let node_sz_ptr = self.fresh_tmp();
        let node_sz = self.fresh_tmp();
        let node_ptr = self.fresh_tmp();
        let env_ptr = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {node_sz_ptr} = getelementptr {node_ty_name}, ptr null, i32 1"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {node_sz} = ptrtoint ptr {node_sz_ptr} to {sz}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {node_ptr} = call ptr @dm_rt_ffi_alloc({sz} {node_sz})"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  call void @llvm.memset.p0.{sz}(ptr {node_ptr}, i8 0, {sz} {node_sz}, i1 false)"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {env_ptr} = getelementptr inbounds {node_ty_name}, ptr {node_ptr}, i32 0, i32 1"
        )
        .unwrap();
        for (i, (_, val)) in explicit_moves.iter().enumerate() {
            let mgep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {mgep} = getelementptr inbounds {env_ty_name}, ptr {env_ptr}, i32 0, i32 {}",
                i + 1
            )
            .unwrap();
            self.store_into_ptr(&mgep, val);
        }
        for (i, (_, slot)) in captures.iter().enumerate() {
            let cgep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {cgep} = getelementptr inbounds {env_ty_name}, ptr {env_ptr}, i32 0, i32 {}",
                move_count + i + 1
            )
            .unwrap();
            if self.is_droppable(&slot.ty) && !self.contains_custom_drop(&slot.ty) {
                self.emit_clone_into_ptr(&cgep, &slot.ptr, &slot.ty);
            } else {
                let cap_val = self.load_slot(slot);
                self.store_into_ptr(&cgep, &cap_val);
            }
        }

        if fctx.in_io_scope {
            // Cooperative single-threaded fiber multiplexed over the `poll(2)` reactor (zero pthread_create!)
            let spawned = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {spawned} = call ptr @dm_io_spawn(ptr @{task_fn_name}, ptr {env_ptr})"
            )
            .unwrap();
            writeln!(self.body_ir, "  store ptr {spawned}, ptr {node_ptr}").unwrap();
        } else {
            let spawned = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {spawned} = call ptr @dm_task_spawn(ptr @{task_fn_name}, ptr {env_ptr})"
            )
            .unwrap();
            // Field 0 of %task_node_N is `ptr` (the task handle slot)
            writeln!(self.body_ir, "  store ptr {spawned}, ptr {node_ptr}").unwrap();
        }

        if let Some((scope_arr, _)) = fctx.task_scopes.last().cloned() {
            let nslot = self.store_to_slot(&Val {
                reg: node_ptr.clone(),
                ty: CgTy::RawPtr,
            });
            writeln!(
                self.body_ir,
                "  call void @dm_array_push(ptr {scope_arr}, ptr {})",
                nslot.ptr
            )
            .unwrap();
        }

        let handle_ty = CgTy::TaskHandle(Box::new(res_ty));
        let handle = self.alloc_agg(&handle_ty);
        let h0 = self.fresh_tmp();
        let h1 = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {h0} = getelementptr inbounds {{ ptr, ptr }}, ptr {}, i32 0, i32 0",
            handle.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store ptr {node_ptr}, ptr {h0}").unwrap();
        writeln!(
            self.body_ir,
            "  {h1} = getelementptr inbounds {{ ptr, ptr }}, ptr {}, i32 0, i32 1",
            handle.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store ptr {env_ptr}, ptr {h1}").unwrap();
        handle
    }

    pub(crate) fn collect_stmt_idents(stmt: &Stmt, out: &mut HashSet<String>) {
        match &stmt.kind {
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
                Self::collect_expr_idents(e, out)
            }
            StmtKind::Assign { target, value, .. } => {
                match target {
                    AssignTarget::Expr(lhs) => Self::collect_expr_idents(lhs, out),
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            Self::collect_expr_idents(t, out);
                        }
                    }
                    AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                }
                Self::collect_expr_idents(value, out);
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    Self::collect_expr_idents(v, out);
                }
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    Self::collect_expr_idents(c, out);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    Self::collect_expr_idents(c, out);
                }
            }
            StmtKind::While { cond, body, .. } => {
                Self::collect_expr_idents(cond, out);
                for s in body {
                    Self::collect_stmt_idents(s, out);
                }
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                for s in body {
                    Self::collect_stmt_idents(s, out);
                }
            }
            StmtKind::For { iter, body, .. } => {
                Self::collect_expr_idents(iter, out);
                for s in body {
                    Self::collect_stmt_idents(s, out);
                }
            }
        }
    }

    pub(crate) fn collect_expr_idents(expr: &Expr, out: &mut HashSet<String>) {
        match &expr.kind {
            ExprKind::Ident(n) => {
                out.insert(n.clone());
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        Self::collect_expr_idents(e, out);
                    }
                }
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
                for e in es {
                    Self::collect_expr_idents(e, out);
                }
            }
            ExprKind::Unary { expr: inner, .. } => Self::collect_expr_idents(inner, out),
            ExprKind::Binary { left, right, .. } => {
                Self::collect_expr_idents(left, out);
                Self::collect_expr_idents(right, out);
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    Self::collect_expr_idents(s, out);
                }
                if let Some(e) = end {
                    Self::collect_expr_idents(e, out);
                }
            }
            ExprKind::Path { base, .. } | ExprKind::FieldAccess { base, .. } => {
                Self::collect_expr_idents(base, out);
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                Self::collect_expr_idents(callee, out);
                for a in args {
                    Self::collect_expr_idents(&a.value, out);
                }
                if let Some(b) = block {
                    for s in &b.body {
                        Self::collect_stmt_idents(s, out);
                    }
                }
            }
            ExprKind::Index { base, index } => {
                Self::collect_expr_idents(base, out);
                Self::collect_expr_idents(index, out);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        Self::collect_expr_idents(e, out)
                    }
                }
                for s in then_branch {
                    Self::collect_stmt_idents(s, out);
                }
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            Self::collect_expr_idents(e, out)
                        }
                    }
                    for s in b {
                        Self::collect_stmt_idents(s, out);
                    }
                }
                if let Some(eb) = else_branch {
                    for s in eb {
                        Self::collect_stmt_idents(s, out);
                    }
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                Self::collect_expr_idents(scrutinee, out);
                for a in arms {
                    for s in &a.body {
                        Self::collect_stmt_idents(s, out);
                    }
                }
            }
            ExprKind::OrControl { expr: inner, fallback } => {
                Self::collect_expr_idents(inner, out);
                match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                        Self::collect_expr_idents(e, out)
                    }
                    OrFallback::Block(stmts) => {
                        for s in stmts {
                            Self::collect_stmt_idents(s, out);
                        }
                    }
                    _ => {}
                }
            }
            ExprKind::Lambda {
                body, block_body, ..
            } => {
                Self::collect_expr_idents(body, out);
                if let Some(stmts) = block_body {
                    for s in stmts {
                        Self::collect_stmt_idents(s, out);
                    }
                }
            }
            ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
                for s in body {
                    Self::collect_stmt_idents(s, out);
                }
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    for s in &arm.body {
                        Self::collect_stmt_idents(s, out);
                    }
                }
                for s in fallback {
                    Self::collect_stmt_idents(s, out);
                }
            }
            ExprKind::Forall { domain, body, .. } => {
                Self::collect_expr_idents(domain, out);
                Self::collect_expr_idents(body, out);
            }
            ExprKind::StructUpdate { base, updates } => {
                Self::collect_expr_idents(base, out);
                for (_, e) in updates {
                    Self::collect_expr_idents(e, out);
                }
            }
            ExprKind::MapLit(entries) => {
                for (k, v) in entries {
                    Self::collect_expr_idents(k, out);
                    Self::collect_expr_idents(v, out);
                }
            }
            ExprKind::Yield(args) => {
                for a in args {
                    Self::collect_expr_idents(a, out);
                }
            }
            ExprKind::Spread(inner) => Self::collect_expr_idents(inner, out),
            _ => {}
        }
    }

}
