use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use demantoid_ast::*;
use demantoid_opt::OptLevel;

use crate::*;

impl LlvmCodegen {
    pub(crate) fn emit_lambda(
        &mut self,
        params: &[String],
        param_types: &[Option<TypeExpr>],
        ret_ty_ast: Option<&TypeExpr>,
        body: &Expr,
        block_body: Option<&[Stmt]>,
        outer_fctx: &FnEmitCtx,
    ) -> Val {
        let (exp_params, exp_ret): (Option<Vec<CgTy>>, Option<CgTy>) =
            match &outer_fctx.expected_ty {
                Some(CgTy::Fn {
                    params: ep,
                    ret: er,
                }) => (Some(ep.clone()), Some(er.as_ref().clone())),
                _ => (None, None),
            };

        let mut param_cgtys = Vec::with_capacity(params.len());
        for i in 0..params.len() {
            let pty = param_types
                .get(i)
                .and_then(|o| o.as_ref())
                .map(|te| self.lower_type(te, &outer_fctx.subst))
                .or_else(|| exp_params.as_ref().and_then(|ep| ep.get(i).cloned()))
                .unwrap_or(CgTy::I64);
            param_cgtys.push(pty);
        }

        let explicit_or_exp_ret: Option<CgTy> = ret_ty_ast
            .map(|te| self.lower_type(te, &outer_fctx.subst))
            .or(exp_ret);

        let lambda_id = self.lambda_counter;
        self.lambda_counter += 1;
        let parent_tag = sanitize_sym(&outer_fctx.llvm_name);
        let llvm_name = format!("__dm_lambda_{parent_tag}_{lambda_id}");

        let saved_body = std::mem::take(&mut self.body_ir);
        let saved_allocas = std::mem::take(&mut self.entry_allocas);
        let saved_tmp = self.tmp_counter;
        let saved_lbl = self.lbl_counter;
        let saved_lambda = self.lambda_counter;
        self.tmp_counter = 0;
        self.lbl_counter = 0;
        self.lambda_counter = 0;

        let initial_ret = explicit_or_exp_ret.clone().unwrap_or(CgTy::I64);
        let mut lctx = FnEmitCtx {
            fn_name: llvm_name.clone(),
            llvm_name: llvm_name.clone(),
            is_tail_recursive: false,
            is_verified: false,
            in_trusted_block: outer_fctx.in_trusted_block,
            saturating_mode: outer_fctx.saturating_mode,
            active_cpu_features: outer_fctx.active_cpu_features.clone(),
            task_env_ty: None,
            immutable_param_bounds: HashMap::new(),
            owner: None,
            ret_ty: initial_ret.clone(),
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
            subst: outer_fctx.subst.clone(),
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

        for (pname, pty) in params.iter().zip(param_cgtys.iter()) {
            if pty.is_aggregate() {
                lctx.locals.insert(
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
                lctx.locals.insert(
                    pname.clone(),
                    LocalSlot {
                        ptr: slot,
                        ty: pty.clone(),
                    },
                );
            }
        }

        let final_ret_ty: CgTy;
        if let Some(stmts) = block_body {
            let inferred_ret = explicit_or_exp_ret.unwrap_or_else(|| {
                if stmts
                    .last()
                    .is_some_and(|s| matches!(s.kind, StmtKind::Expr(_) | StmtKind::Return { value: Some(_), .. }))
                {
                    CgTy::I64
                } else {
                    CgTy::Void
                }
            });
            lctx.ret_ty = inferred_ret.clone();
            let len = stmts.len();
            for (idx, stmt) in stmts.iter().enumerate() {
                if lctx.terminated {
                    break;
                }
                let is_tail = idx + 1 == len;
                if is_tail && !matches!(lctx.ret_ty, CgTy::Void) {
                    if let StmtKind::Expr(e) = &stmt.kind {
                        lctx.expected_ty = Some(lctx.ret_ty.clone());
                        let v = self.emit_expr(e, &mut lctx);
                        lctx.expected_ty = None;
                        self.mark_expr_escaped(e, &mut lctx);
                        self.emit_return_val(Some(v), &mut lctx);
                        continue;
                    }
                }
                self.emit_stmt(stmt, &mut lctx);
            }
            if !lctx.terminated {
                if matches!(lctx.ret_ty, CgTy::Void) {
                    self.emit_return_val(None, &mut lctx);
                } else {
                    let def = self.zero_val(&lctx.ret_ty);
                    self.emit_return_val(Some(def), &mut lctx);
                }
            }
            final_ret_ty = lctx.ret_ty.clone();
        } else {
            lctx.expected_ty = explicit_or_exp_ret.clone();
            let v = self.emit_expr(body, &mut lctx);
            lctx.expected_ty = None;
            final_ret_ty = explicit_or_exp_ret.unwrap_or_else(|| v.ty.clone());
            lctx.ret_ty = final_ret_ty.clone();
            self.mark_expr_escaped(body, &mut lctx);
            if matches!(final_ret_ty, CgTy::Void) {
                self.emit_return_val(None, &mut lctx);
            } else {
                self.emit_return_val(Some(v), &mut lctx);
            }
        }

        let ret_is_agg = final_ret_ty.is_aggregate();
        let ret_ll = if ret_is_agg || matches!(final_ret_ty, CgTy::Void) {
            "void".to_string()
        } else {
            final_ret_ty.llvm_name(self.opts.target)
        };
        let mut sig_parts = Vec::new();
        if ret_is_agg {
            sig_parts.push("ptr %_ret".to_string());
        }
        for (pname, pty) in params.iter().zip(param_cgtys.iter()) {
            if pty.is_aggregate() {
                sig_parts.push(format!("ptr %arg_{pname}"));
            } else {
                sig_parts.push(format!("{} %arg_{pname}", pty.llvm_name(self.opts.target)));
            }
        }

        let lambda_body = std::mem::replace(&mut self.body_ir, saved_body);
        let lambda_allocas = std::mem::replace(&mut self.entry_allocas, saved_allocas);
        self.tmp_counter = saved_tmp;
        self.lbl_counter = saved_lbl;
        self.lambda_counter = saved_lambda;

        writeln!(
            self.outlined_fns,
            "define internal {ret_ll} @{llvm_name}({}) #0 {{",
            sig_parts.join(", ")
        )
        .unwrap();
        writeln!(self.outlined_fns, "entry:").unwrap();
        self.outlined_fns.push_str(&lambda_allocas);
        self.outlined_fns.push_str(&lambda_body);
        writeln!(self.outlined_fns, "}}\n").unwrap();

        Val {
            reg: format!("@{llvm_name}"),
            ty: CgTy::Fn {
                params: param_cgtys,
                ret: Box::new(final_ret_ty),
            },
        }
    }

    pub(crate) fn emit_indirect_call(
        &mut self,
        fn_val: Val,
        params: &[CgTy],
        ret: &CgTy,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let mut call_parts = Vec::new();
        let ret_slot = if ret.is_aggregate() {
            let s = self.alloc_agg(ret);
            call_parts.push(format!("ptr {}", s.reg));
            Some(s)
        } else {
            None
        };
        for (i, pty) in params.iter().enumerate() {
            let aval = if let Some(a) = args.get(i) {
                let prev = fctx.expected_ty.replace(pty.clone());
                let v = self.emit_expr(&a.value, fctx);
                fctx.expected_ty = prev;
                v
            } else {
                self.zero_val(pty)
            };
            let cv = self.coerce_val(aval, pty);
            if pty.is_aggregate() {
                call_parts.push(format!("ptr {}", cv.reg));
            } else {
                call_parts.push(format!("{} {}", pty.llvm_name(self.opts.target), cv.reg));
            }
        }

        if let Some(rs) = ret_slot {
            writeln!(
                self.body_ir,
                "  call void {}({})",
                fn_val.reg,
                call_parts.join(", ")
            )
            .unwrap();
            rs
        } else if matches!(ret, CgTy::Void) {
            writeln!(
                self.body_ir,
                "  call void {}({})",
                fn_val.reg,
                call_parts.join(", ")
            )
            .unwrap();
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        } else {
            let t = self.fresh_tmp();
            let rll = ret.llvm_name(self.opts.target);
            writeln!(
                self.body_ir,
                "  {t} = call {rll} {}({})",
                fn_val.reg,
                call_parts.join(", ")
            )
            .unwrap();
            Val {
                reg: t,
                ty: ret.clone(),
            }
        }
    }

    pub(crate) fn emit_env_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "args_count" => {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i64 @dm_rt_args_count()").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I64,
                }
            }
            "arg" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let iv = self.coerce_val(v, &CgTy::I64);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_args_get(ptr {}, i64 {})",
                    out.reg, iv.reg
                )
                .unwrap();
                out
            }
            "get" if !args.is_empty() => {
                let nv = self.emit_expr(&args[0].value, fctx);
                let ns = self.string_to_str(&nv);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_env_get(ptr {}, ptr {})",
                    out.reg, ns.reg
                )
                .unwrap();
                out
            }
            "has?" if !args.is_empty() => {
                let nv = self.emit_expr(&args[0].value, fctx);
                let ns = self.string_to_str(&nv);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i1 @dm_rt_env_has(ptr {})",
                    ns.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I1,
                }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            },
        }
    }

    fn is_ffi_call_c_ret_ty(ty: &CgTy) -> bool {
        matches!(
            ty,
            CgTy::Void
                | CgTy::I1
                | CgTy::Char
                | CgTy::I8
                | CgTy::I16
                | CgTy::I32
                | CgTy::I64
                | CgTy::I128
                | CgTy::U8
                | CgTy::U16
                | CgTy::U32
                | CgTy::U64
                | CgTy::U128
                | CgTy::F32
                | CgTy::F64
                | CgTy::RawPtr
        )
    }

    pub(crate) fn emit_ffi_call(
        &mut self,
        method: &str,
        type_args: &[TypeArg],
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        match method {
            "null" => Val {
                reg: "null".to_string(),
                ty: CgTy::RawPtr,
            },
            "ptr_add" if args.len() >= 2 => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let ov = self.emit_expr(&args[1].value, fctx);
                let p = self.coerce_val(pv, &CgTy::RawPtr);
                let off = self.coerce_val(ov, &CgTy::I64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = getelementptr i8, ptr {}, i64 {}",
                    p.reg, off.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::RawPtr,
                }
            }
            "null?" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let p = self.coerce_val(v, &CgTy::RawPtr);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = icmp eq ptr {}, null", p.reg).unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I1,
                }
            }
            "from_cstr" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let p = self.coerce_val(v, &CgTy::RawPtr);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_ffi_from_cstr(ptr {}, ptr {})",
                    out.reg, p.reg
                )
                .unwrap();
                out
            }
            "bytes_from_ptr" if args.len() >= 2 => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let lv = self.emit_expr(&args[1].value, fctx);
                let p = self.coerce_val(pv, &CgTy::RawPtr);
                let n = self.coerce_size(lv);
                let out = self.alloc_agg(&CgTy::DmBytes);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_ffi_bytes_from_ptr(ptr {}, ptr {}, {sz} {})",
                    out.reg, p.reg, n.reg
                )
                .unwrap();
                out
            }
            "string_from_ptr" if args.len() >= 2 => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let lv = self.emit_expr(&args[1].value, fctx);
                let p = self.coerce_val(pv, &CgTy::RawPtr);
                let n = self.coerce_size(lv);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_ffi_string_from_ptr(ptr {}, ptr {}, {sz} {})",
                    out.reg, p.reg, n.reg
                )
                .unwrap();
                out
            }
            "cstr_len" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let p = self.coerce_val(v, &CgTy::RawPtr);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call {sz} @dm_rt_ffi_cstr_len(ptr {})",
                    p.reg
                )
                .unwrap();
                self.from_size_val(t)
            }
            "alloc" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let t = self.fresh_tmp();
                if self.freestanding && self.alloc_handler_sym.is_some() {
                    let n64 = self.coerce_val(v, &CgTy::U64);
                    writeln!(
                        self.body_ir,
                        "  {t} = call ptr @dm_kernel_alloc(i64 {}, i64 16)",
                        n64.reg
                    )
                    .unwrap();
                } else {
                    let n = self.coerce_size(v);
                    writeln!(
                        self.body_ir,
                        "  {t} = call ptr @dm_rt_ffi_alloc({sz} {})",
                        n.reg
                    )
                    .unwrap();
                }
                Val {
                    reg: t,
                    ty: CgTy::RawPtr,
                }
            }
            "free" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let p = self.coerce_val(v, &CgTy::RawPtr);
                if self.freestanding && self.free_handler_sym.is_some() {
                    writeln!(
                        self.body_ir,
                        "  call void @dm_kernel_free(ptr {}, i64 0, i64 16)",
                        p.reg
                    )
                    .unwrap();
                } else {
                    writeln!(self.body_ir, "  call void @dm_rt_ffi_free(ptr {})", p.reg).unwrap();
                }
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "fn_addr" if !args.is_empty() => {
                let target_expr = &args[0].value;
                let resolved_meta = match &target_expr.kind {
                    ExprKind::Ident(name) => self
                        .module_fn_metas
                        .get(&(self.current_module.clone(), name.clone()))
                        .cloned()
                        .or_else(|| self.fn_metas.get(name).cloned()),
                    ExprKind::FieldAccess { base, field, .. }
                    | ExprKind::Path {
                        base,
                        member: field,
                    } => {
                        if let Some(target_mod) = self.resolve_module_expr(base, Some(fctx)) {
                            self.module_fn_metas
                                .get(&(target_mod, field.clone()))
                                .cloned()
                                .or_else(|| self.fn_metas.get(field).cloned())
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some(meta) = resolved_meta {
                    Val {
                        reg: format!("@{}", meta.llvm_name),
                        ty: CgTy::RawPtr,
                    }
                } else {
                    let prev_exp = fctx.expected_ty.replace(CgTy::RawPtr);
                    let v = self.emit_expr(target_expr, fctx);
                    fctx.expected_ty = prev_exp;
                    self.coerce_val(v, &CgTy::RawPtr)
                }
            }
            "call" | "call_stdcall" | "call_system" => {
                let call_cc = match method {
                    "call_stdcall" => self.llvm_cc_prefix(CallingConv::Stdcall),
                    "call_system" => self.llvm_cc_prefix(CallingConv::System),
                    _ => "",
                };
                if args.is_empty() {
                    self.errors.push(
                        Diagnostic::new(
                            format!("codegen error: `Ffi.{method}` requires a `RawPtr` function pointer as its first argument"),
                            Span::default(),
                        )
                        .with_code("C0002"),
                    );
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::I64,
                    };
                }
                let ret_ty = match type_args.first() {
                    Some(TypeArg::Type(te)) => self.lower_type(te, &fctx.subst),
                    _ => {
                        self.errors.push(
                            Diagnostic::new(
                                format!("codegen error: `Ffi.{method}[Ret](fp, ...)` requires a return type argument `[Ret]`"),
                                Span::default(),
                            )
                            .with_code("C0002"),
                        );
                        return Val {
                            reg: "0".to_string(),
                            ty: CgTy::I64,
                        };
                    }
                };
                if !Self::is_ffi_call_c_ret_ty(&ret_ty) {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "codegen error: `Ffi.{method}` unsupported C return type `{ret_ty:?}`"
                            ),
                            Span::default(),
                        )
                        .with_code("C0002"),
                    );
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::I64,
                    };
                }
                let prev_exp = fctx.expected_ty.take();
                let fp_raw = self.emit_expr(&args[0].value, fctx);
                let fp = self.coerce_val(fp_raw, &CgTy::RawPtr);
                let mut call_parts = Vec::with_capacity(args.len().saturating_sub(1));
                for a in &args[1..] {
                    let av = self.emit_expr(&a.value, fctx);
                    match av.ty {
                        CgTy::RawPtr => {
                            call_parts.push(format!("ptr {}", av.reg));
                        }
                        CgTy::I1 => {
                            call_parts.push(format!("i1 zeroext {}", av.reg));
                        }
                        CgTy::I8
                        | CgTy::I16
                        | CgTy::I32
                        | CgTy::I64
                        | CgTy::I128
                        | CgTy::U8
                        | CgTy::U16
                        | CgTy::U32
                        | CgTy::U64
                        | CgTy::U128
                        | CgTy::F32
                        | CgTy::F64
                        | CgTy::Char => {
                            call_parts
                                .push(format!("{} {}", av.ty.llvm_name(self.opts.target), av.reg));
                        }
                        other => {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "codegen error: `Ffi.{method}` argument has non-C-ABI type `{other:?}`"
                                    ),
                                    a.span,
                                )
                                .with_code("C0002"),
                            );
                        }
                    }
                }
                fctx.expected_ty = prev_exp;
                let args_str = call_parts.join(", ");
                match ret_ty {
                    CgTy::Void => {
                        writeln!(self.body_ir, "  call {call_cc}void {}({args_str})", fp.reg)
                            .unwrap();
                        Val {
                            reg: "0".to_string(),
                            ty: CgTy::Void,
                        }
                    }
                    CgTy::I1 => {
                        let t = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {t} = call {call_cc}zeroext i1 {}({args_str})",
                            fp.reg
                        )
                        .unwrap();
                        Val {
                            reg: t,
                            ty: CgTy::I1,
                        }
                    }
                    _ => {
                        let ret_ll = ret_ty.llvm_name(self.opts.target);
                        let t = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {t} = call {call_cc}{ret_ll} {}({args_str})",
                            fp.reg
                        )
                        .unwrap();
                        Val { reg: t, ty: ret_ty }
                    }
                }
            }
            _ => {
                self.errors.push(
                    Diagnostic::new(
                        format!("codegen error: unknown `Ffi.{method}` intrinsic"),
                        Span::default(),
                    )
                    .with_code("C0002"),
                );
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                }
            }
        }
    }

    pub(crate) fn emit_extern_call(
        &mut self,
        emeta: &ExternFnMeta,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        if let Some(v) = self.try_emit_mocked_extern_call(emeta, args, fctx) {
            return v;
        }
        let mut arg_vals: Vec<(Val, bool)> = Vec::new();
        for (i, a) in args.iter().enumerate() {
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
                    arg_vals.push((Val { reg: ptr, ty }, true));
                    continue;
                }
            }
            let v = self.emit_expr(&a.value, fctx);
            if emeta
                .params
                .get(i)
                .is_some_and(|(m, _, _)| *m == ParamMode::Take)
            {
                self.mark_expr_escaped(&a.value, fctx);
            }
            arg_vals.push((v, false));
        }
        self.emit_extern_call_with_eval_vals(emeta, &arg_vals, fctx)
    }

    pub(crate) fn emit_extern_call_with_eval_vals(
        &mut self,
        emeta: &ExternFnMeta,
        arg_vals: &[(Val, bool)],
        _fctx: &mut FnEmitCtx,
    ) -> Val {
        let arg_vals = arg_vals.to_vec();

        let is_dm_rt = emeta.lib_name == "dm_rt";
        let use_sret = self.extern_uses_sret(&emeta.ret);
        let mut call_parts = Vec::new();
        let sret_slot = if use_sret {
            let s = self.alloc_agg(&emeta.ret);
            call_parts.push(format!(
                "ptr sret({}) {}",
                emeta.ret.llvm_name(self.opts.target),
                s.reg
            ));
            Some(s)
        } else {
            None
        };

        let mut eval_param_vals: Vec<(ParamMode, String, Val)> = Vec::new();
        for ((mode, pname, pty), (aval, is_lvalue)) in emeta.params.iter().zip(arg_vals) {
            if *mode == ParamMode::Mut {
                if (!is_dm_rt
                    && matches!(aval.ty, CgTy::DmBytes | CgTy::DmStr)
                    && matches!(pty, CgTy::RawPtr | CgTy::DmBytes))
                    || (is_dm_rt
                        && matches!(pty, CgTy::RawPtr)
                        && matches!(aval.ty, CgTy::DmBytes | CgTy::DmStr))
                {
                    let p = self.coerce_val(aval, &CgTy::RawPtr);
                    call_parts.push(format!("ptr {}", p.reg));
                } else if is_lvalue || aval.ty.is_aggregate() {
                    call_parts.push(format!("ptr {}", aval.reg));
                } else {
                    let cv = self.coerce_val(aval, pty);
                    let s = self.store_to_slot(&cv);
                    call_parts.push(format!("ptr {}", s.ptr));
                }
            } else if matches!(pty, CgTy::RawPtr)
                || (!is_dm_rt && matches!(pty, CgTy::DmBytes | CgTy::DmStr))
            {
                let cv = self.coerce_val(aval, &CgTy::RawPtr);
                call_parts.push(format!("ptr {}", cv.reg));
                eval_param_vals.push((*mode, pname.clone(), cv));
            } else if pty.is_aggregate() {
                let cv = self.coerce_val(aval, pty);
                call_parts.push(format!("ptr {}", cv.reg));
                eval_param_vals.push((*mode, pname.clone(), cv));
            } else if matches!(pty, CgTy::I1) {
                let cv = self.coerce_val(aval, pty);
                call_parts.push(format!("i1 zeroext {}", cv.reg));
                eval_param_vals.push((*mode, pname.clone(), cv));
            } else {
                let cv = self.coerce_val(aval, pty);
                call_parts.push(format!("{} {}", pty.llvm_name(self.opts.target), cv.reg));
                eval_param_vals.push((*mode, pname.clone(), cv));
            }
        }

        let extern_cc = self.llvm_cc_prefix(emeta.calling_conv);
        let ret_val = if let Some(rs) = sret_slot {
            writeln!(
                self.body_ir,
                "  call {extern_cc}void @{}({})",
                emeta.c_name,
                call_parts.join(", ")
            )
            .unwrap();
            rs
        } else if matches!(emeta.ret, CgTy::Void) {
            writeln!(
                self.body_ir,
                "  call {extern_cc}void @{}({})",
                emeta.c_name,
                call_parts.join(", ")
            )
            .unwrap();
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        } else if matches!(emeta.ret, CgTy::Struct(_)) {
            let tmp = self.fresh_tmp();
            let lt = emeta.ret.llvm_name(self.opts.target);
            writeln!(
                self.body_ir,
                "  {tmp} = call {extern_cc}{lt} @{}({})",
                emeta.c_name,
                call_parts.join(", ")
            )
            .unwrap();
            let out = self.alloc_agg(&emeta.ret);
            writeln!(self.body_ir, "  store {lt} {tmp}, ptr {}", out.reg).unwrap();
            out
        } else {
            let t = self.fresh_tmp();
            let rll = if emeta.ret.is_aggregate() {
                "ptr".to_string()
            } else if matches!(emeta.ret, CgTy::I1) {
                "zeroext i1".to_string()
            } else {
                emeta.ret.llvm_name(self.opts.target)
            };
            writeln!(
                self.body_ir,
                "  {t} = call {extern_cc}{rll} @{}({})",
                emeta.c_name,
                call_parts.join(", ")
            )
            .unwrap();
            Val {
                reg: t,
                ty: emeta.ret.clone(),
            }
        };

        if let Some(fact) = self
            .analysis
            .extern_ensures
            .get(&(emeta.lib_name.clone(), emeta.method_name.clone()))
            .cloned()
        {
            self.emit_callee_ensures_assumes(&fact, &ret_val, &eval_param_vals);
        }
        ret_val
    }


    pub(crate) fn emit_direct_call_with_block(
        &mut self,
        meta: &FnMeta,
        self_ptr: Option<&str>,
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        if let Some(blk) = block {
            if args.len() < meta.params.len()
                && matches!(meta.params[args.len()].2, CgTy::Fn { .. })
            {
                let mut extended = args.to_vec();
                extended.push(Arg {
                    name: None,
                    value: Expr {
                        kind: ExprKind::Lambda {
                            params: blk.params.clone(),
                            param_types: vec![None; blk.params.len()],
                            ret_ty: None,
                            body: Box::new(Expr {
                                kind: ExprKind::Nil,
                                span: blk.span,
                            }),
                            block_body: Some(blk.body.clone()),
                        },
                        span: blk.span,
                    },
                    span: blk.span,
                });
                return self.emit_direct_call(meta, self_ptr, &extended, fctx);
            }
        }
        self.emit_direct_call(meta, self_ptr, args, fctx)
    }

    pub(crate) fn emit_direct_call(
        &mut self,
        meta: &FnMeta,
        self_ptr: Option<&str>,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        // Order positional & named arguments, filling omitted params from `param_defaults`!
        let mut ordered: Vec<Option<&Arg>> = vec![None; meta.params.len()];
        let mut pos_idx = 0usize;
        for a in args {
            if let Some(ref aname) = a.name {
                if let Some(idx) = meta.params.iter().position(|(_, n, _)| n == aname) {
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
        let mut arg_vals: Vec<(Val, bool)> = Vec::with_capacity(meta.params.len());
        for (i, (mode, _, pty)) in meta.params.iter().enumerate() {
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
                        arg_vals.push((Val { reg: ptr, ty }, true));
                        continue;
                    }
                    let prev = fctx.expected_ty.replace(pty.clone());
                    let v = self.emit_expr(&a.value, fctx);
                    fctx.expected_ty = prev;
                    let cv = self.coerce_val(v, pty);
                    let slot = self.store_to_slot(&cv);
                    arg_vals.push((
                        Val {
                            reg: slot.ptr,
                            ty: slot.ty,
                        },
                        true,
                    ));
                    continue;
                }
                let prev = fctx.expected_ty.replace(pty.clone());
                let v = self.emit_expr(&a.value, fctx);
                fctx.expected_ty = prev;
                if *mode == ParamMode::Take {
                    self.mark_expr_escaped(&a.value, fctx);
                }
                arg_vals.push((v, false));
            } else if let Some(def_expr) = meta.param_defaults.get(i).and_then(|d| d.as_ref()) {
                let prev = fctx.expected_ty.replace(pty.clone());
                let v = self.emit_expr(def_expr, fctx);
                fctx.expected_ty = prev;
                if *mode == ParamMode::Take {
                    self.mark_expr_escaped(def_expr, fctx);
                }
                arg_vals.push((v, false));
            } else {
                arg_vals.push((self.zero_val(pty), false));
            }
        }
        if meta.is_async {
            return self.emit_async_fn_spawn(meta, self_ptr, arg_vals, fctx);
        }
        self.emit_direct_call_with_lvalue_vals(meta, self_ptr, arg_vals, fctx)
    }

    pub(crate) fn emit_async_fn_spawn(
        &mut self,
        meta: &FnMeta,
        self_ptr: Option<&str>,
        arg_vals: Vec<(Val, bool)>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let task_id = self.task_counter;
        self.task_counter += 1;
        let env_ty_name = format!("%async_env_{task_id}");
        let node_ty_name = format!("%async_node_{task_id}");
        let tramp_name = format!("dm_async_tramp_{task_id}");

        let res_ty = meta.ret.clone();
        let mut coerced_args: Vec<(Val, CgTy)> = Vec::with_capacity(arg_vals.len());
        for (i, (val, _is_lv)) in arg_vals.into_iter().enumerate() {
            let pty = meta
                .params
                .get(i)
                .map(|(_, _, t)| t.clone())
                .unwrap_or_else(|| val.ty.clone());
            let cv = self.coerce_val(val, &pty);
            coerced_args.push((cv, pty));
        }

        // Build %async_env_N = type { <ret_slot>, [ptr self,] <arg0>, <arg1>, ... }
        let mut env_fields = vec![res_ty.llvm_slot_name(self.opts.target)];
        let has_self = self_ptr.is_some();
        if has_self {
            env_fields.push("ptr".to_string());
        }
        for (_, pty) in &coerced_args {
            env_fields.push(pty.llvm_slot_name(self.opts.target));
        }
        self.extra_types
            .push(format!("{env_ty_name} = type {{ {} }}", env_fields.join(", ")));
        self.extra_types
            .push(format!("{node_ty_name} = type {{ ptr, {env_ty_name} }}"));

        // Emit outlined trampoline `@dm_async_tramp_N(ptr %env) -> ptr`
        let parent_body = std::mem::take(&mut self.body_ir);
        let parent_allocas = std::mem::take(&mut self.entry_allocas);

        let mut tramp_fctx = FnEmitCtx {
            fn_name: tramp_name.clone(),
            llvm_name: tramp_name.clone(),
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
        };

        let tramp_self_ptr = if has_self {
            let sgep = self.fresh_tmp();
            let sptr = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {sgep} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 1"
            )
            .unwrap();
            writeln!(self.body_ir, "  {sptr} = load ptr, ptr {sgep}").unwrap();
            Some(sptr)
        } else {
            None
        };
        let arg_base_idx = if has_self { 2 } else { 1 };
        let mut call_vals: Vec<(Val, bool)> = Vec::with_capacity(coerced_args.len());
        let mut arg_slots_to_drop: Vec<(String, CgTy)> = Vec::new();
        for (i, (_, pty)) in coerced_args.iter().enumerate() {
            let agep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {agep} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 {}",
                arg_base_idx + i
            )
            .unwrap();
            let v = self.load_slot(&LocalSlot {
                ptr: agep.clone(),
                ty: pty.clone(),
            });
            if self.is_droppable(pty) && !self.contains_custom_drop(pty) {
                arg_slots_to_drop.push((agep, pty.clone()));
            }
            call_vals.push((v, false));
        }

        let mut sync_meta = meta.clone();
        sync_meta.is_async = false;
        let call_res = self.emit_direct_call_with_lvalue_vals(
            &sync_meta,
            tramp_self_ptr.as_deref(),
            call_vals,
            &tramp_fctx,
        );
        if !matches!(res_ty, CgTy::Void) {
            let rgep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {rgep} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 0"
            )
            .unwrap();
            let rv = self.coerce_val(call_res, &res_ty);
            self.store_into_ptr(&rgep, &rv);
        }
        for (ptr, ty) in &arg_slots_to_drop {
            self.emit_drop_call(ptr, ty);
        }
        writeln!(self.body_ir, "  ret ptr null").unwrap();

        let tramp_body = std::mem::replace(&mut self.body_ir, parent_body);
        let tramp_allocas = std::mem::replace(&mut self.entry_allocas, parent_allocas);
        writeln!(
            self.outlined_fns,
            "\ndefine internal ptr @{tramp_name}(ptr %env) #0 {{"
        )
        .unwrap();
        writeln!(self.outlined_fns, "entry:").unwrap();
        self.outlined_fns.push_str(&tramp_allocas);
        self.outlined_fns.push_str(&tramp_body);
        writeln!(self.outlined_fns, "}}").unwrap();

        // Caller side: allocate %async_node_N, populate args, spawn (OS thread or cooperative io_scope)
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
        if let Some(sp) = self_ptr {
            let sgep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {sgep} = getelementptr inbounds {env_ty_name}, ptr {env_ptr}, i32 0, i32 1"
            )
            .unwrap();
            writeln!(self.body_ir, "  store ptr {sp}, ptr {sgep}").unwrap();
        }
        for (i, (cv, pty)) in coerced_args.iter().enumerate() {
            let agep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {agep} = getelementptr inbounds {env_ty_name}, ptr {env_ptr}, i32 0, i32 {}",
                arg_base_idx + i
            )
            .unwrap();
            if self.is_droppable(pty) && !self.contains_custom_drop(pty) {
                if pty.is_aggregate() {
                    self.emit_clone_into_ptr(&agep, &cv.reg, pty);
                } else {
                    let cloned = self.clone_val(cv);
                    self.store_into_ptr(&agep, &cloned);
                }
            } else {
                self.store_into_ptr(&agep, cv);
            }
        }

        if fctx.in_io_scope {
            // Cooperative single-threaded fiber multiplexed over the `poll(2)` reactor inside `io_scope`
            let spawned = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {spawned} = call ptr @dm_io_spawn(ptr @{tramp_name}, ptr {env_ptr})"
            )
            .unwrap();
            writeln!(self.body_ir, "  store ptr {spawned}, ptr {node_ptr}").unwrap();
        } else {
            // Concurrent OS-thread execution (default & inside `task_scope`)
            let spawned = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {spawned} = call ptr @dm_task_spawn(ptr @{tramp_name}, ptr {env_ptr})"
            )
            .unwrap();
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
        let _ = &mut tramp_fctx;
        handle
    }

    pub(crate) fn emit_direct_call_with_vals(
        &mut self,
        meta: &FnMeta,
        self_ptr: Option<&str>,
        arg_vals: Vec<Val>,
        fctx: &FnEmitCtx,
    ) -> Val {
        let tagged = arg_vals.into_iter().map(|v| (v, false)).collect();
        self.emit_direct_call_with_lvalue_vals(meta, self_ptr, tagged, fctx)
    }

    pub(crate) fn emit_direct_call_with_lvalue_vals(
        &mut self,
        meta: &FnMeta,
        self_ptr: Option<&str>,
        arg_vals: Vec<(Val, bool)>,
        fctx: &FnEmitCtx,
    ) -> Val {
        let use_direct_reg = self.fn_uses_direct_reg(meta);
        let cc = self.fn_cc_prefix(meta);
        let is_win_c_abi = meta.is_c_abi && self.opts.target_os == TargetOs::Windows;
        let ret_int_abi_ty = if is_win_c_abi {
            self.win_c_abi_small_struct_int_ty(&meta.ret)
        } else {
            None
        };
        let ret_by_val = use_direct_reg && self.is_direct_reg_struct(&meta.ret);
        let ret_uses_sret = meta.ret.is_aggregate() && !ret_by_val && ret_int_abi_ty.is_none();
        let ret_uses_c_sret_attr =
            is_win_c_abi && ret_uses_sret && matches!(meta.ret, CgTy::Struct(_));
        let mut call_parts = Vec::new();
        let ret_slot = if ret_uses_sret {
            let s = self.alloc_agg(&meta.ret);
            if ret_uses_c_sret_attr {
                call_parts.push(format!(
                    "ptr sret({}) {}",
                    meta.ret.llvm_name(self.opts.target),
                    s.reg
                ));
            } else {
                call_parts.push(format!("ptr {}", s.reg));
            }
            Some(s)
        } else {
            None
        };
        if let Some(sp) = self_ptr {
            call_parts.push(format!("ptr {sp}"));
        }
        let mut eval_param_vals: Vec<(ParamMode, String, Val)> = Vec::new();
        let mut post_call_string_drops: Vec<String> = Vec::new();
        for ((mode, pname, pty), (aval, is_lvalue)) in meta.params.iter().zip(arg_vals) {
            let param_int_abi_ty = if is_win_c_abi && *mode != ParamMode::Mut {
                self.win_c_abi_small_struct_int_ty(pty)
            } else {
                None
            };
            let param_by_val =
                use_direct_reg && *mode != ParamMode::Mut && self.is_direct_reg_struct(pty);
            if *mode == ParamMode::Mut {
                if is_lvalue || aval.ty.is_aggregate() {
                    call_parts.push(format!("ptr {}", aval.reg));
                } else {
                    let cv = self.coerce_val(aval, pty);
                    let s = self.store_to_slot(&cv);
                    call_parts.push(format!("ptr {}", s.ptr));
                }
            } else if let Some(int_ty) = param_int_abi_ty {
                let cv = self.coerce_val(aval, pty);
                let al = pty
                    .align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
                    .max(1);
                let pv = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {pv} = load {int_ty}, ptr {}, align {al}",
                    cv.reg
                )
                .unwrap();
                call_parts.push(format!("{int_ty} {pv}"));
                eval_param_vals.push((*mode, pname.clone(), cv));
            } else if param_by_val {
                let cv = self.coerce_val(aval, pty);
                let pll = pty.llvm_name(self.opts.target);
                let pv = self.fresh_tmp();
                writeln!(self.body_ir, "  {pv} = load {pll}, ptr {}", cv.reg).unwrap();
                call_parts.push(format!("{pll} {pv}"));
                eval_param_vals.push((*mode, pname.clone(), cv));
            } else if pty.is_aggregate() {
                let needs_temp_drop = *mode != ParamMode::Take
                    && matches!(pty, CgTy::DmString)
                    && matches!(aval.ty, CgTy::DmStr | CgTy::DmBytes);
                let cv = self.coerce_val(aval, pty);
                if needs_temp_drop {
                    post_call_string_drops.push(cv.reg.clone());
                }
                call_parts.push(format!("ptr {}", cv.reg));
                eval_param_vals.push((*mode, pname.clone(), cv));
            } else {
                let cv = self.coerce_val(aval, pty);
                call_parts.push(format!("{} {}", pty.llvm_name(self.opts.target), cv.reg));
                eval_param_vals.push((*mode, pname.clone(), cv));
            }
        }

        let is_tail = fctx.is_tail_recursive
            && meta.llvm_name == fctx.llvm_name
            && ret_slot.is_none()
            && self_ptr.is_none()
            && post_call_string_drops.is_empty()
            && meta.params.iter().all(|(m, _, t)| {
                *m != ParamMode::Mut && (!t.is_aggregate() || (use_direct_reg && self.is_direct_reg_struct(t)))
            });
        let call_kw = if is_tail { "tail call" } else { "call" };

        let ret_val = if let Some(rs) = ret_slot {
            writeln!(
                self.body_ir,
                "  call {cc}void @{}({})",
                meta.llvm_name,
                call_parts.join(", ")
            )
            .unwrap();
            rs
        } else if let Some(int_ty) = ret_int_abi_ty {
            let rv = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {rv} = {call_kw} {cc}{int_ty} @{}({})",
                meta.llvm_name,
                call_parts.join(", ")
            )
            .unwrap();
            let rs = self.alloc_agg(&meta.ret);
            let al = meta
                .ret
                .align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
                .max(1);
            writeln!(
                self.body_ir,
                "  store {int_ty} {rv}, ptr {}, align {al}",
                rs.reg
            )
            .unwrap();
            rs
        } else if ret_by_val {
            let rv = self.fresh_tmp();
            let rll = meta.ret.llvm_name(self.opts.target);
            writeln!(
                self.body_ir,
                "  {rv} = {call_kw} {cc}{rll} @{}({})",
                meta.llvm_name,
                call_parts.join(", ")
            )
            .unwrap();
            let rs = self.alloc_agg(&meta.ret);
            writeln!(self.body_ir, "  store {rll} {rv}, ptr {}", rs.reg).unwrap();
            rs
        } else if matches!(meta.ret, CgTy::Void) {
            writeln!(
                self.body_ir,
                "  {call_kw} {cc}void @{}({})",
                meta.llvm_name,
                call_parts.join(", ")
            )
            .unwrap();
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        } else {
            let t = self.fresh_tmp();
            let rll = meta.ret.llvm_name(self.opts.target);
            writeln!(
                self.body_ir,
                "  {t} = {call_kw} {cc}{rll} @{}({})",
                meta.llvm_name,
                call_parts.join(", ")
            )
            .unwrap();
            Val {
                reg: t,
                ty: meta.ret.clone(),
            }
        };

        for tmp_str in post_call_string_drops {
            self.emit_string_drop(&tmp_str);
        }

        if !is_tail {
            if let Some(fact) = self.analysis.callee_ensures.get(&meta.analysis_key).cloned() {
                self.emit_callee_ensures_assumes(&fact, &ret_val, &eval_param_vals);
            }
        }
        ret_val
    }

    pub(crate) fn emit_io_print(&mut self, func: &str, v: Val, fctx: &mut FnEmitCtx) {
        if let CgTy::Struct(sname) | CgTy::Enum(sname) | CgTy::PayloadEnum(sname) = &v.ty {
            let sname = sname.clone();
            if let Some(meta) = self
                .method_metas
                .get(&(sname.clone(), "to_s".to_string()))
                .cloned()
                .or_else(|| self.ensure_generic_method(&sname, "to_s"))
            {
                let sp = self.self_ptr_for_val(&v);
                let sv_owned =
                    self.emit_direct_call_with_vals(&meta, Some(&sp), Vec::new(), fctx);
                let sv = self.string_to_str(&sv_owned);
                let rt = match func {
                    "print" => "@dm_rt_print_str",
                    "eputs" => "@dm_rt_eputs_str",
                    "eprint" => "@dm_rt_eprint_str",
                    _ => "@dm_rt_puts_str",
                };
                writeln!(self.body_ir, "  call void {rt}(ptr {})", sv.reg).unwrap();
                if matches!(sv_owned.ty, CgTy::DmString) {
                    self.emit_string_drop(&sv_owned.reg);
                }
                return;
            }
        }
        match v.ty {
            CgTy::DmString | CgTy::DmStr | CgTy::DmBytes => {
                let sv = self.string_to_str(&v);
                let rt = match func {
                    "print" => "@dm_rt_print_str",
                    "eputs" => "@dm_rt_eputs_str",
                    "eprint" => "@dm_rt_eprint_str",
                    _ => "@dm_rt_puts_str",
                };
                writeln!(self.body_ir, "  call void {rt}(ptr {})", sv.reg).unwrap();
            }
            CgTy::Char => {
                let buf = self.alloc_agg(&CgTy::DmString);
                self.emit_string_new(&buf.reg);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_push_char(ptr {}, i32 {})",
                    buf.reg, v.reg
                )
                .unwrap();
                let sv = self.string_to_str(&buf);
                let rt = match func {
                    "print" => "@dm_rt_print_str",
                    "eputs" => "@dm_rt_eputs_str",
                    "eprint" => "@dm_rt_eprint_str",
                    _ => "@dm_rt_puts_str",
                };
                writeln!(self.body_ir, "  call void {rt}(ptr {})", sv.reg).unwrap();
                self.emit_string_drop(&buf.reg);
            }
            CgTy::I1 => {
                let z = self.fresh_tmp();
                writeln!(self.body_ir, "  {z} = zext i1 {} to i32", v.reg).unwrap();
                writeln!(self.body_ir, "  call void @dm_puts_bool(i32 {z})").unwrap();
            }
            CgTy::F16
            | CgTy::BF16
            | CgTy::F8E4M3
            | CgTy::F8E5M2
            | CgTy::F4E2M1
            | CgTy::F32
            | CgTy::F64 => {
                let f = self.coerce_val(v, &CgTy::F64);
                writeln!(self.body_ir, "  call void @dm_puts_f64(double {})", f.reg).unwrap();
            }
            CgTy::U128 => {
                let lo = self.fresh_tmp();
                let shr = self.fresh_tmp();
                let hi = self.fresh_tmp();
                writeln!(self.body_ir, "  {lo} = trunc i128 {} to i64", v.reg).unwrap();
                writeln!(self.body_ir, "  {shr} = lshr i128 {}, 64", v.reg).unwrap();
                writeln!(self.body_ir, "  {hi} = trunc i128 {shr} to i64").unwrap();
                writeln!(self.body_ir, "  call void @dm_puts_u128(i64 {lo}, i64 {hi})").unwrap();
            }
            CgTy::I128 => {
                let lo = self.fresh_tmp();
                let shr = self.fresh_tmp();
                let hi = self.fresh_tmp();
                writeln!(self.body_ir, "  {lo} = trunc i128 {} to i64", v.reg).unwrap();
                writeln!(self.body_ir, "  {shr} = lshr i128 {}, 64", v.reg).unwrap();
                writeln!(self.body_ir, "  {hi} = trunc i128 {shr} to i64").unwrap();
                writeln!(self.body_ir, "  call void @dm_puts_i128(i64 {lo}, i64 {hi})").unwrap();
            }
            _ if v.ty.is_unsigned() => {
                let u = self.coerce_val(v, &CgTy::U64);
                writeln!(self.body_ir, "  call void @dm_puts_u64(i64 {})", u.reg).unwrap();
            }
            _ => {
                let i = self.coerce_val(v, &CgTy::I64);
                writeln!(self.body_ir, "  call void @dm_puts_i64(i64 {})", i.reg).unwrap();
            }
        }
    }

    // ==================== Inlined Ruby Loops ====================

    pub(crate) fn emit_times_loop(&mut self, count: Val, blk: &Block, fctx: &mut FnEmitCtx) -> Val {
        let n = self.coerce_val(count, &CgTy::I64);
        let idx_slot = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });
        let cond_lbl = self.fresh_lbl("times_cond");
        let body_lbl = self.fresh_lbl("times_body");
        let step_lbl = self.fresh_lbl("times_step");
        let end_lbl = self.fresh_lbl("times_end");

        writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
        writeln!(self.body_ir, "{cond_lbl}:").unwrap();
        let cur = self.load_slot(&idx_slot);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            cur.reg, n.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_lbl}, label %{end_lbl}"
        )
        .unwrap();

        writeln!(self.body_ir, "{body_lbl}:").unwrap();
        let saved_param = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p) = blk.params.first() {
            fctx.locals.insert(p.clone(), idx_slot.clone());
        }
        let drop_depth = fctx.drop_scopes.len();
        fctx.drop_scopes.push(Vec::new());
        fctx.loop_stack
            .push((end_lbl.clone(), drop_depth, step_lbl.clone(), drop_depth));
        for s in &blk.body {
            self.emit_stmt(s, fctx);
        }
        fctx.loop_stack.pop();
        let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
        if let Some(p) = blk.params.first() {
            fctx.locals.remove(p);
        }
        if let Some((p, s)) = saved_param {
            fctx.locals.insert(p, s);
        }
        if !fctx.terminated {
            self.emit_drop_scope_vars(&iter_drops);
            writeln!(self.body_ir, "  br label %{step_lbl}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{step_lbl}:").unwrap();
        let cur2 = self.load_slot(&idx_slot);
        let next = self.fresh_tmp();
        let loop_md = self.alloc_loop_vectorize_md();
        if !loop_md.is_empty() {
            self.stats.vector_loops_annotated += 1;
        }
        let step_flags = if self.opts.opt_level != OptLevel::O0 {
            self.stats.nsw_nuw_ops += 1;
            " nsw nuw"
        } else {
            ""
        };
        writeln!(self.body_ir, "  {next} = add{step_flags} i64 {}, 1", cur2.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {next}, ptr {}", idx_slot.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_lbl}{loop_md}").unwrap();

        writeln!(self.body_ir, "{end_lbl}:").unwrap();
        Val {
            reg: "0".to_string(),
            ty: CgTy::Void,
        }
    }

}
