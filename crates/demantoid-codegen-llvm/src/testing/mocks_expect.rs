use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use demantoid_ast::*;
use demantoid_typeck::mock_target_hash;

use super::MockHandleCgInfo;
use crate::{CgTy, FnEmitCtx, LlvmCodegen, LocalSlot, Val};

impl LlvmCodegen {

    // ========================================================================
    // 6. Mock Builder, Trait Double, Ambient RSpec & Unified `expect` Codegen
    // ========================================================================

    pub(crate) fn try_emit_testing_call(
        &mut self,
        callee: &Expr,
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        // A. Top-level / direct DSL calls (never shadow user-defined functions in the current module!)
        if let ExprKind::Ident(fname) = &callee.kind {
            if !fctx.locals.contains_key(fname) && !self.local_user_fns.contains(fname) {
                match fname.as_str() {
                    "allow" | "expect_call" | "expect_no_call" | "spy" => {
                        let kind_code = match fname.as_str() {
                            "expect_call" => 1,
                            "expect_no_call" => 2,
                            "spy" => 3,
                            _ => 0,
                        };
                        return Some(self.emit_mock_rule_create(&args[0].value, kind_code, fctx));
                    }

                    "mock" => {
                        let trait_name = self.resolve_type_expr_ident(&args[0].value, Some(fctx))?;
                        let mock_struct = format!("__DmMock_{trait_name}");
                        let id_reg = self.fresh_tmp();
                        writeln!(self.body_ir, "  {id_reg} = call i64 @dm_mock_next_instance_id()")
                            .unwrap();
                        let sty = CgTy::Struct(mock_struct.clone());
                        let out = self.zero_val(&sty);
                        let gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {gep} = getelementptr inbounds %struct.{mock_struct}, ptr {}, i32 0, i32 0",
                            out.reg
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  store i64 {id_reg}, ptr {gep}").unwrap();

                        if let Some(blk) = block {
                            let prev_builders = fctx.mock_builders.clone();
                            let saved_locals = fctx.locals.clone();
                            let saved_narrowed = fctx.narrowed_option_origins.clone();
                            if let Some(p0) = blk.params.first() {
                                fctx.mock_builders
                                    .insert(p0.clone(), (trait_name.clone(), id_reg));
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
                            fctx.narrowed_option_origins = saved_narrowed;
                            fctx.mock_builders = prev_builders;
                        }
                        return Some(out);
                    }

                    "with_mocks" => {
                        let sid = self.fresh_tmp();
                        writeln!(self.body_ir, "  {sid} = call i64 @dm_mock_scope_enter()")
                            .unwrap();
                        if let Some(blk) = block {
                            let saved_locals = fctx.locals.clone();
                            let saved_narrowed = fctx.narrowed_option_origins.clone();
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
                            fctx.narrowed_option_origins = saved_narrowed;
                        }
                        let _ok = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {_ok} = call i32 @dm_mock_scope_exit(i64 {sid})"
                        )
                        .unwrap();
                        return Some(Val {
                            reg: "0".to_string(),
                            ty: CgTy::Void,
                        });
                    }

                    "in_order" => {
                        writeln!(self.body_ir, "  call void @dm_mock_set_in_order(i32 1)")
                            .unwrap();
                        if let Some(blk) = block {
                            let saved_locals = fctx.locals.clone();
                            let saved_narrowed = fctx.narrowed_option_origins.clone();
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
                            fctx.narrowed_option_origins = saved_narrowed;
                        }
                        writeln!(self.body_ir, "  call void @dm_mock_set_in_order(i32 0)")
                            .unwrap();
                        return Some(Val {
                            reg: "0".to_string(),
                            ty: CgTy::Void,
                        });
                    }

                    // Ambient RSpec DSL (`describe`, `context`, `it`, `xit`, `pending`, hooks)
                    "describe" | "context" => {
                        // If 1-param block `do |mut s|`, let std.test's `describe` handle it!
                        if block.is_some_and(|b| !b.params.is_empty()) {
                            return None;
                        }
                        let name_v = self.emit_expr(&args[0].value, fctx);
                        let name_s = self.coerce_val(name_v, &CgTy::DmStr);
                        writeln!(
                            self.body_ir,
                            "  call void @dm_spec_enter_group(ptr {})",
                            name_s.reg
                        )
                        .unwrap();
                        if let Some(blk) = block {
                            let saved_locals = fctx.locals.clone();
                            let saved_narrowed = fctx.narrowed_option_origins.clone();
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
                            fctx.narrowed_option_origins = saved_narrowed;
                        }
                        let auto_fin = if fname == "describe" { 1 } else { 0 };
                        writeln!(
                            self.body_ir,
                            "  call void @dm_spec_exit_group(i32 {auto_fin})"
                        )
                        .unwrap();
                        return Some(Val {
                            reg: "0".to_string(),
                            ty: CgTy::Void,
                        });
                    }

                    "it" => {
                        let name_v = self.emit_expr(&args[0].value, fctx);
                        let name_s = self.coerce_val(name_v, &CgTy::DmStr);
                        let run = self.fresh_tmp();
                        let cond = self.fresh_tmp();
                        let lbl_run = self.fresh_lbl("spec_it_run");
                        let lbl_end = self.fresh_lbl("spec_it_end");
                        writeln!(
                            self.body_ir,
                            "  {run} = call i32 @dm_spec_begin_example(ptr {})",
                            name_s.reg
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  {cond} = icmp ne i32 {run}, 0").unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {cond}, label %{lbl_run}, label %{lbl_end}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{lbl_run}:").unwrap();
                        if let Some(blk) = block {
                            let saved_locals = fctx.locals.clone();
                            let saved_narrowed = fctx.narrowed_option_origins.clone();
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
                            fctx.narrowed_option_origins = saved_narrowed;
                        }
                        writeln!(self.body_ir, "  call void @dm_spec_end_example()").unwrap();
                        writeln!(self.body_ir, "  br label %{lbl_end}").unwrap();
                        writeln!(self.body_ir, "{lbl_end}:").unwrap();
                        fctx.terminated = false;
                        return Some(Val {
                            reg: "0".to_string(),
                            ty: CgTy::Void,
                        });
                    }

                    "xit" | "pending" => {
                        let name_v = self.emit_expr(&args[0].value, fctx);
                        let name_s = self.coerce_val(name_v, &CgTy::DmStr);
                        writeln!(
                            self.body_ir,
                            "  call void @dm_spec_pending(ptr {})",
                            name_s.reg
                        )
                        .unwrap();
                        return Some(Val {
                            reg: "0".to_string(),
                            ty: CgTy::Void,
                        });
                    }

                    "before_all" | "after_all" | "before_each" | "after_each" => {
                        let kind = match fname.as_str() {
                            "before_all" => 0,
                            "after_all" => 1,
                            "before_each" => 2,
                            _ => 3,
                        };
                        if let Some(blk) = block {
                            let dummy = Expr {
                                kind: ExprKind::Nil,
                                span: blk.span,
                            };
                            let prev = fctx.expected_ty.replace(CgTy::Fn {
                                params: vec![],
                                ret: Box::new(CgTy::Void),
                            });
                            let lam = self.emit_lambda(&[], &[], None, &dummy, Some(&blk.body), fctx);
                            fctx.expected_ty = prev;
                            writeln!(
                                self.body_ir,
                                "  call void @dm_spec_register_hook(i32 {kind}, ptr {})",
                                lam.reg
                            )
                            .unwrap();
                        }
                        return Some(Val {
                            reg: "0".to_string(),
                            ty: CgTy::Void,
                        });
                    }

                    "expect" => {
                        let v = self.emit_expr(&args[0].value, fctx);
                        return Some(Val {
                            reg: v.reg,
                            ty: CgTy::Expectation(Box::new(v.ty)),
                        });
                    }

                    _ => {}
                }
            }
        }

        // B. TraitMockBuilder calls: `m.allow(:method)`, `m.expect(:method)`, `m.expect_no_call(:method)`
        if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
            if let ExprKind::Ident(bname) = &base.kind {
                if let Some((trait_name, inst_id_reg)) = fctx.mock_builders.get(bname).cloned() {
                    if matches!(field.as_str(), "allow" | "expect" | "expect_no_call" | "spy") {
                        let mname = match &args[0].value.kind {
                            ExprKind::Symbol(s) | ExprKind::StringLit(s) => s.clone(),
                            _ => return None,
                        };
                        let mock_struct = format!("__DmMock_{trait_name}");
                        let key = format!("inst::{mock_struct}::{mname}");
                        let display = format!("Mock({trait_name})#{mname}");
                        let mmeta = self
                            .method_metas
                            .get(&(mock_struct.clone(), mname.clone()))
                            .cloned()?;
                        let kind_code = match field.as_str() {
                            "expect" => 1,
                            "expect_no_call" => 2,
                            "spy" => 3,
                            _ => 0,
                        };
                        let hash = mock_target_hash(&key);
                        let name_s = self.emit_const_dmstr(&display);
                        let rule_id = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {rule_id} = call i64 @dm_mock_rule_new(i64 {hash}, ptr {}, i64 {inst_id_reg}, i32 {kind_code})",
                            name_s.reg
                        )
                        .unwrap();
                        return Some(Val {
                            reg: rule_id,
                            ty: CgTy::MockHandle(Box::new(MockHandleCgInfo {
                                target_key: key,
                                self_ty: Some(CgTy::Struct(mock_struct)),
                                param_tys: mmeta.params.into_iter().map(|(_, _, t)| t).collect(),
                                ret_ty: mmeta.ret,
                            })),
                        });
                    }
                }
            }
        }

        None
    }

    pub(crate) fn emit_mock_rule_create(&mut self, target: &Expr, kind_code: i32, fctx: &mut FnEmitCtx) -> Val {
        let (target_key, display_name, inst_id_reg, self_ty, param_tys, ret_ty) =
            self.resolve_mock_target_cg(target, fctx);
        let hash = mock_target_hash(&target_key);
        let name_s = self.emit_const_dmstr(&display_name);
        let rule_id = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {rule_id} = call i64 @dm_mock_rule_new(i64 {hash}, ptr {}, i64 {inst_id_reg}, i32 {kind_code})",
            name_s.reg
        )
        .unwrap();
        Val {
            reg: rule_id,
            ty: CgTy::MockHandle(Box::new(MockHandleCgInfo {
                target_key,
                self_ty,
                param_tys,
                ret_ty,
            })),
        }
    }

    pub(crate) fn resolve_mock_target_cg(
        &mut self,
        target: &Expr,
        fctx: &mut FnEmitCtx,
    ) -> (String, String, String, Option<CgTy>, Vec<CgTy>, CgTy) {
        match &target.kind {
            // Case 3: `Type#method`
            ExprKind::MethodRef { receiver, method } => {
                let tname = self
                    .resolve_type_expr_ident(receiver, Some(fctx))
                    .unwrap_or_default();
                let key = format!("inst::{tname}::{method}");
                let display = format!("{tname}#{method}");
                let meta = self.method_metas.get(&(tname.clone(), method.clone())).cloned();
                let (params, ret) = meta
                    .map(|m| (m.params.into_iter().map(|(_, _, t)| t).collect(), m.ret))
                    .unwrap_or_else(|| (vec![], CgTy::Void));
                let sty = self.owner_cgty(&tname);
                (key, display, "0".to_string(), Some(sty), params, ret)
            }
            // Cases 1b, 1c, 2, 4: `a.b`
            ExprKind::FieldAccess { base, field, .. } => {
                if let ExprKind::Ident(bname) = &base.kind {
                    // Case 4: concrete local variable `bus_a.ecam_read`
                    if let Some(slot) = fctx.locals.get(bname).cloned() {
                        if let CgTy::Struct(sname) = &slot.ty {
                            let key = format!("inst::{sname}::{field}");
                            let display = format!("{bname}.{field}");
                            let meta = self
                                .method_metas
                                .get(&(sname.clone(), field.clone()))
                                .cloned();
                            let (params, ret) = meta
                                .map(|m| (m.params.into_iter().map(|(_, _, t)| t).collect(), m.ret))
                                .unwrap_or_else(|| (vec![], CgTy::Void));
                            // Lazily assign non-zero `__dm_mock_id` (or `ptrtoint` for `#[repr(C)]`)
                            let inst_id = if let Some(layout) = self.structs.get(sname).cloned() {
                                if let Some(id_idx) =
                                    layout.fields.iter().position(|(n, _)| n == "__dm_mock_id")
                                {
                                    let lidx = layout.llvm_field_idx(id_idx);
                                    let gep = self.fresh_tmp();
                                    let cur = self.fresh_tmp();
                                    let is_z = self.fresh_tmp();
                                    let lbl_alloc = self.fresh_lbl("mock_id_alloc");
                                    let lbl_have = self.fresh_lbl("mock_id_have");
                                    writeln!(
                                        self.body_ir,
                                        "  {gep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {lidx}",
                                        slot.ptr
                                    )
                                    .unwrap();
                                    writeln!(self.body_ir, "  {cur} = load i64, ptr {gep}").unwrap();
                                    writeln!(self.body_ir, "  {is_z} = icmp eq i64 {cur}, 0")
                                        .unwrap();
                                    writeln!(
                                        self.body_ir,
                                        "  br i1 {is_z}, label %{lbl_alloc}, label %{lbl_have}"
                                    )
                                    .unwrap();
                                    writeln!(self.body_ir, "{lbl_alloc}:").unwrap();
                                    let fresh = self.fresh_tmp();
                                    writeln!(
                                        self.body_ir,
                                        "  {fresh} = call i64 @dm_mock_next_instance_id()"
                                    )
                                    .unwrap();
                                    writeln!(self.body_ir, "  store i64 {fresh}, ptr {gep}")
                                        .unwrap();
                                    writeln!(self.body_ir, "  br label %{lbl_have}").unwrap();
                                    writeln!(self.body_ir, "{lbl_have}:").unwrap();
                                    let final_id = self.fresh_tmp();
                                    writeln!(self.body_ir, "  {final_id} = load i64, ptr {gep}")
                                        .unwrap();
                                    final_id
                                } else {
                                    let p = self.fresh_tmp();
                                    writeln!(
                                        self.body_ir,
                                        "  {p} = ptrtoint ptr {} to i64",
                                        slot.ptr
                                    )
                                    .unwrap();
                                    p
                                }
                            } else {
                                "0".to_string()
                            };
                            return (
                                key,
                                display,
                                inst_id,
                                Some(slot.ty.clone()),
                                params,
                                ret,
                            );
                        }
                    }

                    // Case 1c: extern_spec lib (`kvm_abi.open_rw`)
                    if let Some(emeta) = self
                        .extern_fns
                        .get(&(bname.clone(), field.clone()))
                        .cloned()
                    {
                        let key = format!("mod::{bname}::{field}");
                        let display = format!("{bname}.{field}");
                        let params = emeta.params.into_iter().map(|(_, _, t)| t).collect();
                        return (key, display, "0".to_string(), None, params, emeta.ret);
                    }

                    // Case 1b: imported module alias (`mod_alias.fn`)
                    if let Some(canon_mod) = self.import_aliases.get(bname).cloned() {
                        if let Some(mmeta) = self
                            .module_fn_metas
                            .get(&(canon_mod.clone(), field.clone()))
                            .cloned()
                        {
                            let key = format!("mod::{canon_mod}::{field}");
                            let display = format!("{bname}.{field}");
                            let params = mmeta.params.into_iter().map(|(_, _, t)| t).collect();
                            return (key, display, "0".to_string(), None, params, mmeta.ret);
                        }
                    }

                    // Case 2a: Clock.* builtins
                    if bname == "Clock" && matches!(field.as_str(), "monotonic_ns" | "now_ms") {
                        return (
                            format!("static::Clock::{field}"),
                            format!("Clock.{field}"),
                            "0".to_string(),
                            None,
                            vec![],
                            CgTy::I64,
                        );
                    }

                    // Case 2b: Static/associated method on struct/enum (`KvmSystem.open`)
                    if let Some(mmeta) = self
                        .method_metas
                        .get(&(bname.clone(), field.clone()))
                        .cloned()
                    {
                        let key = format!("static::{bname}::{field}");
                        let display = format!("{bname}.{field}");
                        let params = mmeta.params.into_iter().map(|(_, _, t)| t).collect();
                        return (key, display, "0".to_string(), None, params, mmeta.ret);
                    }

                    // Case 1d: Direct module name
                    if let Some(mmeta) = self
                        .module_fn_metas
                        .get(&(bname.clone(), field.clone()))
                        .cloned()
                    {
                        let key = format!("mod::{bname}::{field}");
                        let display = format!("{bname}.{field}");
                        let params = mmeta.params.into_iter().map(|(_, _, t)| t).collect();
                        return (key, display, "0".to_string(), None, params, mmeta.ret);
                    }
                }
                ("unknown".to_string(), "unknown".to_string(), "0".to_string(), None, vec![], CgTy::Void)
            }
            // Case 1a: Global / top-level fn
            ExprKind::Ident(fname) => {
                let key = format!("fn::{fname}");
                let (params, ret) = self
                    .fn_metas
                    .get(fname)
                    .cloned()
                    .map(|m| (m.params.into_iter().map(|(_, _, t)| t).collect(), m.ret))
                    .unwrap_or_else(|| (vec![], CgTy::Void));
                (key, fname.clone(), "0".to_string(), None, params, ret)
            }
            _ => ("unknown".to_string(), "unknown".to_string(), "0".to_string(), None, vec![], CgTy::Void),
        }
    }

    // ========================================================================
    // 7. Fluent Methods on `CgTy::MockHandle` & Unified `CgTy::Expectation`
    // ========================================================================

    pub(crate) fn emit_mock_handle_method(
        &mut self,
        bval: Val,
        info: MockHandleCgInfo,
        field: &str,
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let rule_id = bval.reg.clone();
        let sz = self.opts.target.size_ty();

        match field {
            "once" => {
                let _r = self.fresh_tmp();
                writeln!(self.body_ir, "  {_r} = call i64 @dm_mock_rule_set_exact(i64 {rule_id}, i64 1)").unwrap();
            }
            "twice" => {
                let _r = self.fresh_tmp();
                writeln!(self.body_ir, "  {_r} = call i64 @dm_mock_rule_set_exact(i64 {rule_id}, i64 2)").unwrap();
            }
            "never" => {
                let _r = self.fresh_tmp();
                writeln!(self.body_ir, "  {_r} = call i64 @dm_mock_rule_set_exact(i64 {rule_id}, i64 0)").unwrap();
            }
            "ordered" => {
                let _r = self.fresh_tmp();
                writeln!(self.body_ir, "  {_r} = call i64 @dm_mock_rule_set_ordered(i64 {rule_id})").unwrap();
            }
            "and_call_original" => {
                let _r = self.fresh_tmp();
                writeln!(self.body_ir, "  {_r} = call i64 @dm_mock_rule_set_call_original(i64 {rule_id})").unwrap();
            }
            "exactly" | "at_least" | "at_most" => {
                let v = self.emit_expr(&args[0].value, fctx);
                let n = self.coerce_val(v, &CgTy::I64);
                let rt_fn = match field {
                    "exactly" => "@dm_mock_rule_set_exact",
                    "at_least" => "@dm_mock_rule_set_at_least",
                    _ => "@dm_mock_rule_set_at_most",
                };
                let _r = self.fresh_tmp();
                writeln!(self.body_ir, "  {_r} = call i64 {rt_fn}(i64 {rule_id}, i64 {})", n.reg).unwrap();
            }
            "between" => {
                let (lo_v, hi_v) = if args.len() == 1 {
                    if let ExprKind::Range { start, end, inclusive } = &args[0].value.kind {
                        let lv = start
                            .as_ref()
                            .map(|s| self.emit_expr(s, fctx))
                            .unwrap_or(Val { reg: "0".to_string(), ty: CgTy::I64 });
                        let rv = end
                            .as_ref()
                            .map(|e| self.emit_expr(e, fctx))
                            .unwrap_or(Val { reg: "0".to_string(), ty: CgTy::I64 });
                        let lc = self.coerce_val(lv, &CgTy::I64);
                        let mut rc = self.coerce_val(rv, &CgTy::I64);
                        if !*inclusive {
                            let adj = self.fresh_tmp();
                            writeln!(self.body_ir, "  {adj} = sub i64 {}, 1", rc.reg).unwrap();
                            rc.reg = adj;
                        }
                        (lc, rc)
                    } else {
                        (
                            Val { reg: "0".to_string(), ty: CgTy::I64 },
                            Val { reg: "0".to_string(), ty: CgTy::I64 },
                        )
                    }
                } else {
                    let lv = self.emit_expr(&args[0].value, fctx);
                    let rv = self.emit_expr(&args[1].value, fctx);
                    (
                        self.coerce_val(lv, &CgTy::I64),
                        self.coerce_val(rv, &CgTy::I64),
                    )
                };
                let _r = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {_r} = call i64 @dm_mock_rule_set_between(i64 {rule_id}, i64 {}, i64 {})",
                    lo_v.reg, hi_v.reg
                )
                .unwrap();
            }
            "with" => {
                let _b = self.fresh_tmp();
                writeln!(self.body_ir, "  {_b} = call i64 @dm_mock_rule_begin_with(i64 {rule_id})").unwrap();
                for (arg, pty) in args.iter().zip(info.param_tys.iter()) {
                    self.emit_mock_add_matcher(&rule_id, &arg.value, pty, fctx);
                }
            }
            "to_return" | "and_return" => {
                let prev = fctx.expected_ty.replace(info.ret_ty.clone());
                let v = self.emit_expr(&args[0].value, fctx);
                fctx.expected_ty = prev;
                let cv = self.coerce_val(v, &info.ret_ty);
                let owned = self.materialize_owned_sink(&args[0].value, cv, fctx);
                self.mark_expr_escaped(&args[0].value, fctx);
                let vptr = self.val_to_slot_ptr(&owned);
                let vsize = info
                    .ret_ty
                    .byte_size(self.opts.target, &self.structs, &self.payload_enums);
                let clone_fn = self.get_or_emit_mock_clone_fn(&info.ret_ty);
                let drop_fn = self.get_or_emit_mock_drop_fn(&info.ret_ty);
                let _r = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {_r} = call i64 @dm_mock_rule_set_return_val(i64 {rule_id}, ptr {vptr}, {sz} {vsize}, ptr {clone_fn}, ptr {drop_fn})"
                )
                .unwrap();
            }
            "to_return_sequence" | "and_return_sequence" => {
                let vsize = info
                    .ret_ty
                    .byte_size(self.opts.target, &self.structs, &self.payload_enums);
                let clone_fn = self.get_or_emit_mock_clone_fn(&info.ret_ty);
                let drop_fn = self.get_or_emit_mock_drop_fn(&info.ret_ty);
                if let ExprKind::ArrayLit(elems) = &args[0].value.kind {
                    for el in elems {
                        let prev = fctx.expected_ty.replace(info.ret_ty.clone());
                        let v = self.emit_expr(el, fctx);
                        fctx.expected_ty = prev;
                        let cv = self.coerce_val(v, &info.ret_ty);
                        let owned = self.materialize_owned_sink(el, cv, fctx);
                        self.mark_expr_escaped(el, fctx);
                        let vptr = self.val_to_slot_ptr(&owned);
                        let _r = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {_r} = call i64 @dm_mock_rule_push_return_seq_val(i64 {rule_id}, ptr {vptr}, {sz} {vsize}, ptr {clone_fn}, ptr {drop_fn})"
                        )
                        .unwrap();
                    }
                } else {
                    let prev = fctx.expected_ty.replace(CgTy::DmArray(Box::new(info.ret_ty.clone())));
                    let arr_v = self.emit_expr(&args[0].value, fctx);
                    fctx.expected_ty = prev;
                    let len = self.fresh_tmp();
                    writeln!(self.body_ir, "  {len} = call {sz} @dm_array_len(ptr {})", arr_v.reg).unwrap();
                    let idx_s = self.fresh_tmp();
                    writeln!(self.entry_allocas, "  {idx_s} = alloca {sz}").unwrap();
                    writeln!(self.body_ir, "  store {sz} 0, ptr {idx_s}").unwrap();
                    let lc = self.fresh_lbl("seq_cond");
                    let lb = self.fresh_lbl("seq_body");
                    let ld = self.fresh_lbl("seq_done");
                    writeln!(self.body_ir, "  br label %{lc}").unwrap();
                    writeln!(self.body_ir, "{lc}:").unwrap();
                    let cur = self.fresh_tmp();
                    let cmp = self.fresh_tmp();
                    writeln!(self.body_ir, "  {cur} = load {sz}, ptr {idx_s}").unwrap();
                    writeln!(self.body_ir, "  {cmp} = icmp ult {sz} {cur}, {len}").unwrap();
                    writeln!(self.body_ir, "  br i1 {cmp}, label %{lb}, label %{ld}").unwrap();
                    writeln!(self.body_ir, "{lb}:").unwrap();
                    let eptr = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {eptr} = call ptr @dm_array_get_ptr(ptr {}, {sz} {cur})",
                        arr_v.reg
                    )
                    .unwrap();
                    let cloned_slot = self.fresh_tmp();
                    let rlt = info.ret_ty.llvm_name(self.opts.target);
                    writeln!(self.entry_allocas, "  {cloned_slot} = alloca {rlt}").unwrap();
                    self.emit_clone_into_ptr(&cloned_slot, &eptr, &info.ret_ty);
                    let _r = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {_r} = call i64 @dm_mock_rule_push_return_seq_val(i64 {rule_id}, ptr {cloned_slot}, {sz} {vsize}, ptr {clone_fn}, ptr {drop_fn})"
                    )
                    .unwrap();
                    let nxt = self.fresh_tmp();
                    writeln!(self.body_ir, "  {nxt} = add {sz} {cur}, 1").unwrap();
                    writeln!(self.body_ir, "  store {sz} {nxt}, ptr {idx_s}").unwrap();
                    writeln!(self.body_ir, "  br label %{lc}").unwrap();
                    writeln!(self.body_ir, "{ld}:").unwrap();
                }
            }
            "to_call" | "and_call" => {
                if let Some(blk) = block {
                    let (cb_name, env_ptr, env_drop) =
                        self.emit_mock_to_call_thunk(blk, &info, fctx);
                    let _r = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {_r} = call i64 @dm_mock_rule_set_call_fn(i64 {rule_id}, ptr @{cb_name}, ptr {env_ptr}, ptr {env_drop})"
                    )
                    .unwrap();
                }
            }
            _ => {}
        }

        Val {
            reg: rule_id,
            ty: CgTy::MockHandle(Box::new(info)),
        }
    }

    pub(crate) fn emit_mock_add_matcher(
        &mut self,
        rule_id: &str,
        expr: &Expr,
        param_ty: &CgTy,
        fctx: &mut FnEmitCtx,
    ) {
        let sz = self.opts.target.size_ty();
        // 1. Wildcard: `any_arg` / `_`
        if let ExprKind::Ident(s) = &expr.kind {
            if s == "any_arg" || s == "_" {
                let _r = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {_r} = call i64 @dm_mock_rule_add_matcher_any(i64 {rule_id})"
                )
                .unwrap();
                return;
            }
        }
        // 2. Predicate: `matching { |x| ... }`
        if let ExprKind::Call {
            callee,
            args,
            block: Some(blk),
            ..
        } = &expr.kind
        {
            if matches!(&callee.kind, ExprKind::Ident(s) if s == "matching") && args.is_empty() {
                let (pred_name, env_ptr, env_drop) =
                    self.emit_mock_pred_thunk(blk, param_ty, fctx);
                let desc = self.emit_const_dmstr("matching { ... }");
                let _r = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {_r} = call i64 @dm_mock_rule_add_matcher_pred(i64 {rule_id}, ptr @{pred_name}, ptr {env_ptr}, ptr {env_drop}, ptr {})",
                    desc.reg
                )
                .unwrap();
                return;
            }
        }
        // 3. Range: `in_range(lo..hi)`
        if let ExprKind::Call { callee, args, .. } = &expr.kind {
            if matches!(&callee.kind, ExprKind::Ident(s) if s == "in_range") && args.len() == 1 {
                if let ExprKind::Range { start, end, inclusive } = &args[0].value.kind {
                    let is_unsigned = matches!(
                        param_ty,
                        CgTy::U8 | CgTy::U16 | CgTy::U32 | CgTy::U64 | CgTy::U128
                    );
                    let target_int = if is_unsigned { CgTy::U64 } else { CgTy::I64 };
                    let lo_v = start
                        .as_ref()
                        .map(|s| self.emit_expr(s, fctx))
                        .unwrap_or(Val { reg: "0".to_string(), ty: target_int.clone() });
                    let hi_v = end
                        .as_ref()
                        .map(|e| self.emit_expr(e, fctx))
                        .unwrap_or(Val { reg: "0".to_string(), ty: target_int.clone() });
                    let lo_c = self.coerce_val(lo_v, &target_int);
                    let hi_c = self.coerce_val(hi_v, &target_int);
                    let inc_i = if *inclusive { 1 } else { 0 };
                    let rt_fn = if is_unsigned {
                        "@dm_mock_rule_add_matcher_range_u64"
                    } else {
                        "@dm_mock_rule_add_matcher_range_i64"
                    };
                    // If param_ty is narrower than 64-bit (e.g. U32/I32), use a predicate thunk so width matches!
                    if !matches!(param_ty, CgTy::I64 | CgTy::U64) {
                        let (pred_name, env_ptr, env_drop) = self.emit_narrow_range_pred_thunk(
                            param_ty,
                            &lo_c.reg,
                            &hi_c.reg,
                            *inclusive,
                            is_unsigned,
                        );
                        let desc = self.emit_const_dmstr("in_range(...)");
                        let _r = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {_r} = call i64 @dm_mock_rule_add_matcher_pred(i64 {rule_id}, ptr @{pred_name}, ptr {env_ptr}, ptr {env_drop}, ptr {})",
                            desc.reg
                        )
                        .unwrap();
                    } else {
                        let _r = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {_r} = call i64 {rt_fn}(i64 {rule_id}, i64 {}, i64 {}, i32 {inc_i})",
                            lo_c.reg, hi_c.reg
                        )
                        .unwrap();
                    }
                    return;
                }
            }
        }
        // 4. Exact value matcher
        // For StrView parameters, store an owned `DmString` in the rule so it never dangles!
        let stored_ty = if matches!(param_ty, CgTy::DmStr) {
            CgTy::DmString
        } else {
            param_ty.clone()
        };
        let prev = fctx.expected_ty.replace(stored_ty.clone());
        let v = self.emit_expr(expr, fctx);
        fctx.expected_ty = prev;
        let cv = self.coerce_val(v, &stored_ty);
        let owned = self.materialize_owned_sink(expr, cv, fctx);
        self.mark_expr_escaped(expr, fctx);

        let desc_buf = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {desc_buf} = alloca %DmString").unwrap();
        writeln!(self.body_ir, "  call void @dm_rt_string_new(ptr {desc_buf})").unwrap();
        self.emit_push_formatted_val(&desc_buf, &owned, fctx);
        let desc_dmstr = self.emit_dmstring_as_dmstr(&Val {
            reg: desc_buf.clone(),
            ty: CgTy::DmString,
        });

        let vptr = self.val_to_slot_ptr(&owned);
        let vsize = stored_ty.byte_size(self.opts.target, &self.structs, &self.payload_enums);
        let eq_fn = self.get_or_emit_mock_eq_fn(param_ty, &stored_ty);
        let drop_fn = self.get_or_emit_mock_drop_fn(&stored_ty);
        let _r = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {_r} = call i64 @dm_mock_rule_add_matcher_exact(i64 {rule_id}, ptr {vptr}, {sz} {vsize}, ptr {eq_fn}, ptr {drop_fn}, ptr {})",
            desc_dmstr.reg
        )
        .unwrap();
        self.emit_drop_call(&desc_buf, &CgTy::DmString);
    }

    pub(crate) fn emit_narrow_range_pred_thunk(
        &mut self,
        param_ty: &CgTy,
        lo_reg: &str,
        hi_reg: &str,
        inclusive: bool,
        is_unsigned: bool,
    ) -> (String, String, String) {
        let id = self.mock_helper_counter;
        self.mock_helper_counter += 1;
        let fname = format!("__dm_mock_rng_{id}");
        let sz = self.opts.target.size_ty();
        // Heap env: `{ i64 lo, i64 hi }`
        let env_ptr = self.fresh_tmp();
        writeln!(self.body_ir, "  {env_ptr} = call ptr @malloc({sz} 16)").unwrap();
        let g0 = self.fresh_tmp();
        let g1 = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {g0} = getelementptr inbounds {{ i64, i64 }}, ptr {env_ptr}, i32 0, i32 0"
        )
        .unwrap();
        writeln!(self.body_ir, "  store i64 {lo_reg}, ptr {g0}").unwrap();
        writeln!(
            self.body_ir,
            "  {g1} = getelementptr inbounds {{ i64, i64 }}, ptr {env_ptr}, i32 0, i32 1"
        )
        .unwrap();
        writeln!(self.body_ir, "  store i64 {hi_reg}, ptr {g1}").unwrap();

        let lt = param_ty.llvm_name(self.opts.target);
        let ext = if is_unsigned { "zext" } else { "sext" };
        let cmp_lo = if is_unsigned { "uge" } else { "sge" };
        let cmp_hi = match (is_unsigned, inclusive) {
            (true, true) => "ule",
            (true, false) => "ult",
            (false, true) => "sle",
            (false, false) => "slt",
        };
        let load_and_ext = if lt == "i64" {
            "  %v64 = load i64, ptr %arg\n".to_string()
        } else {
            format!("  %raw = load {lt}, ptr %arg\n  %v64 = {ext} {lt} %raw to i64\n")
        };
        writeln!(
            self.outlined_fns,
            "define internal i32 @{fname}(ptr %env, ptr %arg) #0 {{\nentry:\n  %p0 = getelementptr inbounds {{ i64, i64 }}, ptr %env, i32 0, i32 0\n  %lo = load i64, ptr %p0\n  %p1 = getelementptr inbounds {{ i64, i64 }}, ptr %env, i32 0, i32 1\n  %hi = load i64, ptr %p1\n{load_and_ext}  %c1 = icmp {cmp_lo} i64 %v64, %lo\n  %c2 = icmp {cmp_hi} i64 %v64, %hi\n  %ok = and i1 %c1, %c2\n  %res = zext i1 %ok to i32\n  ret i32 %res\n}}\n"
        )
        .unwrap();
        (fname, env_ptr, "@free".to_string())
    }

    pub(crate) fn collect_captured_locals(
        stmts: &[Stmt],
        bound: &HashSet<String>,
        outer_locals: &HashMap<String, LocalSlot>,
    ) -> Vec<(String, CgTy)> {
        fn walk_expr(
            e: &Expr,
            bound: &HashSet<String>,
            outer: &HashMap<String, LocalSlot>,
            found: &mut Vec<(String, CgTy)>,
            seen: &mut HashSet<String>,
        ) {
            match &e.kind {
                ExprKind::Ident(n) => {
                    if !bound.contains(n) && seen.insert(n.clone()) {
                        if let Some(slot) = outer.get(n) {
                            found.push((n.clone(), slot.ty.clone()));
                        }
                    }
                }
                ExprKind::InterpolatedString(parts) => {
                    for p in parts {
                        if let StringPart::Expr(inner) = p {
                            walk_expr(inner, bound, outer, found, seen);
                        }
                    }
                }
                ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                    for x in es {
                        walk_expr(x, bound, outer, found, seen);
                    }
                }
                ExprKind::MapLit(pairs) => {
                    for (k, v) in pairs {
                        walk_expr(k, bound, outer, found, seen);
                        walk_expr(v, bound, outer, found, seen);
                    }
                }
                ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => {
                    walk_expr(expr, bound, outer, found, seen);
                }
                ExprKind::Binary { left, right, .. } => {
                    walk_expr(left, bound, outer, found, seen);
                    walk_expr(right, bound, outer, found, seen);
                }
                ExprKind::Range { start, end, .. } => {
                    if let Some(s) = start {
                        walk_expr(s, bound, outer, found, seen);
                    }
                    if let Some(en) = end {
                        walk_expr(en, bound, outer, found, seen);
                    }
                }
                ExprKind::Path { base, .. }
                | ExprKind::FieldAccess { base, .. }
                | ExprKind::MethodRef { receiver: base, .. } => {
                    walk_expr(base, bound, outer, found, seen);
                }
                ExprKind::Index { base, index } => {
                    walk_expr(base, bound, outer, found, seen);
                    walk_expr(index, bound, outer, found, seen);
                }
                ExprKind::Call { callee, args, block, .. } => {
                    walk_expr(callee, bound, outer, found, seen);
                    for a in args {
                        walk_expr(&a.value, bound, outer, found, seen);
                    }
                    if let Some(b) = block {
                        let mut nb = bound.clone();
                        for p in &b.params {
                            nb.insert(p.clone());
                        }
                        walk_stmts(&b.body, &nb, outer, found, seen);
                    }
                }
                ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                } => {
                    match cond.as_ref() {
                        IfCond::Expr(c) | IfCond::Binding { value: c, .. } => {
                            walk_expr(c, bound, outer, found, seen);
                        }
                    }
                    walk_stmts(then_branch, bound, outer, found, seen);
                    for (ec, eb) in elsifs {
                        match ec {
                            IfCond::Expr(c) | IfCond::Binding { value: c, .. } => {
                                walk_expr(c, bound, outer, found, seen);
                            }
                        }
                        walk_stmts(eb, bound, outer, found, seen);
                    }
                    if let Some(eb) = else_branch {
                        walk_stmts(eb, bound, outer, found, seen);
                    }
                }
                ExprKind::Match { scrutinee, arms } => {
                    walk_expr(scrutinee, bound, outer, found, seen);
                    for arm in arms {
                        walk_stmts(&arm.body, bound, outer, found, seen);
                    }
                }
                ExprKind::StructUpdate { base, updates } => {
                    walk_expr(base, bound, outer, found, seen);
                    for (_, u) in updates {
                        walk_expr(u, bound, outer, found, seen);
                    }
                }
                _ => {}
            }
        }
        fn walk_stmts(
            stmts: &[Stmt],
            bound: &HashSet<String>,
            outer: &HashMap<String, LocalSlot>,
            found: &mut Vec<(String, CgTy)>,
            seen: &mut HashSet<String>,
        ) {
            let mut cur_bound = bound.clone();
            for s in stmts {
                match &s.kind {
                    StmtKind::Expr(e) => walk_expr(e, &cur_bound, outer, found, seen),
                    StmtKind::TypedLet { name, value, .. } => {
                        walk_expr(value, &cur_bound, outer, found, seen);
                        cur_bound.insert(name.clone());
                    }
                    StmtKind::Assign { target, value, .. } => {
                        walk_expr(value, &cur_bound, outer, found, seen);
                        if let AssignTarget::Expr(Expr {
                            kind: ExprKind::Ident(n),
                            ..
                        }) = target
                        {
                            cur_bound.insert(n.clone());
                        }
                    }
                    StmtKind::Return { value: Some(v), .. } => {
                        walk_expr(v, &cur_bound, outer, found, seen);
                    }
                    StmtKind::While { cond, body, .. } => {
                        walk_expr(cond, &cur_bound, outer, found, seen);
                        walk_stmts(body, &cur_bound, outer, found, seen);
                    }
                    _ => {}
                }
            }
        }
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        walk_stmts(stmts, bound, outer_locals, &mut found, &mut seen);
        found
    }

    /// Allocates and packs captured outer locals into a heap struct + emits its drop thunk.
    pub(crate) fn pack_mock_capture_env(
        &mut self,
        captures: &[(String, CgTy)],
        fctx: &FnEmitCtx,
    ) -> (Option<String>, String, String) {
        if captures.is_empty() {
            return (None, "null".to_string(), "null".to_string());
        }
        let id = self.mock_helper_counter;
        self.mock_helper_counter += 1;
        let env_sname = format!("__DmMockEnv_{id}");
        let layout = self.compute_struct_layout(captures.to_vec(), None, false);
        let env_sz = layout.size.max(8);
        self.structs.insert(env_sname.clone(), layout.clone());

        let sz = self.opts.target.size_ty();
        let env_ptr = self.fresh_tmp();
        writeln!(self.body_ir, "  {env_ptr} = call ptr @malloc({sz} {env_sz})").unwrap();
        for (idx, (cname, cty)) in captures.iter().enumerate() {
            let src_ptr = &fctx.locals[cname].ptr;
            let lidx = layout.llvm_field_idx(idx);
            let gep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds %struct.{env_sname}, ptr {env_ptr}, i32 0, i32 {lidx}"
            )
            .unwrap();
            self.emit_clone_into_ptr(&gep, src_ptr, cty);
        }

        // Emit env drop thunk that drops each captured field and frees the env struct
        let drop_name = format!("__dm_mock_env_drop_{id}");
        let saved_body = std::mem::take(&mut self.body_ir);
        let saved_allocas = std::mem::take(&mut self.entry_allocas);
        let saved_tmp = self.tmp_counter;
        let saved_lbl = self.lbl_counter;
        self.tmp_counter = 0;
        self.lbl_counter = 0;
        for (idx, (_, cty)) in captures.iter().enumerate() {
            if self.is_droppable(cty) {
                let lidx = layout.llvm_field_idx(idx);
                let g = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {g} = getelementptr inbounds %struct.{env_sname}, ptr %p, i32 0, i32 {lidx}"
                )
                .unwrap();
                self.emit_drop_call(&g, cty);
            }
        }
        writeln!(self.body_ir, "  call void @free(ptr %p)").unwrap();
        writeln!(self.body_ir, "  ret void").unwrap();
        let dbody = std::mem::replace(&mut self.body_ir, saved_body);
        let dallocas = std::mem::replace(&mut self.entry_allocas, saved_allocas);
        self.tmp_counter = saved_tmp;
        self.lbl_counter = saved_lbl;
        writeln!(
            self.outlined_fns,
            "define internal void @{drop_name}(ptr %p) #0 {{\nentry:"
        )
        .unwrap();
        self.outlined_fns.push_str(&dallocas);
        self.outlined_fns.push_str(&dbody);
        writeln!(self.outlined_fns, "}}\n").unwrap();

        (Some(env_sname), env_ptr, format!("@{drop_name}"))
    }

    pub(crate) fn emit_mock_pred_thunk(
        &mut self,
        blk: &Block,
        param_ty: &CgTy,
        outer_fctx: &FnEmitCtx,
    ) -> (String, String, String) {
        let mut bound: HashSet<String> = blk.params.iter().cloned().collect();
        bound.insert("self".to_string());
        let captures = Self::collect_captured_locals(&blk.body, &bound, &outer_fctx.locals);
        let (env_sname, env_ptr, env_drop) = self.pack_mock_capture_env(&captures, outer_fctx);

        let id = self.mock_helper_counter;
        self.mock_helper_counter += 1;
        let fname = format!("__dm_mock_pred_{id}");

        let saved_body = std::mem::take(&mut self.body_ir);
        let saved_allocas = std::mem::take(&mut self.entry_allocas);
        let saved_tmp = self.tmp_counter;
        let saved_lbl = self.lbl_counter;
        self.tmp_counter = 0;
        self.lbl_counter = 0;

        let mut lctx = self.make_fresh_fn_ctx(&fname, &fname, None, CgTy::I1);
        if let Some(p0) = blk.params.first() {
            lctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: "%arg".to_string(),
                    ty: param_ty.clone(),
                },
            );
        }
        if let Some(ref esn) = env_sname {
            let layout = self.structs[esn].clone();
            for (idx, (cname, cty)) in captures.iter().enumerate() {
                let lidx = layout.llvm_field_idx(idx);
                let g = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {g} = getelementptr inbounds %struct.{esn}, ptr %env, i32 0, i32 {lidx}"
                )
                .unwrap();
                lctx.locals.insert(
                    cname.clone(),
                    LocalSlot {
                        ptr: g,
                        ty: cty.clone(),
                    },
                );
            }
        }

        let res = self.emit_inline_block_value(&blk.body, &CgTy::I1, &mut lctx);
        let r1 = self.coerce_val(res, &CgTy::I1);
        let r32 = self.fresh_tmp();
        writeln!(self.body_ir, "  {r32} = zext i1 {} to i32", r1.reg).unwrap();
        writeln!(self.body_ir, "  ret i32 {r32}").unwrap();

        let body = std::mem::replace(&mut self.body_ir, saved_body);
        let allocas = std::mem::replace(&mut self.entry_allocas, saved_allocas);
        self.tmp_counter = saved_tmp;
        self.lbl_counter = saved_lbl;

        writeln!(
            self.outlined_fns,
            "define internal i32 @{fname}(ptr %env, ptr %arg) #0 {{\nentry:"
        )
        .unwrap();
        self.outlined_fns.push_str(&allocas);
        self.outlined_fns.push_str(&body);
        writeln!(self.outlined_fns, "}}\n").unwrap();

        (fname, env_ptr, env_drop)
    }

    pub(crate) fn emit_mock_to_call_thunk(
        &mut self,
        blk: &Block,
        info: &MockHandleCgInfo,
        outer_fctx: &FnEmitCtx,
    ) -> (String, String, String) {
        let mut bound: HashSet<String> = blk.params.iter().cloned().collect();
        bound.insert("self".to_string());
        let captures = Self::collect_captured_locals(&blk.body, &bound, &outer_fctx.locals);
        let (env_sname, env_ptr, env_drop) = self.pack_mock_capture_env(&captures, outer_fctx);

        let id = self.mock_helper_counter;
        self.mock_helper_counter += 1;
        let fname = format!("__dm_mock_call_{id}");

        let saved_body = std::mem::take(&mut self.body_ir);
        let saved_allocas = std::mem::take(&mut self.entry_allocas);
        let saved_tmp = self.tmp_counter;
        let saved_lbl = self.lbl_counter;
        self.tmp_counter = 0;
        self.lbl_counter = 0;

        let mut lctx = self.make_fresh_fn_ctx(&fname, &fname, None, info.ret_ty.clone());
        let has_self_param =
            info.self_ty.is_some() && blk.params.len() == info.param_tys.len() + 1;
        let mut p_offset = 0usize;
        if has_self_param {
            if let (Some(p0), Some(ref sty)) = (blk.params.first(), &info.self_ty) {
                lctx.locals.insert(
                    p0.clone(),
                    LocalSlot {
                        ptr: "%self_ptr".to_string(),
                        ty: sty.clone(),
                    },
                );
            }
            p_offset = 1;
        }
        let n_args = info.param_tys.len();
        for (i, pty) in info.param_tys.iter().enumerate() {
            if let Some(pname) = blk.params.get(p_offset + i) {
                let gep = self.fresh_tmp();
                let aptr = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {gep} = getelementptr inbounds [{n_args} x ptr], ptr %arg_ptrs, i32 0, i32 {i}"
                )
                .unwrap();
                writeln!(self.body_ir, "  {aptr} = load ptr, ptr {gep}").unwrap();
                lctx.locals.insert(
                    pname.clone(),
                    LocalSlot {
                        ptr: aptr,
                        ty: pty.clone(),
                    },
                );
            }
        }
        if let Some(ref esn) = env_sname {
            let layout = self.structs[esn].clone();
            for (idx, (cname, cty)) in captures.iter().enumerate() {
                let lidx = layout.llvm_field_idx(idx);
                let g = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {g} = getelementptr inbounds %struct.{esn}, ptr %env, i32 0, i32 {lidx}"
                )
                .unwrap();
                lctx.locals.insert(
                    cname.clone(),
                    LocalSlot {
                        ptr: g,
                        ty: cty.clone(),
                    },
                );
            }
        }

        let res = self.emit_inline_block_value(&blk.body, &info.ret_ty, &mut lctx);
        if !matches!(info.ret_ty, CgTy::Void) {
            let cv = self.coerce_val(res, &info.ret_ty);
            self.store_into_ptr("%out_ret", &cv);
        }
        writeln!(self.body_ir, "  ret void").unwrap();

        let body = std::mem::replace(&mut self.body_ir, saved_body);
        let allocas = std::mem::replace(&mut self.entry_allocas, saved_allocas);
        self.tmp_counter = saved_tmp;
        self.lbl_counter = saved_lbl;

        writeln!(
            self.outlined_fns,
            "define internal void @{fname}(ptr %env, ptr %self_ptr, ptr %arg_ptrs, ptr %out_ret) #0 {{\nentry:"
        )
        .unwrap();
        self.outlined_fns.push_str(&allocas);
        self.outlined_fns.push_str(&body);
        writeln!(self.outlined_fns, "}}\n").unwrap();

        (fname, env_ptr, env_drop)
    }

    // ========================================================================
    // 8. Unified `Expectation[T]` Matchers (`expect(val).to_eq(...)`, `.to_be_ok`, ...)
    // ========================================================================

    pub(crate) fn emit_expectation_method(
        &mut self,
        bval: Val,
        inner_ty: CgTy,
        field: &str,
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let actual = Val {
            reg: bval.reg.clone(),
            ty: inner_ty.clone(),
        };

        let emit_fail_if_false = |cg: &mut Self, cond_i1: Val, msg: &str| {
            let lbl_fail = cg.fresh_lbl("exp_fail");
            let lbl_ok = cg.fresh_lbl("exp_ok");
            writeln!(
                cg.body_ir,
                "  br i1 {}, label %{lbl_ok}, label %{lbl_fail}",
                cond_i1.reg
            )
            .unwrap();
            writeln!(cg.body_ir, "{lbl_fail}:").unwrap();
            let ms = cg.emit_const_dmstr(msg);
            writeln!(cg.body_ir, "  call void @dm_spec_fail(ptr {})", ms.reg).unwrap();
            writeln!(cg.body_ir, "  br label %{lbl_ok}").unwrap();
            writeln!(cg.body_ir, "{lbl_ok}:").unwrap();
        };

        match field {
            "to_eq" | "not_to_eq" => {
                let prev = fctx.expected_ty.replace(inner_ty.clone());
                let rv = self.emit_expr(&args[0].value, fctx);
                fctx.expected_ty = prev;
                let eq = self.emit_value_eq(actual.clone(), rv.clone());
                let cond = if field == "not_to_eq" {
                    let n = self.fresh_tmp();
                    writeln!(self.body_ir, "  {n} = xor i1 {}, true", eq.reg).unwrap();
                    Val { reg: n, ty: CgTy::I1 }
                } else {
                    eq
                };
                let lbl_fail = self.fresh_lbl("exp_fail");
                let lbl_ok = self.fresh_lbl("exp_ok");
                writeln!(
                    self.body_ir,
                    "  br i1 {}, label %{lbl_ok}, label %{lbl_fail}",
                    cond.reg
                )
                .unwrap();
                writeln!(self.body_ir, "{lbl_fail}:").unwrap();
                let buf = self.fresh_tmp();
                writeln!(self.entry_allocas, "  {buf} = alloca %DmString").unwrap();
                writeln!(self.body_ir, "  call void @dm_rt_string_new(ptr {buf})").unwrap();
                let pfx = self.emit_const_dmstr("expected ");
                writeln!(self.body_ir, "  call void @dm_rt_string_push_str(ptr {buf}, ptr {})", pfx.reg).unwrap();
                self.emit_push_formatted_val(&buf, &actual, fctx);
                let mid = self.emit_const_dmstr(if field == "to_eq" { " to equal " } else { " not to equal " });
                writeln!(self.body_ir, "  call void @dm_rt_string_push_str(ptr {buf}, ptr {})", mid.reg).unwrap();
                self.emit_push_formatted_val(&buf, &rv, fctx);
                let ms = self.emit_dmstring_as_dmstr(&Val { reg: buf.clone(), ty: CgTy::DmString });
                writeln!(self.body_ir, "  call void @dm_spec_fail(ptr {})", ms.reg).unwrap();
                self.emit_drop_call(&buf, &CgTy::DmString);
                writeln!(self.body_ir, "  br label %{lbl_ok}").unwrap();
                writeln!(self.body_ir, "{lbl_ok}:").unwrap();
            }
            "to_be_gt" | "to_be_ge" | "to_be_lt" | "to_be_le" => {
                let op = match field {
                    "to_be_gt" => BinOp::Gt,
                    "to_be_ge" => BinOp::Ge,
                    "to_be_lt" => BinOp::Lt,
                    _ => BinOp::Le,
                };
                let rv = self.emit_expr(&args[0].value, fctx);
                let cond = self.emit_binop(op, actual, rv);
                emit_fail_if_false(self, cond, &format!("expectation `{field}` failed"));
            }
            "to_be_between" => {
                let lo = self.emit_expr(&args[0].value, fctx);
                let hi = self.emit_expr(&args[1].value, fctx);
                let c1 = self.emit_binop(BinOp::Ge, actual.clone(), lo);
                let c2 = self.emit_binop(BinOp::Le, actual, hi);
                let both = self.fresh_tmp();
                writeln!(self.body_ir, "  {both} = and i1 {}, {}", c1.reg, c2.reg).unwrap();
                emit_fail_if_false(self, Val { reg: both, ty: CgTy::I1 }, "expected value to be between bounds");
            }
            "to_be_true" => {
                let c = self.coerce_val(actual, &CgTy::I1);
                emit_fail_if_false(self, c, "expected true, got false");
            }
            "to_be_false" => {
                let c = self.coerce_val(actual, &CgTy::I1);
                let n = self.fresh_tmp();
                writeln!(self.body_ir, "  {n} = xor i1 {}, true", c.reg).unwrap();
                emit_fail_if_false(self, Val { reg: n, ty: CgTy::I1 }, "expected false, got true");
            }
            "to_approx" => {
                let exp_v = self.emit_expr(&args[0].value, fctx);
                let eps_v = self.emit_expr(&args[1].value, fctx);
                let af = self.coerce_val(actual, &CgTy::F64);
                let ef = self.coerce_val(exp_v, &CgTy::F64);
                let ep = self.coerce_val(eps_v, &CgTy::F64);
                let diff = self.fresh_tmp();
                let absd = self.fresh_tmp();
                let ok = self.fresh_tmp();
                writeln!(self.body_ir, "  {diff} = fsub double {}, {}", af.reg, ef.reg).unwrap();
                writeln!(self.body_ir, "  {absd} = call double @llvm.fabs.f64(double {diff})").unwrap();
                writeln!(self.body_ir, "  {ok} = fcmp ole double {absd}, {}", ep.reg).unwrap();
                emit_fail_if_false(self, Val { reg: ok, ty: CgTy::I1 }, "expected float to be approximately equal");
            }
            "to_be_nan" | "not_to_be_nan" => {
                let af = self.coerce_val(actual, &CgTy::F64);
                let cmp = self.fresh_tmp();
                let pred = if field == "to_be_nan" { "uno" } else { "ord" };
                writeln!(self.body_ir, "  {cmp} = fcmp {pred} double {}, {}", af.reg, af.reg).unwrap();
                emit_fail_if_false(self, Val { reg: cmp, ty: CgTy::I1 }, &format!("expectation `{field}` failed"));
            }
            "to_contain" | "not_to_contain" | "to_start_with" | "to_end_with" => {
                let sub = self.emit_expr(&args[0].value, fctx);
                let asv = self.coerce_val(actual, &CgTy::DmStr);
                let ssv = self.coerce_val(sub, &CgTy::DmStr);
                let rt = match field {
                    "to_start_with" => "@dm_rt_str_starts_with",
                    "to_end_with" => "@dm_rt_str_ends_with",
                    _ => "@dm_rt_str_contains",
                };
                let c = self.fresh_tmp();
                writeln!(self.body_ir, "  {c} = call i1 {rt}(ptr {}, ptr {})", asv.reg, ssv.reg).unwrap();
                let final_c = if field == "not_to_contain" {
                    let n = self.fresh_tmp();
                    writeln!(self.body_ir, "  {n} = xor i1 {c}, true").unwrap();
                    n
                } else {
                    c
                };
                emit_fail_if_false(self, Val { reg: final_c, ty: CgTy::I1 }, &format!("string expectation `{field}` failed"));
            }
            "to_be_empty" | "not_to_be_empty" => {
                let sz = self.opts.target.size_ty();
                let is_empty = match &inner_ty {
                    CgTy::DmArray(_) => {
                        let l = self.fresh_tmp();
                        let c = self.fresh_tmp();
                        writeln!(self.body_ir, "  {l} = call {sz} @dm_array_len(ptr {})", actual.reg).unwrap();
                        writeln!(self.body_ir, "  {c} = icmp eq {sz} {l}, 0").unwrap();
                        c
                    }
                    _ => {
                        let asv = self.coerce_val(actual, &CgTy::DmStr);
                        let c = self.fresh_tmp();
                        writeln!(self.body_ir, "  {c} = call i1 @dm_rt_str_is_empty(ptr {})", asv.reg).unwrap();
                        c
                    }
                };
                let final_c = if field == "not_to_be_empty" {
                    let n = self.fresh_tmp();
                    writeln!(self.body_ir, "  {n} = xor i1 {is_empty}, true").unwrap();
                    n
                } else {
                    is_empty
                };
                emit_fail_if_false(self, Val { reg: final_c, ty: CgTy::I1 }, &format!("expectation `{field}` failed"));
            }
            "to_have_len" => {
                let sz = self.opts.target.size_ty();
                let exp_len = self.emit_expr(&args[0].value, fctx);
                let exp_sz = self.coerce_val(exp_len, &CgTy::I64);
                let got_len = match &inner_ty {
                    CgTy::DmArray(_) => {
                        let l = self.fresh_tmp();
                        writeln!(self.body_ir, "  {l} = call {sz} @dm_array_len(ptr {})", actual.reg).unwrap();
                        l
                    }
                    _ => {
                        let asv = self.coerce_val(actual, &CgTy::DmStr);
                        let l = self.fresh_tmp();
                        writeln!(self.body_ir, "  {l} = call {sz} @dm_rt_str_len(ptr {})", asv.reg).unwrap();
                        l
                    }
                };
                let c = self.fresh_tmp();
                writeln!(self.body_ir, "  {c} = icmp eq i64 {got_len}, {}", exp_sz.reg).unwrap();
                emit_fail_if_false(self, Val { reg: c, ty: CgTy::I1 }, "expected length mismatch");
            }
            "to_include" => {
                if let CgTy::DmArray(ref elem_ty) = inner_ty {
                    let sz = self.opts.target.size_ty();
                    let needle = self.emit_expr(&args[0].value, fctx);
                    let nc = self.coerce_val(needle, elem_ty);
                    let found_slot = self.fresh_tmp();
                    let idx_slot = self.fresh_tmp();
                    writeln!(self.entry_allocas, "  {found_slot} = alloca i1").unwrap();
                    writeln!(self.entry_allocas, "  {idx_slot} = alloca {sz}").unwrap();
                    writeln!(self.body_ir, "  store i1 false, ptr {found_slot}").unwrap();
                    writeln!(self.body_ir, "  store {sz} 0, ptr {idx_slot}").unwrap();
                    let len = self.fresh_tmp();
                    writeln!(self.body_ir, "  {len} = call {sz} @dm_array_len(ptr {})", actual.reg).unwrap();
                    let lc = self.fresh_lbl("inc_cond");
                    let lb = self.fresh_lbl("inc_body");
                    let lf = self.fresh_lbl("inc_found");
                    let ln = self.fresh_lbl("inc_next");
                    let ld = self.fresh_lbl("inc_done");
                    writeln!(self.body_ir, "  br label %{lc}").unwrap();
                    writeln!(self.body_ir, "{lc}:").unwrap();
                    let i = self.fresh_tmp();
                    let cmp = self.fresh_tmp();
                    writeln!(self.body_ir, "  {i} = load {sz}, ptr {idx_slot}").unwrap();
                    writeln!(self.body_ir, "  {cmp} = icmp ult {sz} {i}, {len}").unwrap();
                    writeln!(self.body_ir, "  br i1 {cmp}, label %{lb}, label %{ld}").unwrap();
                    writeln!(self.body_ir, "{lb}:").unwrap();
                    let ep = self.fresh_tmp();
                    writeln!(self.body_ir, "  {ep} = call ptr @dm_array_get_ptr(ptr {}, {sz} {i})", actual.reg).unwrap();
                    let ev = if elem_ty.is_aggregate() {
                        Val { reg: ep, ty: elem_ty.as_ref().clone() }
                    } else {
                        let elt = elem_ty.llvm_name(self.opts.target);
                        let ld_v = self.fresh_tmp();
                        writeln!(self.body_ir, "  {ld_v} = load {elt}, ptr {ep}").unwrap();
                        Val { reg: ld_v, ty: elem_ty.as_ref().clone() }
                    };
                    let eq = self.emit_value_eq(ev, nc);
                    writeln!(self.body_ir, "  br i1 {}, label %{lf}, label %{ln}", eq.reg).unwrap();
                    writeln!(self.body_ir, "{lf}:").unwrap();
                    writeln!(self.body_ir, "  store i1 true, ptr {found_slot}").unwrap();
                    writeln!(self.body_ir, "  br label %{ld}").unwrap();
                    writeln!(self.body_ir, "{ln}:").unwrap();
                    let nxt = self.fresh_tmp();
                    writeln!(self.body_ir, "  {nxt} = add {sz} {i}, 1").unwrap();
                    writeln!(self.body_ir, "  store {sz} {nxt}, ptr {idx_slot}").unwrap();
                    writeln!(self.body_ir, "  br label %{lc}").unwrap();
                    writeln!(self.body_ir, "{ld}:").unwrap();
                    let ok = self.fresh_tmp();
                    writeln!(self.body_ir, "  {ok} = load i1, ptr {found_slot}").unwrap();
                    emit_fail_if_false(self, Val { reg: ok, ty: CgTy::I1 }, "expected array to include element");
                } else {
                    let sub = self.emit_expr(&args[0].value, fctx);
                    let asv = self.coerce_val(actual, &CgTy::DmStr);
                    let ssv = self.coerce_val(sub, &CgTy::DmStr);
                    let c = self.fresh_tmp();
                    writeln!(self.body_ir, "  {c} = call i1 @dm_rt_str_contains(ptr {}, ptr {})", asv.reg, ssv.reg).unwrap();
                    emit_fail_if_false(self, Val { reg: c, ty: CgTy::I1 }, "expected string to include substring");
                }
            }
            "to_be_some" | "to_be_none" => {
                let cmp = if field == "to_be_some" {
                    self.emit_option_is_some(&actual)
                } else {
                    self.emit_option_is_none(&actual)
                };
                emit_fail_if_false(
                    self,
                    cmp,
                    if field == "to_be_some" { "expected Some(...), got None" } else { "expected None, got Some(...)" },
                );
            }
            "to_be_some_eq" => {
                if let CgTy::Option(ref elem_ty) = inner_ty {
                    let is_some = self.emit_option_is_some(&actual);
                    let lbl_check = self.fresh_lbl("opt_eq_chk");
                    let lbl_fail = self.fresh_lbl("opt_eq_fail");
                    let lbl_ok = self.fresh_lbl("opt_eq_ok");
                    writeln!(self.body_ir, "  br i1 {}, label %{lbl_check}, label %{lbl_fail}", is_some.reg).unwrap();
                    writeln!(self.body_ir, "{lbl_check}:").unwrap();
                    let payload = self.emit_option_payload(&actual, elem_ty);
                    let prev = fctx.expected_ty.replace(elem_ty.as_ref().clone());
                    let exp_v = self.emit_expr(&args[0].value, fctx);
                    fctx.expected_ty = prev;
                    let eq = self.emit_value_eq(payload, exp_v);
                    writeln!(self.body_ir, "  br i1 {}, label %{lbl_ok}, label %{lbl_fail}", eq.reg).unwrap();
                    writeln!(self.body_ir, "{lbl_fail}:").unwrap();
                    let ms = self.emit_const_dmstr("expected Some(expected), got mismatch or None");
                    writeln!(self.body_ir, "  call void @dm_spec_fail(ptr {})", ms.reg).unwrap();
                    writeln!(self.body_ir, "  br label %{lbl_ok}").unwrap();
                    writeln!(self.body_ir, "{lbl_ok}:").unwrap();
                }
            }
            "to_be_ok" | "to_be_err" => {
                let ll = inner_ty.llvm_name(self.opts.target);
                let g0 = self.fresh_tmp();
                let tag = self.fresh_tmp();
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {g0} = getelementptr inbounds {ll}, ptr {}, i32 0, i32 0", actual.reg).unwrap();
                writeln!(self.body_ir, "  {tag} = load i8, ptr {g0}").unwrap();
                // In Demantoid: Result tag 1 = Ok, 0 = Err (check existing Result tag convention!)
                let pred = if field == "to_be_ok" { "ne" } else { "eq" };
                writeln!(self.body_ir, "  {cmp} = icmp {pred} i8 {tag}, 0").unwrap();
                emit_fail_if_false(
                    self,
                    Val { reg: cmp, ty: CgTy::I1 },
                    if field == "to_be_ok" { "expected Ok(...), got Err(...)" } else { "expected Err(...), got Ok(...)" },
                );
            }
            "to_be_ok_eq" => {
                if let CgTy::Result(ref ok_ty, _) = inner_ty {
                    let ll = inner_ty.llvm_name(self.opts.target);
                    let g0 = self.fresh_tmp();
                    let tag = self.fresh_tmp();
                    let is_ok = self.fresh_tmp();
                    let lbl_check = self.fresh_lbl("res_eq_chk");
                    let lbl_fail = self.fresh_lbl("res_eq_fail");
                    let lbl_ok = self.fresh_lbl("res_eq_ok");
                    writeln!(self.body_ir, "  {g0} = getelementptr inbounds {ll}, ptr {}, i32 0, i32 0", actual.reg).unwrap();
                    writeln!(self.body_ir, "  {tag} = load i8, ptr {g0}").unwrap();
                    writeln!(self.body_ir, "  {is_ok} = icmp ne i8 {tag}, 0").unwrap();
                    writeln!(self.body_ir, "  br i1 {is_ok}, label %{lbl_check}, label %{lbl_fail}").unwrap();
                    writeln!(self.body_ir, "{lbl_check}:").unwrap();
                    let g1 = self.fresh_tmp();
                    writeln!(self.body_ir, "  {g1} = getelementptr inbounds {ll}, ptr {}, i32 0, i32 1", actual.reg).unwrap();
                    let payload = if ok_ty.is_aggregate() {
                        Val { reg: g1, ty: ok_ty.as_ref().clone() }
                    } else {
                        let elt = ok_ty.llvm_name(self.opts.target);
                        let ld = self.fresh_tmp();
                        writeln!(self.body_ir, "  {ld} = load {elt}, ptr {g1}").unwrap();
                        Val { reg: ld, ty: ok_ty.as_ref().clone() }
                    };
                    let prev = fctx.expected_ty.replace(ok_ty.as_ref().clone());
                    let exp_v = self.emit_expr(&args[0].value, fctx);
                    fctx.expected_ty = prev;
                    let eq = self.emit_value_eq(payload, exp_v);
                    writeln!(self.body_ir, "  br i1 {}, label %{lbl_ok}, label %{lbl_fail}", eq.reg).unwrap();
                    writeln!(self.body_ir, "{lbl_fail}:").unwrap();
                    let ms = self.emit_const_dmstr("expected Ok(expected), got mismatch or Err");
                    writeln!(self.body_ir, "  call void @dm_spec_fail(ptr {})", ms.reg).unwrap();
                    writeln!(self.body_ir, "  br label %{lbl_ok}").unwrap();
                    writeln!(self.body_ir, "{lbl_ok}:").unwrap();
                }
            }
            "to_satisfy" | "not_to_satisfy" => {
                if let Some(blk) = block {
                    let saved = fctx.locals.clone();
                    if let Some(p0) = blk.params.first() {
                        let ptr = self.val_to_slot_ptr(&actual);
                        fctx.locals.insert(p0.clone(), LocalSlot { ptr, ty: inner_ty.clone() });
                    }
                    let res = self.emit_inline_block_value(&blk.body, &CgTy::I1, fctx);
                    fctx.locals = saved;
                    let mut c = self.coerce_val(res, &CgTy::I1);
                    if field == "not_to_satisfy" {
                        let n = self.fresh_tmp();
                        writeln!(self.body_ir, "  {n} = xor i1 {}, true", c.reg).unwrap();
                        c.reg = n;
                    }
                    emit_fail_if_false(self, c, &format!("expectation `{field}` failed"));
                }
            }
            _ => {}
        }

        Val {
            reg: bval.reg,
            ty: CgTy::Expectation(Box::new(inner_ty)),
        }
    }
}
