use std::collections::HashSet;
use std::fmt::Write as _;

use demantoid_ast::*;
use demantoid_opt::OptLevel;

use crate::*;

impl LlvmCodegen {
    pub(crate) fn emit_match(&mut self, scrutinee: &Expr, arms: &[MatchArm], fctx: &mut FnEmitCtx) -> Val {
        let prev_exp = fctx.expected_ty.take();
        let has_opt_arm = arms.iter().any(|a| match &a.pattern {
            Pattern::Variant { path, .. } => {
                matches!(path.last().map(|s| s.as_str()), Some("Some" | "None"))
            }
            Pattern::Literal(e) => matches!(e.kind, ExprKind::Nil),
            _ => false,
        });
        let sv = if has_opt_arm {
            if let ExprKind::Ident(name) = &scrutinee.kind {
                if let Some(orig) = fctx.narrowed_option_origins.get(name).cloned() {
                    self.load_slot(&orig)
                } else {
                    self.emit_expr(scrutinee, fctx)
                }
            } else {
                self.emit_expr(scrutinee, fctx)
            }
        } else {
            self.emit_expr(scrutinee, fctx)
        };
        fctx.expected_ty = prev_exp;
        let saved_exp_for_view = fctx.expected_ty.clone();
        if !matches!(saved_exp_for_view, Some(CgTy::DmString))
            && arms.iter().any(|a| self.stmts_tail_is_dmstr(&a.body, fctx))
        {
            fctx.expected_ty = Some(CgTy::DmStr);
        }
        let merge_lbl = self.fresh_lbl("match_end");
        let mut res_slot: Option<LocalSlot> = None;
        let mut any_arm_fell_through = false;
        let has_catch_all = arms
            .iter()
            .any(|a| matches!(a.pattern, Pattern::Wildcard | Pattern::Ident(_)));
        let mut untyped_none_flag: Option<String> = None;
        let mut view_downgrade: Option<(String, LocalSlot)> = None;

        // Hoist tag load ONCE before the arm loop for Option / Result / PayloadEnum
        let hoisted_tag_i8: Option<String> = match &sv.ty {
            CgTy::Option(_) if !sv.ty.is_niche_option() => {
                let ll = sv.ty.llvm_name(self.opts.target);
                Some(self.load_tag_i8(&ll, &sv.reg))
            }
            CgTy::Result(_, _) => {
                let ll = sv.ty.llvm_name(self.opts.target);
                Some(self.load_tag_i8(&ll, &sv.reg))
            }
            _ => None,
        };
        let hoisted_tag_i32: Option<String> = match &sv.ty {
            CgTy::PayloadEnum(ename) => {
                let tgep = self.fresh_tmp();
                let tag = self.fresh_tmp();
                let nuw = if self.opts.opt_level != OptLevel::O0 {
                    " nuw"
                } else {
                    ""
                };
                writeln!(
                    self.body_ir,
                    "  {tgep} = getelementptr inbounds{nuw} %enum.{ename}, ptr {}, i32 0, i32 0",
                    sv.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {tag} = load i32, ptr {tgep}").unwrap();
                Some(tag)
            }
            _ => None,
        };

        if let Some(sw_val) = self.try_emit_match_switch(
            &sv,
            hoisted_tag_i32.as_deref(),
            arms,
            saved_exp_for_view.clone(),
            fctx,
        ) {
            return sw_val;
        }

        for (i, arm) in arms.iter().enumerate() {
            let arm_lbl = self.fresh_lbl(&format!("match_arm{i}"));
            let next_lbl = self.fresh_lbl(&format!("match_next{i}"));

            self.emit_pattern_match_check(
                &arm.pattern,
                &sv,
                hoisted_tag_i8.as_deref(),
                hoisted_tag_i32.as_deref(),
                &next_lbl,
                fctx,
            );
            writeln!(self.body_ir, "  br label %{arm_lbl}").unwrap();

            writeln!(self.body_ir, "{arm_lbl}:").unwrap();
            fctx.terminated = false;
            let mut saved_binds = Vec::new();
            self.bind_runtime_pattern_inner(&arm.pattern, sv.clone(), fctx, &mut saved_binds, true);

            let mut aval = self.emit_branch_stmts(&arm.body, fctx);
            Self::restore_pattern_bindings(fctx, saved_binds);
            if !fctx.terminated {
                if let Some(exp) = fctx.expected_ty.clone() {
                    if !matches!(exp, CgTy::Void)
                        && !matches!(aval.ty, CgTy::Void)
                        && (matches!(exp, CgTy::Option(_) | CgTy::Result(_, _))
                            || matches!(aval.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
                                && matches!(exp, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes))
                    {
                        aval = self.coerce_val(aval, &exp);
                    }
                } else if matches!(aval.ty, CgTy::DmString)
                    && matches!(fctx.ret_ty, CgTy::DmStr | CgTy::DmBytes)
                {
                    aval = self.string_to_str(&aval);
                }
                let is_untyped_none =
                    matches!(&aval.ty, CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Void));
                if is_untyped_none && res_slot.is_none() {
                    let flag = untyped_none_flag.get_or_insert_with(|| {
                        let f = self.fresh_tmp();
                        writeln!(self.entry_allocas, "  {f} = alloca i1").unwrap();
                        writeln!(self.entry_allocas, "  store i1 false, ptr {f}").unwrap();
                        f
                    });
                    writeln!(self.body_ir, "  store i1 true, ptr {flag}").unwrap();
                } else if !matches!(aval.ty, CgTy::Void) {
                    if let Some(ref flag) = untyped_none_flag {
                        writeln!(self.body_ir, "  store i1 false, ptr {flag}").unwrap();
                    }
                    if res_slot.is_none() {
                        let target_ty = if untyped_none_flag.is_some()
                            && !matches!(aval.ty, CgTy::Option(_))
                        {
                            CgTy::Option(Box::new(aval.ty.clone()))
                        } else {
                            aval.ty.clone()
                        };
                        let c = self.coerce_val(aval, &target_ty);
                        res_slot = Some(self.alloc_and_init_slot(&c));
                    } else if let Some(ref rs) = res_slot {
                        if matches!(rs.ty, CgTy::DmString)
                            && matches!(aval.ty, CgTy::DmStr)
                            && !matches!(saved_exp_for_view, Some(CgTy::DmString))
                        {
                            let (vflag, vslot) = view_downgrade.get_or_insert_with(|| {
                                let vf = self.fresh_tmp();
                                writeln!(self.entry_allocas, "  {vf} = alloca i1").unwrap();
                                writeln!(self.entry_allocas, "  store i1 false, ptr {vf}").unwrap();
                                let vs = self.alloc_agg(&CgTy::DmStr);
                                (
                                    vf,
                                    LocalSlot {
                                        ptr: vs.reg,
                                        ty: CgTy::DmStr,
                                    },
                                )
                            });
                            let vslot_ptr = vslot.ptr.clone();
                            let vflag_name = vflag.clone();
                            self.store_into_ptr(&vslot_ptr, &aval);
                            writeln!(self.body_ir, "  store i1 true, ptr {vflag_name}").unwrap();
                        } else {
                            let c = self.coerce_val(aval, &rs.ty);
                            self.store_into_ptr(&rs.ptr, &c);
                            if let Some((ref vflag, _)) = view_downgrade {
                                writeln!(self.body_ir, "  store i1 false, ptr {vflag}").unwrap();
                            }
                        }
                    }
                }
                any_arm_fell_through = true;
                writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();
            }
            fctx.terminated = false;
            writeln!(self.body_ir, "{next_lbl}:").unwrap();
        }

        fctx.expected_ty = saved_exp_for_view;
        if has_catch_all && !any_arm_fell_through {
            writeln!(self.body_ir, "  unreachable").unwrap();
            fctx.terminated = true;
            return Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            };
        }
        writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();
        writeln!(self.body_ir, "{merge_lbl}:").unwrap();
        if let (Some((vflag, vslot)), Some(ref rs)) = (view_downgrade, &res_slot) {
            let fv = self.fresh_tmp();
            let conv_lbl = self.fresh_lbl("match_str_to_view");
            let done_lbl = self.fresh_lbl("match_view_done");
            writeln!(self.body_ir, "  {fv} = load i1, ptr {vflag}").unwrap();
            writeln!(self.body_ir, "  store i1 false, ptr {vflag}").unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {fv}, label %{done_lbl}, label %{conv_lbl}"
            )
            .unwrap();
            writeln!(self.body_ir, "{conv_lbl}:").unwrap();
            self.emit_string_to_str_into(&vslot.ptr, &rs.ptr);
            writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
            writeln!(self.body_ir, "{done_lbl}:").unwrap();
            return self.load_slot(&vslot);
        }
        if let Some(rs) = res_slot {
            if let Some(flag) = untyped_none_flag {
                let fv = self.fresh_tmp();
                let zero_lbl = self.fresh_lbl("match_zero_none");
                let done_lbl = self.fresh_lbl("match_done_none");
                writeln!(self.body_ir, "  {fv} = load i1, ptr {flag}").unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {fv}, label %{zero_lbl}, label %{done_lbl}"
                )
                .unwrap();
                writeln!(self.body_ir, "{zero_lbl}:").unwrap();
                let lt = rs.ty.llvm_name(self.opts.target);
                writeln!(self.body_ir, "  store {lt} zeroinitializer, ptr {}", rs.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                writeln!(self.body_ir, "{done_lbl}:").unwrap();
            }
            self.load_slot(&rs)
        } else if untyped_none_flag.is_some() {
            self.zero_val(&CgTy::Option(Box::new(CgTy::Void)))
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        }
    }

    pub(crate) fn switch_scrutinee_int_info(&self, ty: &CgTy) -> Option<(u32, &'static str)> {
        match ty {
            CgTy::I8 | CgTy::U8 => Some((8, "i8")),
            CgTy::I16 | CgTy::U16 => Some((16, "i16")),
            CgTy::I32 | CgTy::U32 | CgTy::Char | CgTy::Enum(_) | CgTy::PayloadEnum(_) => {
                Some((32, "i32"))
            }
            CgTy::I64 | CgTy::U64 => Some((64, "i64")),
            _ => None,
        }
    }

    pub(crate) fn eval_switch_const_expr(&self, expr: &Expr) -> Option<i128> {
        match &expr.kind {
            ExprKind::IntLit(raw) => parse_int_literal_i128(raw),
            ExprKind::CharLit(c) => Some(*c as i128),
            ExprKind::Unary {
                op: UnaryOp::Neg,
                expr: inner,
            } => self.eval_switch_const_expr(inner)?.checked_neg(),
            ExprKind::Ident(name) => self.consts.get(name).map(|&v| v as i128),
            _ => None,
        }
    }

    pub(crate) fn mask_switch_val(v: i128, bits: u32) -> u64 {
        match bits {
            8 => (v as u8) as u64,
            16 => (v as u16) as u64,
            32 => (v as u32) as u64,
            _ => v as u64,
        }
    }

    pub(crate) fn fmt_switch_val(masked: u64, bits: u32) -> String {
        match bits {
            8 | 16 | 32 => masked.to_string(),
            _ => (masked as i64).to_string(),
        }
    }

    pub(crate) fn extract_match_switch_arm(
        &self,
        pat: &Pattern,
        scrut_ty: &CgTy,
        out: &mut Vec<i128>,
    ) -> Result<bool, ()> {
        match pat {
            Pattern::Wildcard => Ok(true),
            Pattern::Ident(name) => {
                if self.is_const_name(name) {
                    if let Some(&cval) = self.consts.get(name) {
                        out.push(cval as i128);
                        Ok(false)
                    } else {
                        Err(())
                    }
                } else {
                    Ok(true)
                }
            }
            Pattern::Literal(le) => {
                if matches!(le.kind, ExprKind::Nil) {
                    return Err(());
                }
                let v = self.eval_switch_const_expr(le).ok_or(())?;
                out.push(v);
                Ok(false)
            }
            Pattern::Variant { path, args } => {
                let vname = path.last().map(|s| s.as_str()).unwrap_or("");
                match scrut_ty {
                    CgTy::Enum(ename) => {
                        if let Some(&tag) = self.enums.get(ename).and_then(|m| m.get(vname)) {
                            out.push(tag as i128);
                            Ok(false)
                        } else if path.len() == 1 && args.is_empty() {
                            let &cval = self.consts.get(vname).ok_or(())?;
                            out.push(cval as i128);
                            Ok(false)
                        } else {
                            Err(())
                        }
                    }
                    CgTy::PayloadEnum(ename) => {
                        if args.iter().any(|p| self.pattern_needs_match_check(p)) {
                            return Err(());
                        }
                        let &(vtag, _) = self
                            .payload_enums
                            .get(ename)
                            .and_then(|l| l.variants.get(vname))
                            .ok_or(())?;
                        out.push(vtag as i128);
                        Ok(false)
                    }
                    _ => {
                        if path.len() == 1 && args.is_empty() {
                            let &cval = self.consts.get(vname).ok_or(())?;
                            out.push(cval as i128);
                            Ok(false)
                        } else {
                            Err(())
                        }
                    }
                }
            }
            Pattern::Or(pats) => {
                if pats.is_empty() {
                    return Err(());
                }
                for sp in pats {
                    if self.extract_match_switch_arm(sp, scrut_ty, out)? {
                        return Err(());
                    }
                }
                Ok(false)
            }
            Pattern::Range { .. } | Pattern::Tuple(_) => Err(()),
        }
    }

    pub(crate) fn try_emit_match_switch(
        &mut self,
        sv: &Val,
        hoisted_tag_i32: Option<&str>,
        arms: &[MatchArm],
        saved_exp_for_view: Option<CgTy>,
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        let (bits, ll_ty) = self.switch_scrutinee_int_info(&sv.ty)?;
        let scrut_reg = match &sv.ty {
            CgTy::PayloadEnum(_) => hoisted_tag_i32?,
            _ => sv.reg.as_str(),
        };

        let mut seen: HashSet<u64> = HashSet::new();
        let mut switch_cases: Vec<(u64, usize)> = Vec::new();
        let mut arm_has_case: Vec<bool> = vec![false; arms.len()];
        let mut default_arm_idx: Option<usize> = None;

        for (i, arm) in arms.iter().enumerate() {
            if default_arm_idx.is_some() {
                break;
            }
            let mut vals = Vec::new();
            match self.extract_match_switch_arm(&arm.pattern, &sv.ty, &mut vals) {
                Ok(true) => {
                    default_arm_idx = Some(i);
                }
                Ok(false) => {
                    for v in vals {
                        let masked = Self::mask_switch_val(v, bits);
                        if seen.insert(masked) {
                            switch_cases.push((masked, i));
                            arm_has_case[i] = true;
                        }
                    }
                }
                Err(()) => return None,
            }
        }

        if switch_cases.len() < 2 {
            return None;
        }

        let merge_lbl = self.fresh_lbl("match_end");
        let arm_lbls: Vec<String> = (0..arms.len())
            .map(|i| self.fresh_lbl(&format!("match_sw_arm{i}")))
            .collect();
        let default_lbl = match default_arm_idx {
            Some(idx) => arm_lbls[idx].clone(),
            None => merge_lbl.clone(),
        };

        writeln!(
            self.body_ir,
            "  switch {ll_ty} {scrut_reg}, label %{default_lbl} ["
        )
        .unwrap();
        for &(masked, arm_idx) in &switch_cases {
            let vstr = Self::fmt_switch_val(masked, bits);
            writeln!(
                self.body_ir,
                "    {ll_ty} {vstr}, label %{}",
                arm_lbls[arm_idx]
            )
            .unwrap();
        }
        writeln!(self.body_ir, "  ]").unwrap();

        let mut res_slot: Option<LocalSlot> = None;
        let mut any_arm_fell_through = false;
        let mut untyped_none_flag: Option<String> = None;
        let mut view_downgrade: Option<(String, LocalSlot)> = None;

        for (i, arm) in arms.iter().enumerate() {
            let is_default = default_arm_idx == Some(i);
            if !arm_has_case[i] && !is_default {
                continue;
            }
            writeln!(self.body_ir, "{}:", arm_lbls[i]).unwrap();
            fctx.terminated = false;
            let mut saved_binds = Vec::new();
            self.bind_runtime_pattern_inner(&arm.pattern, sv.clone(), fctx, &mut saved_binds, true);

            let mut aval = self.emit_branch_stmts(&arm.body, fctx);
            Self::restore_pattern_bindings(fctx, saved_binds);
            if !fctx.terminated {
                if let Some(exp) = fctx.expected_ty.clone() {
                    if !matches!(exp, CgTy::Void)
                        && !matches!(aval.ty, CgTy::Void)
                        && (matches!(exp, CgTy::Option(_) | CgTy::Result(_, _))
                            || matches!(aval.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
                                && matches!(exp, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes))
                    {
                        aval = self.coerce_val(aval, &exp);
                    }
                } else if matches!(aval.ty, CgTy::DmString)
                    && matches!(fctx.ret_ty, CgTy::DmStr | CgTy::DmBytes)
                {
                    aval = self.string_to_str(&aval);
                }
                let is_untyped_none =
                    matches!(&aval.ty, CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Void));
                if is_untyped_none && res_slot.is_none() {
                    let flag = untyped_none_flag.get_or_insert_with(|| {
                        let f = self.fresh_tmp();
                        writeln!(self.entry_allocas, "  {f} = alloca i1").unwrap();
                        writeln!(self.entry_allocas, "  store i1 false, ptr {f}").unwrap();
                        f
                    });
                    writeln!(self.body_ir, "  store i1 true, ptr {flag}").unwrap();
                } else if !matches!(aval.ty, CgTy::Void) {
                    if let Some(ref flag) = untyped_none_flag {
                        writeln!(self.body_ir, "  store i1 false, ptr {flag}").unwrap();
                    }
                    if res_slot.is_none() {
                        let target_ty = if untyped_none_flag.is_some()
                            && !matches!(aval.ty, CgTy::Option(_))
                        {
                            CgTy::Option(Box::new(aval.ty.clone()))
                        } else {
                            aval.ty.clone()
                        };
                        let c = self.coerce_val(aval, &target_ty);
                        res_slot = Some(self.alloc_and_init_slot(&c));
                    } else if let Some(ref rs) = res_slot {
                        if matches!(rs.ty, CgTy::DmString)
                            && matches!(aval.ty, CgTy::DmStr)
                            && !matches!(saved_exp_for_view, Some(CgTy::DmString))
                        {
                            let (vflag, vslot) = view_downgrade.get_or_insert_with(|| {
                                let vf = self.fresh_tmp();
                                writeln!(self.entry_allocas, "  {vf} = alloca i1").unwrap();
                                writeln!(self.entry_allocas, "  store i1 false, ptr {vf}").unwrap();
                                let vs = self.alloc_agg(&CgTy::DmStr);
                                (
                                    vf,
                                    LocalSlot {
                                        ptr: vs.reg,
                                        ty: CgTy::DmStr,
                                    },
                                )
                            });
                            let vslot_ptr = vslot.ptr.clone();
                            let vflag_name = vflag.clone();
                            self.store_into_ptr(&vslot_ptr, &aval);
                            writeln!(self.body_ir, "  store i1 true, ptr {vflag_name}").unwrap();
                        } else {
                            let c = self.coerce_val(aval, &rs.ty);
                            self.store_into_ptr(&rs.ptr, &c);
                            if let Some((ref vflag, _)) = view_downgrade {
                                writeln!(self.body_ir, "  store i1 false, ptr {vflag}").unwrap();
                            }
                        }
                    }
                }
                any_arm_fell_through = true;
                writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();
            }
        }

        fctx.expected_ty = saved_exp_for_view;
        if default_arm_idx.is_some() && !any_arm_fell_through {
            fctx.terminated = true;
            return Some(Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            });
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{merge_lbl}:").unwrap();
        if let (Some((vflag, vslot)), Some(ref rs)) = (view_downgrade, &res_slot) {
            let fv = self.fresh_tmp();
            let conv_lbl = self.fresh_lbl("match_str_to_view");
            let done_lbl = self.fresh_lbl("match_view_done");
            writeln!(self.body_ir, "  {fv} = load i1, ptr {vflag}").unwrap();
            writeln!(self.body_ir, "  store i1 false, ptr {vflag}").unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {fv}, label %{done_lbl}, label %{conv_lbl}"
            )
            .unwrap();
            writeln!(self.body_ir, "{conv_lbl}:").unwrap();
            self.emit_string_to_str_into(&vslot.ptr, &rs.ptr);
            writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
            writeln!(self.body_ir, "{done_lbl}:").unwrap();
            return Some(self.load_slot(&vslot));
        }
        if let Some(rs) = res_slot {
            if let Some(flag) = untyped_none_flag {
                let fv = self.fresh_tmp();
                let zero_lbl = self.fresh_lbl("match_zero_none");
                let done_lbl = self.fresh_lbl("match_done_none");
                writeln!(self.body_ir, "  {fv} = load i1, ptr {flag}").unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {fv}, label %{zero_lbl}, label %{done_lbl}"
                )
                .unwrap();
                writeln!(self.body_ir, "{zero_lbl}:").unwrap();
                let lt = rs.ty.llvm_name(self.opts.target);
                writeln!(self.body_ir, "  store {lt} zeroinitializer, ptr {}", rs.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                writeln!(self.body_ir, "{done_lbl}:").unwrap();
            }
            Some(self.load_slot(&rs))
        } else if untyped_none_flag.is_some() {
            Some(self.zero_val(&CgTy::Option(Box::new(CgTy::Void))))
        } else {
            Some(Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            })
        }
    }

    pub(crate) fn extract_eq_switch_cases<'a>(&self, expr: &'a Expr, out: &mut Vec<i128>) -> Option<&'a str> {
        match &expr.kind {
            ExprKind::Binary {
                op: BinOp::Eq,
                left,
                right,
            } => {
                if let ExprKind::Ident(var) = &left.kind {
                    if !self.is_const_name(var) {
                        let v = self.eval_switch_const_expr(right)?;
                        out.push(v);
                        return Some(var.as_str());
                    }
                }
                if let ExprKind::Ident(var) = &right.kind {
                    if !self.is_const_name(var) {
                        let v = self.eval_switch_const_expr(left)?;
                        out.push(v);
                        return Some(var.as_str());
                    }
                }
                None
            }
            ExprKind::Binary {
                op: BinOp::Or,
                left,
                right,
            } => {
                let v1 = self.extract_eq_switch_cases(left, out)?;
                let v2 = self.extract_eq_switch_cases(right, out)?;
                if v1 == v2 { Some(v1) } else { None }
            }
            _ => None,
        }
    }

    pub(crate) fn try_emit_if_switch(
        &mut self,
        cond: &IfCond,
        then_branch: &[Stmt],
        elsifs: &[(IfCond, Vec<Stmt>)],
        else_branch: Option<&[Stmt]>,
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        if elsifs.is_empty() {
            return None;
        }
        let IfCond::Expr(first_expr) = cond else {
            return None;
        };
        let mut branch_vals: Vec<Vec<i128>> = Vec::with_capacity(1 + elsifs.len());
        let mut first_vals = Vec::new();
        let scrut_var = self.extract_eq_switch_cases(first_expr, &mut first_vals)?;
        branch_vals.push(first_vals);

        for (ec, _) in elsifs {
            let IfCond::Expr(e) = ec else {
                return None;
            };
            let mut vals = Vec::new();
            let v = self.extract_eq_switch_cases(e, &mut vals)?;
            if v != scrut_var {
                return None;
            }
            branch_vals.push(vals);
        }

        let slot = fctx.locals.get(scrut_var)?.clone();
        if matches!(slot.ty, CgTy::PayloadEnum(_)) {
            return None;
        }
        let (bits, ll_ty) = self.switch_scrutinee_int_info(&slot.ty)?;

        let num_arms = 1 + elsifs.len();
        let mut seen: HashSet<u64> = HashSet::new();
        let mut switch_cases: Vec<(u64, usize)> = Vec::new();
        let mut arm_has_case: Vec<bool> = vec![false; num_arms];
        for (i, vals) in branch_vals.iter().enumerate() {
            for &v in vals {
                let masked = Self::mask_switch_val(v, bits);
                if seen.insert(masked) {
                    switch_cases.push((masked, i));
                    arm_has_case[i] = true;
                }
            }
        }

        if switch_cases.len() < 3 {
            return None;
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

        let sv = self.load_slot(&slot);
        let merge_lbl = self.fresh_lbl("if_sw_merge");
        let arm_lbls: Vec<String> = (0..num_arms)
            .map(|i| self.fresh_lbl(&format!("if_sw_arm{i}")))
            .collect();
        let else_lbl = else_branch.map(|_| self.fresh_lbl("if_sw_else"));
        let default_lbl = else_lbl.clone().unwrap_or_else(|| merge_lbl.clone());

        writeln!(
            self.body_ir,
            "  switch {ll_ty} {}, label %{default_lbl} [",
            sv.reg
        )
        .unwrap();
        for &(masked, arm_idx) in &switch_cases {
            let vstr = Self::fmt_switch_val(masked, bits);
            writeln!(
                self.body_ir,
                "    {ll_ty} {vstr}, label %{}",
                arm_lbls[arm_idx]
            )
            .unwrap();
        }
        writeln!(self.body_ir, "  ]").unwrap();

        let mut res_slot: Option<LocalSlot> = None;
        let mut any_arm_fell_through = false;
        let mut untyped_none_flag: Option<String> = None;

        let mut emit_arm_body = |this: &mut Self, stmts: &[Stmt], fctx: &mut FnEmitCtx| {
            fctx.terminated = false;
            let mut aval = this.emit_branch_stmts(stmts, fctx);
            if !fctx.terminated {
                if let Some(exp) = fctx.expected_ty.clone() {
                    if !matches!(exp, CgTy::Void)
                        && !matches!(aval.ty, CgTy::Void)
                        && (matches!(exp, CgTy::Option(_) | CgTy::Result(_, _))
                            || matches!(aval.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
                                && matches!(exp, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes))
                    {
                        aval = this.coerce_val(aval, &exp);
                    }
                } else if matches!(aval.ty, CgTy::DmString)
                    && matches!(fctx.ret_ty, CgTy::DmStr | CgTy::DmBytes)
                {
                    aval = this.string_to_str(&aval);
                } else if matches!(aval.ty, CgTy::DmStr | CgTy::DmBytes)
                    && matches!(fctx.ret_ty, CgTy::DmString)
                {
                    aval = this.coerce_val(aval, &CgTy::DmString);
                }
                let is_untyped_none =
                    matches!(&aval.ty, CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Void));
                if is_untyped_none && res_slot.is_none() {
                    let flag = untyped_none_flag.get_or_insert_with(|| {
                        let f = this.fresh_tmp();
                        writeln!(this.entry_allocas, "  {f} = alloca i1").unwrap();
                        writeln!(this.entry_allocas, "  store i1 false, ptr {f}").unwrap();
                        f
                    });
                    writeln!(this.body_ir, "  store i1 true, ptr {flag}").unwrap();
                } else if !matches!(aval.ty, CgTy::Void) {
                    if let Some(ref flag) = untyped_none_flag {
                        writeln!(this.body_ir, "  store i1 false, ptr {flag}").unwrap();
                    }
                    if res_slot.is_none() {
                        let target_ty = if untyped_none_flag.is_some()
                            && !matches!(aval.ty, CgTy::Option(_))
                        {
                            CgTy::Option(Box::new(aval.ty.clone()))
                        } else {
                            aval.ty.clone()
                        };
                        let c = this.coerce_val(aval, &target_ty);
                        res_slot = Some(this.alloc_and_init_slot(&c));
                    } else if let Some(ref rs) = res_slot {
                        let c = this.coerce_val(aval, &rs.ty);
                        this.store_into_ptr(&rs.ptr, &c);
                    }
                }
                any_arm_fell_through = true;
                writeln!(this.body_ir, "  br label %{merge_lbl}").unwrap();
            }
        };

        for (i, arm_lbl) in arm_lbls.iter().enumerate() {
            if !arm_has_case[i] {
                continue;
            }
            writeln!(self.body_ir, "{arm_lbl}:").unwrap();
            let stmts: &[Stmt] = if i == 0 { then_branch } else { &elsifs[i - 1].1 };
            emit_arm_body(self, stmts, fctx);
        }
        if let (Some(eb), Some(elbl)) = (else_branch, else_lbl) {
            writeln!(self.body_ir, "{elbl}:").unwrap();
            emit_arm_body(self, eb, fctx);
        }

        fctx.expected_ty = saved_exp_for_view;
        if else_branch.is_some() && !any_arm_fell_through {
            fctx.terminated = true;
            return Some(Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            });
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{merge_lbl}:").unwrap();
        if let Some(rs) = res_slot {
            if let Some(flag) = untyped_none_flag {
                let fv = self.fresh_tmp();
                let zero_lbl = self.fresh_lbl("if_sw_zero_none");
                let done_lbl = self.fresh_lbl("if_sw_done_none");
                writeln!(self.body_ir, "  {fv} = load i1, ptr {flag}").unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {fv}, label %{zero_lbl}, label %{done_lbl}"
                )
                .unwrap();
                writeln!(self.body_ir, "{zero_lbl}:").unwrap();
                let lt = rs.ty.llvm_name(self.opts.target);
                writeln!(self.body_ir, "  store {lt} zeroinitializer, ptr {}", rs.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                writeln!(self.body_ir, "{done_lbl}:").unwrap();
            }
            Some(self.load_slot(&rs))
        } else if untyped_none_flag.is_some() {
            Some(self.zero_val(&CgTy::Option(Box::new(CgTy::Void))))
        } else {
            Some(Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            })
        }
    }

    /// Recursively checks whether `val` matches `pat`. On mismatch, branches to `fail_lbl`;
    /// on match, falls through in a live basic block.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn emit_pattern_match_check(
        &mut self,
        pat: &Pattern,
        val: &Val,
        hoisted_tag_i8: Option<&str>,
        hoisted_tag_i32: Option<&str>,
        fail_lbl: &str,
        fctx: &mut FnEmitCtx,
    ) {
        match pat {
            Pattern::Wildcard => {}
            Pattern::Ident(name) => {
                if let Some(cv) = self.emit_const_ident_val(name, fctx) {
                    let ok_lbl = self.fresh_lbl("pat_const_ok");
                    let cmp = self.emit_val_eq(val.clone(), cv, fctx);
                    writeln!(
                        self.body_ir,
                        "  br i1 {}, label %{ok_lbl}, label %{fail_lbl}",
                        cmp.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                }
            }
            Pattern::Literal(le) => {
                let ok_lbl = self.fresh_lbl("pat_ok");
                if matches!(le.kind, ExprKind::Nil) {
                    if let CgTy::Option(_) = &val.ty {
                        let cmp = if val.ty.is_niche_option() {
                            self.emit_option_is_none(val).reg
                        } else {
                            let tag = if let Some(t) = hoisted_tag_i8 {
                                t.to_string()
                            } else {
                                let ll = val.ty.llvm_name(self.opts.target);
                                self.load_tag_i8(&ll, &val.reg)
                            };
                            let c = self.fresh_tmp();
                            writeln!(self.body_ir, "  {c} = icmp eq i8 {tag}, 0").unwrap();
                            c
                        };
                        writeln!(
                            self.body_ir,
                            "  br i1 {cmp}, label %{ok_lbl}, label %{fail_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    } else {
                        writeln!(self.body_ir, "  br label %{fail_lbl}").unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    }
                } else {
                    let lv = self.emit_expr(le, fctx);
                    let cmp = self.emit_val_eq(val.clone(), lv, fctx);
                    writeln!(
                        self.body_ir,
                        "  br i1 {}, label %{ok_lbl}, label %{fail_lbl}",
                        cmp.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                }
            }
            Pattern::Range {
                start,
                end,
                inclusive,
            } => {
                let ok_lbl = self.fresh_lbl("pat_rng_ok");
                self.emit_pattern_range_branch(
                    val, start, end, *inclusive, &ok_lbl, fail_lbl, fctx,
                );
                writeln!(self.body_ir, "{ok_lbl}:").unwrap();
            }
            Pattern::Tuple(subpats) => {
                if let CgTy::Tuple(elems) = val.ty.clone() {
                    let lt = val.ty.llvm_name(self.opts.target);
                    for (idx, (sp, ety)) in subpats.iter().zip(elems.iter()).enumerate() {
                        if !self.pattern_needs_match_check(sp) {
                            continue;
                        }
                        let ev = self.load_agg_field(&lt, &val.reg, idx, ety);
                        self.emit_pattern_match_check(sp, &ev, None, None, fail_lbl, fctx);
                    }
                }
            }
            Pattern::Variant { path, args } => {
                let vname = path.last().map(|s| s.as_str()).unwrap_or("");
                if path.len() == 1 && args.is_empty() {
                    let is_ty_variant = match &val.ty {
                        CgTy::Option(_) => vname == "None",
                        CgTy::Result(_, _) => matches!(vname, "Ok" | "Err"),
                        CgTy::Enum(ename) => {
                            self.enums.get(ename).is_some_and(|m| m.contains_key(vname))
                        }
                        CgTy::PayloadEnum(ename) => self
                            .payload_enums
                            .get(ename)
                            .is_some_and(|l| l.variants.contains_key(vname)),
                        _ => false,
                    };
                    if !is_ty_variant {
                        if let Some(cv) = self.emit_const_ident_val(vname, fctx) {
                            let ok_lbl = self.fresh_lbl("pat_const_ok");
                            let cmp = self.emit_val_eq(val.clone(), cv, fctx);
                            writeln!(
                                self.body_ir,
                                "  br i1 {}, label %{ok_lbl}, label %{fail_lbl}",
                                cmp.reg
                            )
                            .unwrap();
                            writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                            return;
                        }
                    }
                }
                match val.ty.clone() {
                    CgTy::Option(inner) => {
                        let cmp = if val.ty.is_niche_option() {
                            if vname == "Some" {
                                self.emit_option_is_some(val).reg
                            } else {
                                self.emit_option_is_none(val).reg
                            }
                        } else {
                            let tag = if let Some(t) = hoisted_tag_i8 {
                                t.to_string()
                            } else {
                                let ll = val.ty.llvm_name(self.opts.target);
                                self.load_tag_i8(&ll, &val.reg)
                            };
                            let expected_tag = if vname == "Some" { 1 } else { 0 };
                            let c = self.fresh_tmp();
                            writeln!(self.body_ir, "  {c} = icmp eq i8 {tag}, {expected_tag}")
                                .unwrap();
                            c
                        };
                        let ok_lbl = self.fresh_lbl("pat_opt_ok");
                        writeln!(
                            self.body_ir,
                            "  br i1 {cmp}, label %{ok_lbl}, label %{fail_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                        if vname == "Some" {
                            if let Some(p0) = args.first() {
                                if self.pattern_needs_match_check(p0) {
                                    let pv = self.emit_option_payload(val, &inner);
                                    self.emit_pattern_match_check(
                                        p0, &pv, None, None, fail_lbl, fctx,
                                    );
                                }
                            }
                        }
                    }
                    CgTy::Result(ok, err) => {
                        let tag = if let Some(t) = hoisted_tag_i8 {
                            t.to_string()
                        } else {
                            let ll = val.ty.llvm_name(self.opts.target);
                            self.load_tag_i8(&ll, &val.reg)
                        };
                        let expected_tag = if vname == "Ok" { 1 } else { 0 };
                        let ok_lbl = self.fresh_lbl("pat_res_ok");
                        let cmp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {cmp} = icmp eq i8 {tag}, {expected_tag}")
                            .unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {cmp}, label %{ok_lbl}, label %{fail_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                        if let Some(p0) = args.first() {
                            if self.pattern_needs_match_check(p0) {
                                let res_ll = val.ty.llvm_name(self.opts.target);
                                let pv = if vname == "Ok" {
                                    self.load_agg_field(&res_ll, &val.reg, 1, &ok)
                                } else {
                                    self.load_agg_field(&res_ll, &val.reg, 1, &err)
                                };
                                self.emit_pattern_match_check(p0, &pv, None, None, fail_lbl, fctx);
                            }
                        }
                    }
                    CgTy::PayloadEnum(ename) => {
                        let (vtag, ftys) = self
                            .payload_enums
                            .get(&ename)
                            .and_then(|l| l.variants.get(vname))
                            .cloned()
                            .unwrap_or((0, Vec::new()));
                        let tag = if let Some(t) = hoisted_tag_i32 {
                            t.to_string()
                        } else {
                            let tgep = self.fresh_tmp();
                            let t = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {tgep} = getelementptr inbounds %enum.{ename}, ptr {}, i32 0, i32 0",
                                val.reg
                            )
                            .unwrap();
                            writeln!(self.body_ir, "  {t} = load i32, ptr {tgep}").unwrap();
                            t
                        };
                        let ok_lbl = self.fresh_lbl("pat_pe_ok");
                        let cmp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {cmp} = icmp eq i32 {tag}, {vtag}").unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {cmp}, label %{ok_lbl}, label %{fail_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                        let needs_nested = args
                            .iter()
                            .any(|p| self.pattern_needs_match_check(p));
                        if needs_nested && !ftys.is_empty() {
                            let tup_ty = CgTy::Tuple(ftys.clone());
                            let tup_slot = self.alloc_agg(&tup_ty);
                            let pgep = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {pgep} = getelementptr inbounds %enum.{ename}, ptr {}, i32 0, i32 1",
                                val.reg
                            )
                            .unwrap();
                            self.emit_memcpy(&tup_slot.reg, &pgep, &tup_ty);
                            let tup_ll = tup_ty.llvm_name(self.opts.target);
                            for (idx, (sp, fty)) in args.iter().zip(ftys.iter()).enumerate() {
                                if !self.pattern_needs_match_check(sp) {
                                    continue;
                                }
                                let fv = self.load_agg_field(&tup_ll, &tup_slot.reg, idx, fty);
                                self.emit_pattern_match_check(sp, &fv, None, None, fail_lbl, fctx);
                            }
                        }
                    }
                    CgTy::Enum(ename) => {
                        let tag = self
                            .enums
                            .get(&ename)
                            .and_then(|m| m.get(vname))
                            .copied()
                            .unwrap_or(0);
                        let ok_lbl = self.fresh_lbl("pat_en_ok");
                        let cmp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {cmp} = icmp eq i32 {}, {tag}", val.reg).unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {cmp}, label %{ok_lbl}, label %{fail_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    }
                    _ => {}
                }
            }
            Pattern::Or(pats) => {
                let ok_lbl = self.fresh_lbl("pat_or_ok");
                if pats.is_empty() {
                    writeln!(self.body_ir, "  br label %{fail_lbl}").unwrap();
                } else {
                    for (idx, subpat) in pats.iter().enumerate() {
                        let sub_fail = if idx + 1 == pats.len() {
                            fail_lbl.to_string()
                        } else {
                            self.fresh_lbl("pat_or_next")
                        };
                        self.emit_pattern_match_check(
                            subpat,
                            val,
                            hoisted_tag_i8,
                            hoisted_tag_i32,
                            &sub_fail,
                            fctx,
                        );
                        writeln!(self.body_ir, "  br label %{ok_lbl}").unwrap();
                        if idx + 1 < pats.len() {
                            writeln!(self.body_ir, "{sub_fail}:").unwrap();
                        }
                    }
                }
                writeln!(self.body_ir, "{ok_lbl}:").unwrap();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn emit_pattern_range_branch(
        &mut self,
        sv: &Val,
        start: &Expr,
        end: &Expr,
        inclusive: bool,
        arm_lbl: &str,
        next_lbl: &str,
        fctx: &mut FnEmitCtx,
    ) {
        let lo = self.emit_expr(start, fctx);
        let hi = self.emit_expr(end, fctx);
        let c1 = self.emit_binop(BinOp::Ge, sv.clone(), lo);
        let c2 = self.emit_binop(if inclusive { BinOp::Le } else { BinOp::Lt }, sv.clone(), hi);
        let both = self.emit_binop(BinOp::And, c1, c2);
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{arm_lbl}, label %{next_lbl}",
            both.reg
        )
        .unwrap();
    }

}
