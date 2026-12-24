//! Zero-overhead `#[cfg(test)]` LLVM 23 codegen for Demantoid's native Testing System:
//! - Part 1: FactoryBot-style typed factories (`Factory.build`, `build_list`, `build_pair`, `Type.factory`, `reset_sequences!`)
//! - Part 2: Native Stubs, Mocks, Spies & Trait Doubles (`allow`, `expect_call`, `expect_no_call`, `spy`, `mock(Trait)`, `with_mocks`, `in_order`)
//! - Part 3: Ambient RSpec DSL (`describe`, `context`, `it`, `xit`, `pending`, hooks) & unified `expect(val)`
//!
//! Zero production overhead: when `!self.is_test`, none of the runtime declarations, struct IDs,
//! trait doubles, or mock dispatch prologues are emitted.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use demantoid_ast::*;
use demantoid_typeck::{factory_seq_hash, mock_target_hash};

use crate::{
    CgTy, ExternFnMeta, FnEmitCtx, FnMeta, LlvmCodegen, LocalSlot, Val,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MockHandleCgInfo {
    pub target_key: String,
    pub self_ty: Option<CgTy>,
    pub param_tys: Vec<CgTy>,
    pub ret_ty: CgTy,
}

impl LlvmCodegen {
    // ========================================================================
    // 0. Test-Mode Runtime Declarations (ONLY emitted when `self.is_test`)
    // ========================================================================

    pub(crate) fn write_testing_runtime_decls(&self, out: &mut String, declared: &mut HashSet<String>) {
        if !self.is_test && self.factories.is_empty() {
            return;
        }
        let sz = self.opts.target.size_ty();
        let decls = format!(
            r#"declare i64 @dm_factory_next_seq(i64) #0
declare void @dm_factory_reset_sequences() #0
declare i32 @dm_mock_is_active() #0
declare i32 @dm_mock_has_target(i64) #0
declare i64 @dm_mock_next_instance_id() #0
declare i64 @dm_mock_scope_enter() #0
declare i32 @dm_mock_scope_exit(i64) #0
declare void @dm_mock_set_in_order(i32) #0
declare i64 @dm_mock_rule_new(i64, ptr, i64, i32) #0
declare i64 @dm_mock_rule_begin_with(i64) #0
declare i64 @dm_mock_rule_add_matcher_any(i64) #0
declare i64 @dm_mock_rule_add_matcher_exact(i64, ptr, {sz}, ptr, ptr, ptr) #0
declare i64 @dm_mock_rule_add_matcher_pred(i64, ptr, ptr, ptr, ptr) #0
declare i64 @dm_mock_rule_add_matcher_range_i64(i64, i64, i64, i32) #0
declare i64 @dm_mock_rule_add_matcher_range_u64(i64, i64, i64, i32) #0
declare i64 @dm_mock_rule_set_return_val(i64, ptr, {sz}, ptr, ptr) #0
declare i64 @dm_mock_rule_push_return_seq_val(i64, ptr, {sz}, ptr, ptr) #0
declare i64 @dm_mock_rule_set_call_fn(i64, ptr, ptr, ptr) #0
declare i64 @dm_mock_rule_set_call_original(i64) #0
declare i64 @dm_mock_rule_set_exact(i64, i64) #0
declare i64 @dm_mock_rule_set_at_least(i64, i64) #0
declare i64 @dm_mock_rule_set_at_most(i64, i64) #0
declare i64 @dm_mock_rule_set_between(i64, i64, i64) #0
declare i64 @dm_mock_rule_set_ordered(i64) #0
declare i32 @dm_mock_dispatch(i64, i64, ptr, {sz}, ptr, ptr, ptr, ptr) #0
declare i64 @dm_mock_call_count(i64, i64) #0
declare void @dm_mock_unexpected_call(ptr, ptr) #0
declare void @dm_spec_enter_group(ptr) #0
declare void @dm_spec_exit_group(i32) #0
declare i32 @dm_spec_begin_example(ptr) #0
declare void @dm_spec_end_example() #0
declare void @dm_spec_pending(ptr) #0
declare void @dm_spec_fail(ptr) #0
declare i32 @dm_spec_is_active() #0
declare void @dm_spec_register_hook(i32, ptr) #0
declare i32 @dm_spec_summary() #0
declare void @dm_spec_reset() #0
declare ptr @malloc({sz}) #0
declare void @free(ptr) #0
"#
        );
        for line in decls.lines() {
            if let Some(at) = line.find('@') {
                if let Some(lp) = line[at + 1..].find('(') {
                    let sym = &line[at + 1..at + 1 + lp];
                    if declared.insert(sym.to_string()) {
                        writeln!(out, "{line}").unwrap();
                    }
                }
            }
        }
    }

    // ========================================================================
    // 1. Trait Double Struct Synthesis (`__DmMock_<Trait>`)
    // ========================================================================

    pub(crate) fn register_trait_mock_structs(&mut self) {
        if !self.is_test || self.mocked_traits.is_empty() {
            return;
        }
        let mocked: Vec<String> = self.mocked_traits.iter().cloned().collect();
        for trait_name in mocked {
            let Some(tdecl) = self.traits.get(&trait_name).cloned() else {
                continue;
            };
            let mock_struct = format!("__DmMock_{trait_name}");
            let mut layout = self.compute_struct_layout(
                vec![("__dm_mock_id".to_string(), CgTy::U64)],
                None,
            );
            layout.repr_c = false;
            self.structs.insert(mock_struct.clone(), layout);

            for m in &tdecl.methods {
                let meta = self.build_fn_meta(m, Some(&mock_struct), None, &HashMap::new());
                self.method_metas
                    .insert((mock_struct.clone(), m.name.clone()), meta);
            }
        }
    }

    pub(crate) fn emit_trait_mock_methods(&mut self) {
        if !self.is_test || self.mocked_traits.is_empty() {
            return;
        }
        let mut mocked: Vec<String> = self.mocked_traits.iter().cloned().collect();
        mocked.sort();
        for trait_name in mocked {
            let Some(tdecl) = self.traits.get(&trait_name).cloned() else {
                continue;
            };
            let mock_struct = format!("__DmMock_{trait_name}");
            for m in &tdecl.methods {
                self.emit_single_trait_mock_method(&trait_name, &mock_struct, m);
            }
        }
    }

    fn emit_single_trait_mock_method(&mut self, trait_name: &str, mock_struct: &str, m: &FnDecl) {
        let meta = self.build_fn_meta(m, Some(mock_struct), None, &HashMap::new());
        let ret_is_agg = meta.ret.is_aggregate();
        let ret_ll = if ret_is_agg || matches!(meta.ret, CgTy::Void) {
            "void".to_string()
        } else {
            meta.ret.llvm_name(self.opts.target)
        };
        let mut sig_parts = Vec::new();
        if ret_is_agg {
            sig_parts.push("ptr %_ret".to_string());
        }
        sig_parts.push("ptr %self".to_string());
        for (mode, pname, pty) in &meta.params {
            if pty.is_aggregate() || *mode == ParamMode::Mut {
                sig_parts.push(format!("ptr %arg_{pname}"));
            } else {
                sig_parts.push(format!("{} %arg_{pname}", pty.llvm_name(self.opts.target)));
            }
        }

        writeln!(
            self.body_ir,
            "\ndefine internal {ret_ll} @{}({}) #0 {{",
            meta.llvm_name,
            sig_parts.join(", ")
        )
        .unwrap();
        writeln!(self.body_ir, "entry:").unwrap();
        self.entry_allocas.clear();
        let saved_body = std::mem::take(&mut self.body_ir);

        let mut fctx = self.make_fresh_fn_ctx(
            &m.name,
            &meta.llvm_name,
            Some(mock_struct),
            meta.ret.clone(),
        );
        fctx.locals.insert(
            "self".to_string(),
            LocalSlot {
                ptr: "%self".to_string(),
                ty: CgTy::Struct(mock_struct.to_string()),
            },
        );
        for (mode, pname, pty) in &meta.params {
            if pty.is_aggregate() || *mode == ParamMode::Mut {
                fctx.locals.insert(
                    pname.clone(),
                    LocalSlot {
                        ptr: format!("%arg_{pname}"),
                        ty: pty.clone(),
                    },
                );
            } else {
                let slot = self.fresh_tmp();
                let lt = pty.llvm_name(self.opts.target);
                writeln!(self.entry_allocas, "  {slot} = alloca {lt}").unwrap();
                writeln!(self.body_ir, "  store {lt} %arg_{pname}, ptr {slot}").unwrap();
                fctx.locals.insert(
                    pname.clone(),
                    LocalSlot {
                        ptr: slot,
                        ty: pty.clone(),
                    },
                );
            }
        }

        // Load `@__dm_mock_id` from `%self`
        let id_gep = self.fresh_tmp();
        let inst_id = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {id_gep} = getelementptr inbounds %struct.{mock_struct}, ptr %self, i32 0, i32 0"
        )
        .unwrap();
        writeln!(self.body_ir, "  {inst_id} = load i64, ptr {id_gep}").unwrap();

        let target_key = format!("inst::{mock_struct}::{}", m.name);
        let display_name = format!("Mock({trait_name})#{}", m.name);
        let param_vals: Vec<(String, CgTy)> = meta
            .params
            .iter()
            .map(|(_, n, t)| (fctx.locals[n].ptr.clone(), t.clone()))
            .collect();
        let self_ty = CgTy::Struct(mock_struct.to_string());

        self.emit_mock_dispatch_prologue_core(
            &target_key,
            &inst_id,
            Some(("%self", &self_ty)),
            &param_vals,
            &meta.ret,
            true, // always check dispatch even if no global rule yet (to catch unexpected calls)
            &mut fctx,
        );

        // Fallback when `action == 0` (no stub configured):
        if let Some(ref body) = m.body {
            // Trait has a default implementation -> run it!
            match body {
                FnBody::Expr(e) => {
                    let v = self.emit_expr(e, &mut fctx);
                    if !fctx.terminated {
                        if matches!(meta.ret, CgTy::Void) {
                            self.emit_return_val(None, &mut fctx);
                        } else {
                            self.emit_return_val(Some(v), &mut fctx);
                        }
                    }
                }
                FnBody::Block(stmts) => {
                    let len = stmts.len();
                    for (idx, s) in stmts.iter().enumerate() {
                        if fctx.terminated {
                            break;
                        }
                        if idx + 1 == len && !matches!(meta.ret, CgTy::Void) {
                            if let StmtKind::Expr(e) = &s.kind {
                                fctx.expected_ty = Some(meta.ret.clone());
                                let v = self.emit_expr(e, &mut fctx);
                                fctx.expected_ty = None;
                                self.emit_return_val(Some(v), &mut fctx);
                                continue;
                            }
                        }
                        self.emit_stmt(s, &mut fctx);
                    }
                    if !fctx.terminated {
                        if matches!(meta.ret, CgTy::Void) {
                            self.emit_return_val(None, &mut fctx);
                        } else {
                            let z = self.zero_val(&meta.ret);
                            self.emit_return_val(Some(z), &mut fctx);
                        }
                    }
                }
            }
        } else if matches!(meta.ret, CgTy::Void) {
            self.emit_return_val(None, &mut fctx);
        } else {
            let name_str = self.emit_const_dmstr(&display_name);
            let args_fmt = self.emit_format_arg_list(&param_vals, &mut fctx);
            let args_dmstr = self.emit_dmstring_as_dmstr(&args_fmt);
            writeln!(
                self.body_ir,
                "  call void @dm_mock_unexpected_call(ptr {}, ptr {})",
                name_str.reg, args_dmstr.reg
            )
            .unwrap();
            self.emit_drop_call(&args_fmt.reg, &CgTy::DmString);
            let z = self.zero_val(&meta.ret);
            self.emit_return_val(Some(z), &mut fctx);
        }

        let fn_body = std::mem::replace(&mut self.body_ir, saved_body);
        self.body_ir.push_str(&self.entry_allocas);
        self.body_ir.push_str(&fn_body);
        writeln!(self.body_ir, "}}").unwrap();
    }

    fn make_fresh_fn_ctx(
        &self,
        fn_name: &str,
        llvm_name: &str,
        owner: Option<&str>,
        ret_ty: CgTy,
    ) -> FnEmitCtx {
        FnEmitCtx {
            fn_name: fn_name.to_string(),
            llvm_name: llvm_name.to_string(),
            is_tail_recursive: false,
            is_verified: false,
            in_trusted_block: false,
            saturating_mode: false,
            active_cpu_features: Vec::new(),
            task_env_ty: None,
            immutable_param_bounds: HashMap::new(),
            owner: owner.map(|s| s.to_string()),
            ret_ty,
            ret_binding: "result".to_string(),
            locals: HashMap::new(),
            old_snapshots: HashMap::new(),
            contracts: Vec::new(),
            defers: Vec::new(),
            drop_scopes: vec![Vec::new()],
            task_scopes: Vec::new(),
            loop_stack: Vec::new(),
            yield_stack: Vec::new(),
            inline_ret_stack: Vec::new(),
            narrowed_option_origins: HashMap::new(),
            terminated: false,
            subst: HashMap::new(),
            expected_ty: None,
            mock_builders: HashMap::new(),
            coalesced_array_bounds: HashMap::new(),
            unchecked_arrays: HashMap::new(),
            in_versioned_loop: false,
            ret_by_val: false,
            rvo_dest: None,
            allow_verified_opts: false,
            verified_in_bounds: HashSet::new(),
            stack_promoted_arrays: HashMap::new(),
            active_stack_promoted_arrays: HashSet::new(),
        }
    }

    // ========================================================================
    // 2. Prologue Instrumentation on Mocked Demantoid Functions & Methods
    // ========================================================================

    /// Returns the canonical mock target key if this function/method is mocked in this test build.
    pub(crate) fn mocked_target_key_for_fn(
        &self,
        f: &FnDecl,
        owner: Option<&str>,
        has_self: bool,
    ) -> Option<String> {
        if !self.is_test || self.mocked_targets.is_empty() {
            return None;
        }
        if f.modifiers.is_gpu || f.modifiers.is_gpu_kernel || f.name == "main" {
            return None;
        }
        if let Some(o) = owner {
            let inst_key = format!("inst::{o}::{}", f.name);
            if has_self && self.mocked_targets.contains(&inst_key) {
                return Some(inst_key);
            }
            let static_key = format!("static::{o}::{}", f.name);
            if self.mocked_targets.contains(&static_key) {
                return Some(static_key);
            }
            if self.mocked_targets.contains(&inst_key) {
                return Some(inst_key);
            }
            None
        } else {
            let mod_key = format!("mod::{}::{}", self.current_module, f.name);
            if self.mocked_targets.contains(&mod_key) {
                return Some(mod_key);
            }
            let fn_key = format!("fn::{}", f.name);
            if self.mocked_targets.contains(&fn_key) {
                return Some(fn_key);
            }
            None
        }
    }

    /// Emits the fast-path mock dispatch prologue at the top of a mocked function/method.
    pub(crate) fn maybe_emit_fn_mock_prologue(
        &mut self,
        f: &FnDecl,
        owner: Option<&str>,
        meta: &FnMeta,
        fctx: &mut FnEmitCtx,
    ) {
        let has_self = owner.is_some();
        let Some(target_key) = self.mocked_target_key_for_fn(f, owner, has_self) else {
            return;
        };

        let inst_id_reg = if let Some(o) = owner {
            if let Some(layout) = self.structs.get(o).cloned() {
                if let Some(id_idx) = layout.fields.iter().position(|(n, _)| n == "__dm_mock_id") {
                    let lidx = layout.llvm_field_idx(id_idx);
                    let gep = self.fresh_tmp();
                    let ld = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %struct.{o}, ptr %self, i32 0, i32 {lidx}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {ld} = load i64, ptr {gep}").unwrap();
                    ld
                } else if layout.repr_c && self.instance_mocked_structs.contains(o) {
                    let p = self.fresh_tmp();
                    writeln!(self.body_ir, "  {p} = ptrtoint ptr %self to i64").unwrap();
                    p
                } else {
                    "0".to_string()
                }
            } else {
                "0".to_string()
            }
        } else {
            "0".to_string()
        };

        let self_ty_opt = owner.map(|o| self.owner_cgty(o));
        let self_ref = self_ty_opt.as_ref().map(|t| ("%self", t));
        let param_vals: Vec<(String, CgTy)> = meta
            .params
            .iter()
            .map(|(_, n, t)| (fctx.locals[n].ptr.clone(), t.clone()))
            .collect();

        self.emit_mock_dispatch_prologue_core(
            &target_key,
            &inst_id_reg,
            self_ref,
            &param_vals,
            &meta.ret,
            false,
            fctx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_mock_dispatch_prologue_core(
        &mut self,
        target_key: &str,
        inst_id_reg: &str,
        self_info: Option<(&str, &CgTy)>,
        param_ptrs: &[(String, CgTy)],
        ret_ty: &CgTy,
        always_enter: bool,
        fctx: &mut FnEmitCtx,
    ) {
        let hash = mock_target_hash(target_key);
        let sz = self.opts.target.size_ty();
        let lbl_check = self.fresh_lbl("mock_check");
        let lbl_ret = self.fresh_lbl("mock_ret");
        let lbl_cb = self.fresh_lbl("mock_cb");
        let lbl_orig = self.fresh_lbl("mock_orig");

        if !always_enter {
            let has_t = self.fresh_tmp();
            let cond = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {has_t} = call i32 @dm_mock_has_target(i64 {hash})"
            )
            .unwrap();
            writeln!(self.body_ir, "  {cond} = icmp ne i32 {has_t}, 0").unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {cond}, label %{lbl_check}, label %{lbl_orig}"
            )
            .unwrap();
            writeln!(self.body_ir, "{lbl_check}:").unwrap();
        }

        // Pack argument pointers into `[N x ptr]`
        let n_args = param_ptrs.len();
        let arg_arr_ptr = if n_args > 0 {
            let arr = self.fresh_tmp();
            writeln!(self.entry_allocas, "  {arr} = alloca [{n_args} x ptr]").unwrap();
            for (i, (pptr, _)) in param_ptrs.iter().enumerate() {
                let g = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {g} = getelementptr inbounds [{n_args} x ptr], ptr {arr}, i32 0, i32 {i}"
                )
                .unwrap();
                writeln!(self.body_ir, "  store ptr {pptr}, ptr {g}").unwrap();
            }
            arr
        } else {
            "null".to_string()
        };

        // Format arguments for diagnostic recording
        let fmt_str = self.emit_format_arg_list(param_ptrs, fctx);
        let fmt_dmstr = self.emit_dmstring_as_dmstr(&fmt_str);

        // Allocate out_ret, out_fn, out_env slots
        let out_ret_ptr = if matches!(ret_ty, CgTy::Void) {
            "null".to_string()
        } else {
            let slot = self.fresh_tmp();
            let rlt = ret_ty.llvm_name(self.opts.target);
            writeln!(self.entry_allocas, "  {slot} = alloca {rlt}").unwrap();
            slot
        };
        let out_fn_slot = self.fresh_tmp();
        let out_env_slot = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {out_fn_slot} = alloca ptr").unwrap();
        writeln!(self.entry_allocas, "  {out_env_slot} = alloca ptr").unwrap();

        let action = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {action} = call i32 @dm_mock_dispatch(i64 {hash}, i64 {inst_id_reg}, ptr {arg_arr_ptr}, {sz} {n_args}, ptr {}, ptr {out_ret_ptr}, ptr {out_fn_slot}, ptr {out_env_slot})",
            fmt_dmstr.reg
        )
        .unwrap();
        self.emit_drop_call(&fmt_str.reg, &CgTy::DmString);

        writeln!(
            self.body_ir,
            "  switch i32 {action}, label %{lbl_orig} [ i32 1, label %{lbl_ret} i32 2, label %{lbl_cb} ]"
        )
        .unwrap();

        // Branch 1: return stubbed value from `out_ret_ptr`
        writeln!(self.body_ir, "{lbl_ret}:").unwrap();
        if matches!(ret_ty, CgTy::Void) {
            self.emit_return_val(None, fctx);
        } else if ret_ty.is_aggregate() {
            self.emit_return_val(
                Some(Val {
                    reg: out_ret_ptr.clone(),
                    ty: ret_ty.clone(),
                }),
                fctx,
            );
        } else {
            let rlt = ret_ty.llvm_name(self.opts.target);
            let ld = self.fresh_tmp();
            writeln!(self.body_ir, "  {ld} = load {rlt}, ptr {out_ret_ptr}").unwrap();
            self.emit_return_val(
                Some(Val {
                    reg: ld,
                    ty: ret_ty.clone(),
                }),
                fctx,
            );
        }
        fctx.terminated = false;

        // Branch 2: call dynamic `to_call` callback `fn(ptr %env, ptr %self_or_null, ptr %arg_ptrs, ptr %out_ret)`
        writeln!(self.body_ir, "{lbl_cb}:").unwrap();
        let cb_fn = self.fresh_tmp();
        let cb_env = self.fresh_tmp();
        writeln!(self.body_ir, "  {cb_fn} = load ptr, ptr {out_fn_slot}").unwrap();
        writeln!(self.body_ir, "  {cb_env} = load ptr, ptr {out_env_slot}").unwrap();
        let self_ptr = self_info.map(|(p, _)| p).unwrap_or("null");
        writeln!(
            self.body_ir,
            "  call void {cb_fn}(ptr {cb_env}, ptr {self_ptr}, ptr {arg_arr_ptr}, ptr {out_ret_ptr})"
        )
        .unwrap();
        if matches!(ret_ty, CgTy::Void) {
            self.emit_return_val(None, fctx);
        } else if ret_ty.is_aggregate() {
            self.emit_return_val(
                Some(Val {
                    reg: out_ret_ptr,
                    ty: ret_ty.clone(),
                }),
                fctx,
            );
        } else {
            let rlt = ret_ty.llvm_name(self.opts.target);
            let ld = self.fresh_tmp();
            writeln!(self.body_ir, "  {ld} = load {rlt}, ptr {out_ret_ptr}").unwrap();
            self.emit_return_val(
                Some(Val {
                    reg: ld,
                    ty: ret_ty.clone(),
                }),
                fctx,
            );
        }
        fctx.terminated = false;

        // Branch 0: original implementation continues here!
        writeln!(self.body_ir, "{lbl_orig}:").unwrap();
    }

    // ========================================================================
    // 3. Call-Site Mock Interception for `extern_spec` & Builtins (`Clock.*`)
    // ========================================================================

    /// Wraps a mocked `extern_spec` call (`kvm_abi.open_rw`, `kvm_abi.fsync_fd`, `kvm_abi.unlink_path`).
    pub(crate) fn try_emit_mocked_extern_call(
        &mut self,
        emeta: &ExternFnMeta,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        if !self.is_test {
            return None;
        }
        let target_key = format!("mod::{}::{}", emeta.lib_name, emeta.method_name);
        if !self.mocked_targets.contains(&target_key) {
            return None;
        }

        // Evaluate arguments once so both mock dispatch and original C call share them!
        let mut param_ptrs: Vec<(String, CgTy)> = Vec::new();
        let mut evaluated_vals: Vec<(Val, bool)> = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let pty = emeta
                .params
                .get(i)
                .map(|(_, _, t)| t.clone())
                .unwrap_or(CgTy::I64);
            let is_mut = emeta
                .params
                .get(i)
                .is_some_and(|(m, _, _)| *m == ParamMode::Mut);
            if is_mut {
                let inner = match &a.value.kind {
                    ExprKind::Unary {
                        op: UnaryOp::Mut,
                        expr,
                    } => expr.as_ref(),
                    _ => &a.value,
                };
                if let Some((ptr, ty)) = self.emit_lvalue_ptr(inner, fctx) {
                    param_ptrs.push((ptr.clone(), ty.clone()));
                    evaluated_vals.push((Val { reg: ptr, ty }, true));
                    continue;
                }
            }
            let v = self.emit_expr(&a.value, fctx);
            let cv = self.coerce_val(v, &pty);
            let slot = self.val_to_slot_ptr(&cv);
            param_ptrs.push((slot, pty));
            evaluated_vals.push((cv, false));
        }

        Some(self.emit_inline_mock_wrap(
            &target_key,
            &param_ptrs,
            &emeta.ret,
            fctx,
            |cg, fctx| cg.emit_extern_call_with_eval_vals(emeta, &evaluated_vals, fctx),
        ))
    }

    /// Wraps a mocked `Clock.monotonic_ns` / `Clock.now_ms` builtin call.
    pub(crate) fn try_emit_mocked_clock_call(
        &mut self,
        method: &str,
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        if !self.is_test {
            return None;
        }
        let target_key = format!("static::Clock::{method}");
        if !self.mocked_targets.contains(&target_key) {
            return None;
        }
        let rt_sym = match method {
            "monotonic_ns" => "@dm_rt_time_monotonic_ns",
            "now_ms" => "@dm_rt_time_now_ms",
            _ => return None,
        };
        Some(self.emit_inline_mock_wrap(&target_key, &[], &CgTy::I64, fctx, |cg, _| {
            let t = cg.fresh_tmp();
            writeln!(cg.body_ir, "  {t} = call i64 {rt_sym}()").unwrap();
            Val {
                reg: t,
                ty: CgTy::I64,
            }
        }))
    }

    fn emit_inline_mock_wrap<F>(
        &mut self,
        target_key: &str,
        param_ptrs: &[(String, CgTy)],
        ret_ty: &CgTy,
        fctx: &mut FnEmitCtx,
        emit_orig: F,
    ) -> Val
    where
        F: FnOnce(&mut Self, &mut FnEmitCtx) -> Val,
    {
        let hash = mock_target_hash(target_key);
        let sz = self.opts.target.size_ty();
        let lbl_check = self.fresh_lbl("imock_check");
        let lbl_cb = self.fresh_lbl("imock_cb");
        let lbl_orig = self.fresh_lbl("imock_orig");
        let lbl_done = self.fresh_lbl("imock_done");

        let res_slot = if matches!(ret_ty, CgTy::Void) {
            "null".to_string()
        } else {
            let s = self.fresh_tmp();
            let rlt = ret_ty.llvm_name(self.opts.target);
            writeln!(self.entry_allocas, "  {s} = alloca {rlt}").unwrap();
            s
        };

        let has_t = self.fresh_tmp();
        let cond = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {has_t} = call i32 @dm_mock_has_target(i64 {hash})"
        )
        .unwrap();
        writeln!(self.body_ir, "  {cond} = icmp ne i32 {has_t}, 0").unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cond}, label %{lbl_check}, label %{lbl_orig}"
        )
        .unwrap();

        writeln!(self.body_ir, "{lbl_check}:").unwrap();
        let n_args = param_ptrs.len();
        let arg_arr_ptr = if n_args > 0 {
            let arr = self.fresh_tmp();
            writeln!(self.entry_allocas, "  {arr} = alloca [{n_args} x ptr]").unwrap();
            for (i, (pptr, _)) in param_ptrs.iter().enumerate() {
                let g = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {g} = getelementptr inbounds [{n_args} x ptr], ptr {arr}, i32 0, i32 {i}"
                )
                .unwrap();
                writeln!(self.body_ir, "  store ptr {pptr}, ptr {g}").unwrap();
            }
            arr
        } else {
            "null".to_string()
        };

        let fmt_str = self.emit_format_arg_list(param_ptrs, fctx);
        let fmt_dmstr = self.emit_dmstring_as_dmstr(&fmt_str);
        let out_fn_slot = self.fresh_tmp();
        let out_env_slot = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {out_fn_slot} = alloca ptr").unwrap();
        writeln!(self.entry_allocas, "  {out_env_slot} = alloca ptr").unwrap();

        let action = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {action} = call i32 @dm_mock_dispatch(i64 {hash}, i64 0, ptr {arg_arr_ptr}, {sz} {n_args}, ptr {}, ptr {res_slot}, ptr {out_fn_slot}, ptr {out_env_slot})",
            fmt_dmstr.reg
        )
        .unwrap();
        self.emit_drop_call(&fmt_str.reg, &CgTy::DmString);

        writeln!(
            self.body_ir,
            "  switch i32 {action}, label %{lbl_orig} [ i32 1, label %{lbl_done} i32 2, label %{lbl_cb} ]"
        )
        .unwrap();

        writeln!(self.body_ir, "{lbl_cb}:").unwrap();
        let cb_fn = self.fresh_tmp();
        let cb_env = self.fresh_tmp();
        writeln!(self.body_ir, "  {cb_fn} = load ptr, ptr {out_fn_slot}").unwrap();
        writeln!(self.body_ir, "  {cb_env} = load ptr, ptr {out_env_slot}").unwrap();
        writeln!(
            self.body_ir,
            "  call void {cb_fn}(ptr {cb_env}, ptr null, ptr {arg_arr_ptr}, ptr {res_slot})"
        )
        .unwrap();
        writeln!(self.body_ir, "  br label %{lbl_done}").unwrap();

        writeln!(self.body_ir, "{lbl_orig}:").unwrap();
        let orig_val = emit_orig(self, fctx);
        if !matches!(ret_ty, CgTy::Void) {
            let cv = self.coerce_val(orig_val, ret_ty);
            self.store_into_ptr(&res_slot, &cv);
        }
        writeln!(self.body_ir, "  br label %{lbl_done}").unwrap();

        writeln!(self.body_ir, "{lbl_done}:").unwrap();
        if matches!(ret_ty, CgTy::Void) {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        } else if ret_ty.is_aggregate() {
            Val {
                reg: res_slot,
                ty: ret_ty.clone(),
            }
        } else {
            let rlt = ret_ty.llvm_name(self.opts.target);
            let ld = self.fresh_tmp();
            writeln!(self.body_ir, "  {ld} = load {rlt}, ptr {res_slot}").unwrap();
            Val {
                reg: ld,
                ty: ret_ty.clone(),
            }
        }
    }

    // ========================================================================
    // 4. MVS-Safe Clone / Drop / Eq / Format Thunk Generators
    // ========================================================================

    fn val_to_slot_ptr(&mut self, val: &Val) -> String {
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

    fn emit_const_dmstr(&mut self, text: &str) -> Val {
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

    fn emit_dmstring_as_dmstr(&mut self, s: &Val) -> Val {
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

    fn get_or_emit_mock_clone_fn(&mut self, ty: &CgTy) -> String {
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

    fn get_or_emit_mock_drop_fn(&mut self, ty: &CgTy) -> String {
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

    fn get_or_emit_mock_eq_fn(&mut self, actual_ty: &CgTy, expected_ty: &CgTy) -> String {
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

    fn emit_value_eq(&mut self, lv: Val, rv: Val) -> Val {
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

    fn emit_format_arg_list(&mut self, args: &[(String, CgTy)], fctx: &mut FnEmitCtx) -> Val {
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

    fn emit_push_formatted_val(&mut self, buf_ptr: &str, val: &Val, _fctx: &mut FnEmitCtx) {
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

    fn resolve_factory_chain_cg(&self, name: &str) -> Vec<FactoryDecl> {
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

    fn emit_factory_build_list(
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

    fn emit_factory_build_one(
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
            let ctx_layout = self.compute_struct_layout(ctx_fields, None);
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

    fn emit_inline_block_value(&mut self, stmts: &[Stmt], expected: &CgTy, fctx: &mut FnEmitCtx) -> Val {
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

    fn emit_mock_rule_create(&mut self, target: &Expr, kind_code: i32, fctx: &mut FnEmitCtx) -> Val {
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

    fn resolve_mock_target_cg(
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

    fn emit_mock_add_matcher(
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

    fn emit_narrow_range_pred_thunk(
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

    fn collect_captured_locals(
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
    fn pack_mock_capture_env(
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
        let layout = self.compute_struct_layout(captures.to_vec(), None);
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

    fn emit_mock_pred_thunk(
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

    fn emit_mock_to_call_thunk(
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
                let ll = inner_ty.llvm_name(self.opts.target);
                let g0 = self.fresh_tmp();
                let tag = self.fresh_tmp();
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {g0} = getelementptr inbounds {ll}, ptr {}, i32 0, i32 0", actual.reg).unwrap();
                writeln!(self.body_ir, "  {tag} = load i8, ptr {g0}").unwrap();
                let pred = if field == "to_be_some" { "ne" } else { "eq" };
                writeln!(self.body_ir, "  {cmp} = icmp {pred} i8 {tag}, 0").unwrap();
                emit_fail_if_false(
                    self,
                    Val { reg: cmp, ty: CgTy::I1 },
                    if field == "to_be_some" { "expected Some(...), got None" } else { "expected None, got Some(...)" },
                );
            }
            "to_be_some_eq" => {
                if let CgTy::Option(ref elem_ty) = inner_ty {
                    let ll = inner_ty.llvm_name(self.opts.target);
                    let g0 = self.fresh_tmp();
                    let tag = self.fresh_tmp();
                    let is_some = self.fresh_tmp();
                    let lbl_check = self.fresh_lbl("opt_eq_chk");
                    let lbl_fail = self.fresh_lbl("opt_eq_fail");
                    let lbl_ok = self.fresh_lbl("opt_eq_ok");
                    writeln!(self.body_ir, "  {g0} = getelementptr inbounds {ll}, ptr {}, i32 0, i32 0", actual.reg).unwrap();
                    writeln!(self.body_ir, "  {tag} = load i8, ptr {g0}").unwrap();
                    writeln!(self.body_ir, "  {is_some} = icmp ne i8 {tag}, 0").unwrap();
                    writeln!(self.body_ir, "  br i1 {is_some}, label %{lbl_check}, label %{lbl_fail}").unwrap();
                    writeln!(self.body_ir, "{lbl_check}:").unwrap();
                    let g1 = self.fresh_tmp();
                    writeln!(self.body_ir, "  {g1} = getelementptr inbounds {ll}, ptr {}, i32 0, i32 1", actual.reg).unwrap();
                    let payload = if elem_ty.is_aggregate() {
                        Val { reg: g1, ty: elem_ty.as_ref().clone() }
                    } else {
                        let elt = elem_ty.llvm_name(self.opts.target);
                        let ld = self.fresh_tmp();
                        writeln!(self.body_ir, "  {ld} = load {elt}, ptr {g1}").unwrap();
                        Val { reg: ld, ty: elem_ty.as_ref().clone() }
                    };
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
