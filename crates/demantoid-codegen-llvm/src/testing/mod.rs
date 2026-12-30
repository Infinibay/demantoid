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
use demantoid_typeck::mock_target_hash;

use crate::{
    CgTy, ExternFnMeta, FnEmitCtx, FnMeta, LlvmCodegen, LocalSlot, Val,
};

mod mocks_expect;
mod thunks_factories;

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
            let layout = self.compute_struct_layout(
                vec![("__dm_mock_id".to_string(), CgTy::U64)],
                None,
                false,
                false,
            );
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

    pub(crate) fn emit_single_trait_mock_method(&mut self, trait_name: &str, mock_struct: &str, m: &FnDecl) {
        let meta = self.build_fn_meta(m, Some(mock_struct), None, &HashMap::new());
        self.tmp_counter = 0;
        self.lbl_counter = 0;
        self.sym_to_module
            .insert(meta.llvm_name.clone(), self.root_module.clone());
        self.root_fn_syms.insert(meta.llvm_name.clone());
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

    pub(crate) fn make_fresh_fn_ctx(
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
            in_io_scope: false,
            lock_guards: Vec::new(),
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
    pub(crate) fn emit_mock_dispatch_prologue_core(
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

    pub(crate) fn emit_inline_mock_wrap<F>(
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
}
