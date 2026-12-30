use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use demantoid_ast::*;
use demantoid_opt::TargetArch;

use crate::*;

impl LlvmCodegen {
    pub(crate) fn emit_dispatch_cpu(
        &mut self,
        arms: &[CpuDispatchArm],
        fallback: &[Stmt],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let matching_arms: Vec<&CpuDispatchArm> = arms
            .iter()
            .filter(|a| self.arch_matches_target(&a.arch))
            .collect();

        // Determine unified result type from fallback / matching arms / expected_ty
        let mut res_ty = fctx.expected_ty.clone().unwrap_or(CgTy::Void);
        if matches!(res_ty, CgTy::Void) {
            let mut env_types = HashMap::new();
            for (k, v) in &fctx.locals {
                env_types.insert(k.clone(), v.ty.clone());
            }
            for stmts in std::iter::once(fallback)
                .chain(matching_arms.iter().map(|a| a.body.as_slice()))
            {
                if let Some(Stmt {
                    kind: StmtKind::Expr(e),
                    ..
                }) = stmts.last()
                {
                    if let Some(t) =
                        self.infer_expr_cgty(e, &env_types, &fctx.subst, fctx.owner.as_deref())
                    {
                        if !matches!(t, CgTy::Void) {
                            res_ty = t;
                            break;
                        }
                    }
                }
            }
        }
        let has_res = !matches!(res_ty, CgTy::Void);
        let res_slot = if has_res {
            let z = self.zero_val(&res_ty);
            Some(self.alloc_and_init_slot(&z))
        } else {
            None
        };
        let end_lbl = self.fresh_lbl("cpu_disp_end");

        for (idx, arm) in matching_arms.iter().enumerate() {
            let mut mask = 0u64;
            let mut llvm_toks = Vec::new();
            for feat in &arm.features {
                if let Some(bit) = cpu_feature_bit(&arm.arch, feat) {
                    mask |= bit;
                }
                if let Some(tok) = cpu_feature_llvm_token(&arm.arch, feat) {
                    llvm_toks.push(tok);
                }
            }
            let arm_lbl = self.fresh_lbl(&format!("cpu_arm_{idx}"));
            let next_lbl = self.fresh_lbl(&format!("cpu_next_{idx}"));
            if mask != 0 {
                let ok = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {ok} = call zeroext i1 @dm_cpu_mask_matches(i64 {mask})"
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {ok}, label %{arm_lbl}, label %{next_lbl}"
                )
                .unwrap();
            } else {
                writeln!(self.body_ir, "  br label %{arm_lbl}").unwrap();
            }
            writeln!(self.body_ir, "{arm_lbl}:").unwrap();

            // Outline feature-gated arm into its own LLVM function with `"target-features"` so
            // LLVM never hoists hardware intrinsics past the runtime feature guard!
            if !llvm_toks.is_empty() {
                let helper_id = self.lambda_counter;
                self.lambda_counter += 1;
                let parent_tag = sanitize_sym(&fctx.llvm_name);
                let helper_name = format!("dm_cpudisp_{parent_tag}_{helper_id}");
                let env_ty_name = format!("%cpudisp_env_{parent_tag}_{helper_id}");

                let mut referenced = HashSet::new();
                for s in &arm.body {
                    Self::collect_stmt_idents(s, &mut referenced);
                }
                let mut cap_names: Vec<String> = fctx
                    .locals
                    .keys()
                    .filter(|k| referenced.contains(*k) || k.as_str() == "self")
                    .cloned()
                    .collect();
                cap_names.sort();

                // Env holds pointers to each captured outer slot (+ optional result slot at index 0)
                let ptr_count = usize::from(has_res) + cap_names.len();
                let env_fields = if ptr_count == 0 {
                    vec!["i8"]
                } else {
                    vec!["ptr"; ptr_count]
                };
                self.extra_types
                    .push(format!("{env_ty_name} = type {{ {} }}", env_fields.join(", ")));

                let env_ptr = self.fresh_tmp();
                writeln!(self.entry_allocas, "  {env_ptr} = alloca {env_ty_name}").unwrap();
                let mut field_i = 0usize;
                if let Some(ref rs) = res_slot {
                    let g = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {g} = getelementptr inbounds {env_ty_name}, ptr {env_ptr}, i32 0, i32 {field_i}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store ptr {}, ptr {g}", rs.ptr).unwrap();
                    field_i += 1;
                }
                for cname in &cap_names {
                    let slot = &fctx.locals[cname];
                    let g = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {g} = getelementptr inbounds {env_ty_name}, ptr {env_ptr}, i32 0, i32 {field_i}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store ptr {}, ptr {g}", slot.ptr).unwrap();
                    field_i += 1;
                }
                writeln!(self.body_ir, "  call void @{helper_name}(ptr {env_ptr})").unwrap();
                writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();

                // Emit the outlined helper function
                let saved_body = std::mem::take(&mut self.body_ir);
                let saved_allocas = std::mem::take(&mut self.entry_allocas);
                let mut h_locals = HashMap::new();
                let mut h_field_i = 0usize;
                let h_res_ptr = if has_res {
                    let g = self.fresh_tmp();
                    let p = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {g} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 {h_field_i}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {p} = load ptr, ptr {g}").unwrap();
                    h_field_i += 1;
                    Some(p)
                } else {
                    None
                };
                for cname in &cap_names {
                    let outer_slot = &fctx.locals[cname];
                    let g = self.fresh_tmp();
                    let p = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {g} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 {h_field_i}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {p} = load ptr, ptr {g}").unwrap();
                    h_locals.insert(
                        cname.clone(),
                        LocalSlot {
                            ptr: p,
                            ty: outer_slot.ty.clone(),
                        },
                    );
                    h_field_i += 1;
                }
                let mut h_feats = fctx.active_cpu_features.clone();
                h_feats.extend(arm.features.iter().cloned());
                let mut hctx = FnEmitCtx {
                    fn_name: helper_name.clone(),
                    llvm_name: helper_name.clone(),
                    is_tail_recursive: false,
                    is_verified: false,
                    in_trusted_block: fctx.in_trusted_block,
                    saturating_mode: fctx.saturating_mode,
                    active_cpu_features: h_feats,
                    task_env_ty: None,
                    immutable_param_bounds: HashMap::new(),
                    owner: fctx.owner.clone(),
                    ret_ty: CgTy::Void,
                    ret_binding: "result".to_string(),
                    locals: h_locals,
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
                    expected_ty: if has_res { Some(res_ty.clone()) } else { None },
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
                let mut arm_val = Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
                for (si, s) in arm.body.iter().enumerate() {
                    if si + 1 == arm.body.len() {
                        if let StmtKind::Expr(e) = &s.kind {
                            arm_val = self.emit_expr(e, &mut hctx);
                            continue;
                        }
                    }
                    self.emit_stmt(s, &mut hctx);
                }
                if !hctx.terminated {
                    if let Some(rp) = h_res_ptr {
                        let cv = self.coerce_val(arm_val, &res_ty);
                        self.store_into_ptr(&rp, &cv);
                    }
                    let drops = hctx.drop_scopes.pop().unwrap_or_default();
                    self.emit_drop_scope_vars(&drops);
                    writeln!(self.body_ir, "  ret void").unwrap();
                }
                let attr_grp = self.intern_target_feature_attr(&llvm_toks.join(","));
                let helper_body = std::mem::replace(&mut self.body_ir, saved_body);
                let helper_allocas = std::mem::replace(&mut self.entry_allocas, saved_allocas);
                writeln!(
                    self.outlined_fns,
                    "\ndefine internal void @{helper_name}(ptr %env) {attr_grp} noinline {{\nentry:\n{helper_allocas}{helper_body}}}\n"
                )
                .unwrap();
            } else {
                let mut arm_val = Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
                for (si, s) in arm.body.iter().enumerate() {
                    if si + 1 == arm.body.len() {
                        if let StmtKind::Expr(e) = &s.kind {
                            arm_val = self.emit_expr(e, fctx);
                            continue;
                        }
                    }
                    self.emit_stmt(s, fctx);
                }
                if !fctx.terminated {
                    if let Some(ref rs) = res_slot {
                        let cv = self.coerce_val(arm_val, &res_ty);
                        self.store_into_ptr(&rs.ptr, &cv);
                    }
                    writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
                }
                fctx.terminated = false;
            }
            writeln!(self.body_ir, "{next_lbl}:").unwrap();
        }

        // Fallback branch
        let mut fb_val = Val {
            reg: "0".to_string(),
            ty: CgTy::Void,
        };
        for (si, s) in fallback.iter().enumerate() {
            if si + 1 == fallback.len() {
                if let StmtKind::Expr(e) = &s.kind {
                    fb_val = self.emit_expr(e, fctx);
                    continue;
                }
            }
            self.emit_stmt(s, fctx);
        }
        if !fctx.terminated {
            if let Some(ref rs) = res_slot {
                let cv = self.coerce_val(fb_val, &res_ty);
                self.store_into_ptr(&rs.ptr, &cv);
            }
            writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{end_lbl}:").unwrap();

        if let Some(rs) = res_slot {
            self.load_slot(&rs)
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        }
    }

    pub(crate) fn emit_cpu_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "feature_mask" => {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i64 @dm_cpu_feature_mask()").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::U64,
                }
            }
            "has_feature?" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let sv = self.string_to_str(&v);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call zeroext i1 @dm_cpu_has_feature(ptr {})",
                    sv.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I1,
                }
            }
            "mask_matches?" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let uv = self.coerce_val(v, &CgTy::U64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call zeroext i1 @dm_cpu_mask_matches(i64 {})",
                    uv.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I1,
                }
            }
            "spin_hint" => {
                match self.opts.target {
                    TargetArch::X86_64 | TargetArch::X86 => {
                        self.declare_intrinsic("declare void @llvm.x86.sse2.pause()");
                        writeln!(self.body_ir, "  call void @llvm.x86.sse2.pause()").unwrap();
                    }
                    TargetArch::Arm64 => {
                        writeln!(
                            self.body_ir,
                            "  call void asm sideeffect \"yield\", \"\"()"
                        )
                        .unwrap();
                    }
                    _ => {
                        writeln!(self.body_ir, "  call void @dm_cpu_spin_hint()").unwrap();
                    }
                }
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "cycles" => {
                let t = self.fresh_tmp();
                match self.opts.target {
                    TargetArch::X86_64 | TargetArch::Arm64 => {
                        self.declare_intrinsic("declare i64 @llvm.readcyclecounter()");
                        writeln!(self.body_ir, "  {t} = call i64 @llvm.readcyclecounter()")
                            .unwrap();
                    }
                    _ => {
                        writeln!(self.body_ir, "  {t} = call i64 @dm_cpu_cycles()").unwrap();
                    }
                }
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::U64,
                }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            },
        }
    }

    pub(crate) fn emit_int_rotate(&mut self, x: Val, n: Val, ty: CgTy, is_left: bool) -> Val {
        let bits = ty.int_bits();
        let lt = ty.llvm_name(self.opts.target);
        let xv = self.coerce_val(x, &ty);
        let nv = self.coerce_val(n, &ty);
        let intr = if is_left {
            format!("llvm.fshl.i{bits}")
        } else {
            format!("llvm.fshr.i{bits}")
        };
        self.declare_intrinsic(&format!("declare {lt} @{intr}({lt}, {lt}, {lt})"));
        let t = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {t} = call {lt} @{intr}({lt} {}, {lt} {}, {lt} {})",
            xv.reg, xv.reg, nv.reg
        )
        .unwrap();
        self.stats.intrinsics_lowered += 1;
        Val { reg: t, ty }
    }

    pub(crate) fn emit_bit_reverse(&mut self, x: Val, ty: CgTy) -> Val {
        let bits = ty.int_bits();
        let lt = ty.llvm_name(self.opts.target);
        let xv = self.coerce_val(x, &ty);
        let intr = format!("llvm.bitreverse.i{bits}");
        self.declare_intrinsic(&format!("declare {lt} @{intr}({lt})"));
        let t = self.fresh_tmp();
        writeln!(self.body_ir, "  {t} = call {lt} @{intr}({lt} {})", xv.reg).unwrap();
        self.stats.intrinsics_lowered += 1;
        Val { reg: t, ty }
    }

    pub(crate) fn emit_bmi2_pext_pdep(
        &mut self,
        x: Val,
        mask: Val,
        ty: CgTy,
        is_pext: bool,
        fctx: &FnEmitCtx,
    ) -> Val {
        let bits = ty.int_bits();
        let lt = ty.llvm_name(self.opts.target);
        let xv = self.coerce_val(x, &ty);
        let mv = self.coerce_val(mask, &ty);
        if self.opts.target == TargetArch::X86_64
            && self.has_active_cpu_feature(fctx, "bmi2")
            && matches!(bits, 32 | 64)
        {
            let intr = match (is_pext, bits) {
                (true, 64) => "llvm.x86.bmi.pext.64",
                (false, 64) => "llvm.x86.bmi.pdep.64",
                (true, 32) => "llvm.x86.bmi.pext.32",
                _ => "llvm.x86.bmi.pdep.32",
            };
            self.declare_intrinsic(&format!("declare {lt} @{intr}({lt}, {lt})"));
            let t = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {t} = call {lt} @{intr}({lt} {}, {lt} {})",
                xv.reg, mv.reg
            )
            .unwrap();
            self.stats.intrinsics_lowered += 1;
            return Val { reg: t, ty };
        }
        // Portable exact loop fallback for baseline x86_64 and ARM64
        let res_slot = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: ty.clone(),
        });
        let m_slot = self.alloc_and_init_slot(&mv);
        let x_slot = self.alloc_and_init_slot(&xv);
        let dst_bit = self.alloc_and_init_slot(&Val {
            reg: "1".to_string(),
            ty: ty.clone(),
        });
        let cond_l = self.fresh_lbl("bmi_c");
        let body_l = self.fresh_lbl("bmi_b");
        let end_l = self.fresh_lbl("bmi_e");
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let cur_m = self.load_slot(&m_slot);
        let nz = self.fresh_tmp();
        writeln!(self.body_ir, "  {nz} = icmp ne {lt} {}, 0", cur_m.reg).unwrap();
        writeln!(self.body_ir, "  br i1 {nz}, label %{body_l}, label %{end_l}").unwrap();
        writeln!(self.body_ir, "{body_l}:").unwrap();
        let neg_m = self.fresh_tmp();
        let lsb = self.fresh_tmp();
        let m_m1 = self.fresh_tmp();
        let next_m = self.fresh_tmp();
        writeln!(self.body_ir, "  {neg_m} = sub {lt} 0, {}", cur_m.reg).unwrap();
        writeln!(self.body_ir, "  {lsb} = and {lt} {}, {neg_m}", cur_m.reg).unwrap();
        writeln!(self.body_ir, "  {m_m1} = add {lt} {}, -1", cur_m.reg).unwrap();
        writeln!(self.body_ir, "  {next_m} = and {lt} {}, {m_m1}", cur_m.reg).unwrap();
        writeln!(self.body_ir, "  store {lt} {next_m}, ptr {}", m_slot.ptr).unwrap();
        let cur_x = self.load_slot(&x_slot);
        let cur_r = self.load_slot(&res_slot);
        let cur_db = self.load_slot(&dst_bit);
        if is_pext {
            let hit = self.fresh_tmp();
            let is_set = self.fresh_tmp();
            let or_r = self.fresh_tmp();
            let next_r = self.fresh_tmp();
            let next_db = self.fresh_tmp();
            writeln!(self.body_ir, "  {hit} = and {lt} {}, {lsb}", cur_x.reg).unwrap();
            writeln!(self.body_ir, "  {is_set} = icmp ne {lt} {hit}, 0").unwrap();
            writeln!(self.body_ir, "  {or_r} = or {lt} {}, {}", cur_r.reg, cur_db.reg).unwrap();
            writeln!(
                self.body_ir,
                "  {next_r} = select i1 {is_set}, {lt} {or_r}, {lt} {}",
                cur_r.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  store {lt} {next_r}, ptr {}", res_slot.ptr).unwrap();
            writeln!(self.body_ir, "  {next_db} = shl {lt} {}, 1", cur_db.reg).unwrap();
            writeln!(self.body_ir, "  store {lt} {next_db}, ptr {}", dst_bit.ptr).unwrap();
        } else {
            let bit = self.fresh_tmp();
            let is_set = self.fresh_tmp();
            let or_r = self.fresh_tmp();
            let next_r = self.fresh_tmp();
            let next_x = self.fresh_tmp();
            writeln!(self.body_ir, "  {bit} = and {lt} {}, 1", cur_x.reg).unwrap();
            writeln!(self.body_ir, "  {is_set} = icmp ne {lt} {bit}, 0").unwrap();
            writeln!(self.body_ir, "  {or_r} = or {lt} {}, {lsb}", cur_r.reg).unwrap();
            writeln!(
                self.body_ir,
                "  {next_r} = select i1 {is_set}, {lt} {or_r}, {lt} {}",
                cur_r.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  store {lt} {next_r}, ptr {}", res_slot.ptr).unwrap();
            writeln!(self.body_ir, "  {next_x} = lshr {lt} {}, 1", cur_x.reg).unwrap();
            writeln!(self.body_ir, "  store {lt} {next_x}, ptr {}", x_slot.ptr).unwrap();
        }
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&res_slot)
    }

    pub(crate) fn emit_clmul64(&mut self, a: Val, b: Val, fctx: &FnEmitCtx) -> Val {
        let av = self.coerce_val(a, &CgTy::U64);
        let bv = self.coerce_val(b, &CgTy::U64);
        if self.opts.target == TargetArch::X86_64
            && (self.has_active_cpu_feature(fctx, "pclmulqdq")
                || self.has_active_cpu_feature(fctx, "pclmul"))
        {
            self.declare_intrinsic(
                "declare <2 x i64> @llvm.x86.pclmulqdq(<2 x i64>, <2 x i64>, i8 immarg)",
            );
            let va = self.fresh_tmp();
            let vb = self.fresh_tmp();
            let p = self.fresh_tmp();
            let r = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {va} = insertelement <2 x i64> zeroinitializer, i64 {}, i32 0",
                av.reg
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  {vb} = insertelement <2 x i64> zeroinitializer, i64 {}, i32 0",
                bv.reg
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  {p} = call <2 x i64> @llvm.x86.pclmulqdq(<2 x i64> {va}, <2 x i64> {vb}, i8 0)"
            )
            .unwrap();
            writeln!(self.body_ir, "  {r} = bitcast <2 x i64> {p} to i128").unwrap();
            self.stats.intrinsics_lowered += 1;
            return Val {
                reg: r,
                ty: CgTy::U128,
            };
        }
        if self.opts.target == TargetArch::Arm64
            && (self.has_active_cpu_feature(fctx, "pmull")
                || self.has_active_cpu_feature(fctx, "aes"))
        {
            self.declare_intrinsic("declare <16 x i8> @llvm.aarch64.neon.pmull64(i64, i64)");
            let v = self.fresh_tmp();
            let r = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {v} = call <16 x i8> @llvm.aarch64.neon.pmull64(i64 {}, i64 {})",
                av.reg, bv.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  {r} = bitcast <16 x i8> {v} to i128").unwrap();
            self.stats.intrinsics_lowered += 1;
            return Val {
                reg: r,
                ty: CgTy::U128,
            };
        }
        // Portable exact GF(2) carry-less 64x64 -> 128 multiplication
        let a128 = self.coerce_val(av, &CgTy::U128);
        let a_slot = self.alloc_and_init_slot(&a128);
        let b_slot = self.alloc_and_init_slot(&bv);
        let r_slot = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::U128,
        });
        let cond_l = self.fresh_lbl("clmul_c");
        let body_l = self.fresh_lbl("clmul_b");
        let end_l = self.fresh_lbl("clmul_e");
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let cb = self.load_slot(&b_slot);
        let nz = self.fresh_tmp();
        writeln!(self.body_ir, "  {nz} = icmp ne i64 {}, 0", cb.reg).unwrap();
        writeln!(self.body_ir, "  br i1 {nz}, label %{body_l}, label %{end_l}").unwrap();
        writeln!(self.body_ir, "{body_l}:").unwrap();
        let ca = self.load_slot(&a_slot);
        let cr = self.load_slot(&r_slot);
        let lsb = self.fresh_tmp();
        let is_one = self.fresh_tmp();
        let xored = self.fresh_tmp();
        let nr = self.fresh_tmp();
        let na = self.fresh_tmp();
        let nb = self.fresh_tmp();
        writeln!(self.body_ir, "  {lsb} = and i64 {}, 1", cb.reg).unwrap();
        writeln!(self.body_ir, "  {is_one} = icmp ne i64 {lsb}, 0").unwrap();
        writeln!(self.body_ir, "  {xored} = xor i128 {}, {}", cr.reg, ca.reg).unwrap();
        writeln!(
            self.body_ir,
            "  {nr} = select i1 {is_one}, i128 {xored}, i128 {}",
            cr.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store i128 {nr}, ptr {}", r_slot.ptr).unwrap();
        writeln!(self.body_ir, "  {na} = shl i128 {}, 1", ca.reg).unwrap();
        writeln!(self.body_ir, "  store i128 {na}, ptr {}", a_slot.ptr).unwrap();
        writeln!(self.body_ir, "  {nb} = lshr i64 {}, 1", cb.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {nb}, ptr {}", b_slot.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&r_slot)
    }

    pub(crate) fn emit_crypto_hw_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "clmul64" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                self.emit_clmul64(a, b, fctx)
            }
            "crc32c_u8" if args.len() >= 2 => {
                let crc = self.emit_expr(&args[0].value, fctx);
                let byte = self.emit_expr(&args[1].value, fctx);
                let c32 = self.coerce_val(crc, &CgTy::U32);
                let b8 = self.coerce_val(byte, &CgTy::U8);
                if self.opts.target == TargetArch::X86_64
                    && self.has_active_cpu_feature(fctx, "sse4.2")
                {
                    self.declare_intrinsic("declare i32 @llvm.x86.sse42.crc32.32.8(i32, i8)");
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i32 @llvm.x86.sse42.crc32.32.8(i32 {}, i8 {})",
                        c32.reg, b8.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::U32,
                    };
                }
                if self.opts.target == TargetArch::Arm64
                    && self.has_active_cpu_feature(fctx, "crc")
                {
                    self.declare_intrinsic("declare i32 @llvm.aarch64.crc32cb(i32, i32)");
                    let b32 = self.coerce_val(b8, &CgTy::U32);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i32 @llvm.aarch64.crc32cb(i32 {}, i32 {})",
                        c32.reg, b32.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::U32,
                    };
                }
                self.emit_crc32c_sw_bits(c32, b8, 8)
            }
            "crc32c_u32" if args.len() >= 2 => {
                let crc = self.emit_expr(&args[0].value, fctx);
                let val = self.emit_expr(&args[1].value, fctx);
                let c32 = self.coerce_val(crc, &CgTy::U32);
                let v32 = self.coerce_val(val, &CgTy::U32);
                if self.opts.target == TargetArch::X86_64
                    && self.has_active_cpu_feature(fctx, "sse4.2")
                {
                    self.declare_intrinsic("declare i32 @llvm.x86.sse42.crc32.32.32(i32, i32)");
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i32 @llvm.x86.sse42.crc32.32.32(i32 {}, i32 {})",
                        c32.reg, v32.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::U32,
                    };
                }
                if self.opts.target == TargetArch::Arm64
                    && self.has_active_cpu_feature(fctx, "crc")
                {
                    self.declare_intrinsic("declare i32 @llvm.aarch64.crc32cw(i32, i32)");
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i32 @llvm.aarch64.crc32cw(i32 {}, i32 {})",
                        c32.reg, v32.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::U32,
                    };
                }
                self.emit_crc32c_sw_bits(c32, v32, 32)
            }
            "crc32c_u64" if args.len() >= 2 => {
                let crc = self.emit_expr(&args[0].value, fctx);
                let val = self.emit_expr(&args[1].value, fctx);
                let c32 = self.coerce_val(crc, &CgTy::U32);
                let v64 = self.coerce_val(val, &CgTy::U64);
                if self.opts.target == TargetArch::X86_64
                    && self.has_active_cpu_feature(fctx, "sse4.2")
                {
                    self.declare_intrinsic("declare i64 @llvm.x86.sse42.crc32.64.64(i64, i64)");
                    let c64 = self.coerce_val(c32, &CgTy::U64);
                    let r64 = self.fresh_tmp();
                    let r32 = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {r64} = call i64 @llvm.x86.sse42.crc32.64.64(i64 {}, i64 {})",
                        c64.reg, v64.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {r32} = trunc i64 {r64} to i32").unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: r32,
                        ty: CgTy::U32,
                    };
                }
                if self.opts.target == TargetArch::Arm64
                    && self.has_active_cpu_feature(fctx, "crc")
                {
                    self.declare_intrinsic("declare i32 @llvm.aarch64.crc32cx(i32, i64)");
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i32 @llvm.aarch64.crc32cx(i32 {}, i64 {})",
                        c32.reg, v64.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::U32,
                    };
                }
                self.emit_crc32c_sw_bits(c32, v64, 64)
            }
            "aes_enc_round" | "aes_enc_last" | "aes_dec_round" | "aes_dec_last"
                if args.len() >= 2 =>
            {
                let st_v = self.emit_expr(&args[0].value, fctx);
                let rk_v = self.emit_expr(&args[1].value, fctx);
                let u8x16 = CgTy::SimdVec(Box::new(CgTy::U8), 16);
                let st = self.coerce_val(st_v, &u8x16);
                let rk = self.coerce_val(rk_v, &u8x16);
                if self.opts.target == TargetArch::X86_64
                    && self.has_active_cpu_feature(fctx, "aes")
                {
                    let intr = match method {
                        "aes_enc_round" => "llvm.x86.aesni.aesenc",
                        "aes_enc_last" => "llvm.x86.aesni.aesenclast",
                        "aes_dec_round" => "llvm.x86.aesni.aesdec",
                        _ => "llvm.x86.aesni.aesdeclast",
                    };
                    self.declare_intrinsic(&format!(
                        "declare <2 x i64> @{intr}(<2 x i64>, <2 x i64>)"
                    ));
                    let s2 = self.fresh_tmp();
                    let k2 = self.fresh_tmp();
                    let r2 = self.fresh_tmp();
                    let out = self.fresh_tmp();
                    writeln!(self.body_ir, "  {s2} = bitcast <16 x i8> {} to <2 x i64>", st.reg)
                        .unwrap();
                    writeln!(self.body_ir, "  {k2} = bitcast <16 x i8> {} to <2 x i64>", rk.reg)
                        .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {r2} = call <2 x i64> @{intr}(<2 x i64> {s2}, <2 x i64> {k2})"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {out} = bitcast <2 x i64> {r2} to <16 x i8>")
                        .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: out,
                        ty: u8x16,
                    };
                }
                if self.opts.target == TargetArch::Arm64
                    && self.has_active_cpu_feature(fctx, "aes")
                {
                    let is_dec = method.starts_with("aes_dec");
                    let is_last = method.ends_with("_last");
                    let step1_intr = if is_dec {
                        "llvm.aarch64.crypto.aesd"
                    } else {
                        "llvm.aarch64.crypto.aese"
                    };
                    self.declare_intrinsic(&format!(
                        "declare <16 x i8> @{step1_intr}(<16 x i8>, <16 x i8>)"
                    ));
                    let t1 = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t1} = call <16 x i8> @{step1_intr}(<16 x i8> {}, <16 x i8> zeroinitializer)",
                        st.reg
                    )
                    .unwrap();
                    let t2 = if is_last {
                        t1
                    } else {
                        let mix_intr = if is_dec {
                            "llvm.aarch64.crypto.aesimc"
                        } else {
                            "llvm.aarch64.crypto.aesmc"
                        };
                        self.declare_intrinsic(&format!(
                            "declare <16 x i8> @{mix_intr}(<16 x i8>)"
                        ));
                        let m = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {m} = call <16 x i8> @{mix_intr}(<16 x i8> {t1})"
                        )
                        .unwrap();
                        m
                    };
                    let out = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {out} = xor <16 x i8> {t2}, {}",
                        rk.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: out,
                        ty: u8x16,
                    };
                }
                // Fallback if called outside hardware-guarded dispatch: return XOR state^rk
                let out = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {out} = xor <16 x i8> {}, {}",
                    st.reg, rk.reg
                )
                .unwrap();
                Val {
                    reg: out,
                    ty: u8x16,
                }
            }
            "sha256_rnds2" | "sha256_msg1" | "sha256_msg2" if args.len() >= 2 => {
                let u32x4 = CgTy::SimdVec(Box::new(CgTy::U32), 4);
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.coerce_val(a, &u32x4);
                let vb = self.coerce_val(b, &u32x4);
                if self.opts.target == TargetArch::X86_64
                    && self.has_active_cpu_feature(fctx, "sha")
                {
                    if method == "sha256_rnds2" && args.len() >= 3 {
                        let k = self.emit_expr(&args[2].value, fctx);
                        let vk = self.coerce_val(k, &u32x4);
                        self.declare_intrinsic(
                            "declare <4 x i32> @llvm.x86.sha256rnds2(<4 x i32>, <4 x i32>, <4 x i32>)",
                        );
                        let t = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {t} = call <4 x i32> @llvm.x86.sha256rnds2(<4 x i32> {}, <4 x i32> {}, <4 x i32> {})",
                            va.reg, vb.reg, vk.reg
                        )
                        .unwrap();
                        self.stats.intrinsics_lowered += 1;
                        return Val { reg: t, ty: u32x4 };
                    } else if method == "sha256_msg1" || method == "sha256_msg2" {
                        let intr = if method == "sha256_msg1" {
                            "llvm.x86.sha256msg1"
                        } else {
                            "llvm.x86.sha256msg2"
                        };
                        self.declare_intrinsic(&format!(
                            "declare <4 x i32> @{intr}(<4 x i32>, <4 x i32>)"
                        ));
                        let t = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {t} = call <4 x i32> @{intr}(<4 x i32> {}, <4 x i32> {})",
                            va.reg, vb.reg
                        )
                        .unwrap();
                        self.stats.intrinsics_lowered += 1;
                        return Val { reg: t, ty: u32x4 };
                    }
                }
                va
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::U32,
            },
        }
    }

    pub(crate) fn emit_crc32c_sw_bits(&mut self, crc: Val, data: Val, nbits: usize) -> Val {
        // Exact bit-by-bit Castagnoli (0x82F63B78) fallback matching SSE4.2 & ARMv8 CRC32C
        let d64 = self.coerce_val(data, &CgTy::U64);
        let c_slot = self.alloc_and_init_slot(&crc);
        let d_slot = self.alloc_and_init_slot(&d64);
        let i_slot = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I32,
        });
        let cond_l = self.fresh_lbl("crc_c");
        let body_l = self.fresh_lbl("crc_b");
        let end_l = self.fresh_lbl("crc_e");
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let ci = self.load_slot(&i_slot);
        let lt = self.fresh_tmp();
        writeln!(self.body_ir, "  {lt} = icmp slt i32 {}, {nbits}", ci.reg).unwrap();
        writeln!(self.body_ir, "  br i1 {lt}, label %{body_l}, label %{end_l}").unwrap();
        writeln!(self.body_ir, "{body_l}:").unwrap();
        let cc = self.load_slot(&c_slot);
        let cd = self.load_slot(&d_slot);
        let d_low = self.fresh_tmp();
        let xbit = self.fresh_tmp();
        let bit1 = self.fresh_tmp();
        let is_one = self.fresh_tmp();
        let shr_c = self.fresh_tmp();
        let poly_c = self.fresh_tmp();
        let next_c = self.fresh_tmp();
        let next_d = self.fresh_tmp();
        let next_i = self.fresh_tmp();
        writeln!(self.body_ir, "  {d_low} = trunc i64 {} to i32", cd.reg).unwrap();
        writeln!(self.body_ir, "  {xbit} = xor i32 {}, {d_low}", cc.reg).unwrap();
        writeln!(self.body_ir, "  {bit1} = and i32 {xbit}, 1").unwrap();
        writeln!(self.body_ir, "  {is_one} = icmp ne i32 {bit1}, 0").unwrap();
        writeln!(self.body_ir, "  {shr_c} = lshr i32 {}, 1", cc.reg).unwrap();
        writeln!(self.body_ir, "  {poly_c} = xor i32 {shr_c}, -2097792136").unwrap(); // 0x82F63B78
        writeln!(
            self.body_ir,
            "  {next_c} = select i1 {is_one}, i32 {poly_c}, i32 {shr_c}"
        )
        .unwrap();
        writeln!(self.body_ir, "  store i32 {next_c}, ptr {}", c_slot.ptr).unwrap();
        writeln!(self.body_ir, "  {next_d} = lshr i64 {}, 1", cd.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {next_d}, ptr {}", d_slot.ptr).unwrap();
        writeln!(self.body_ir, "  {next_i} = add i32 {}, 1", ci.reg).unwrap();
        writeln!(self.body_ir, "  store i32 {next_i}, ptr {}", i_slot.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&c_slot)
    }

    pub(crate) fn simd_vec_alias_cgty(name: &str) -> Option<CgTy> {
        match name {
            "u8x16" => Some(CgTy::SimdVec(Box::new(CgTy::U8), 16)),
            "u8x32" => Some(CgTy::SimdVec(Box::new(CgTy::U8), 32)),
            "i8x16" => Some(CgTy::SimdVec(Box::new(CgTy::I8), 16)),
            "i8x32" => Some(CgTy::SimdVec(Box::new(CgTy::I8), 32)),
            "i32x4" => Some(CgTy::SimdVec(Box::new(CgTy::I32), 4)),
            "i32x8" => Some(CgTy::SimdVec(Box::new(CgTy::I32), 8)),
            "u32x4" => Some(CgTy::SimdVec(Box::new(CgTy::U32), 4)),
            "u32x8" => Some(CgTy::SimdVec(Box::new(CgTy::U32), 8)),
            "i64x2" => Some(CgTy::SimdVec(Box::new(CgTy::I64), 2)),
            "i64x4" => Some(CgTy::SimdVec(Box::new(CgTy::I64), 4)),
            "u64x2" => Some(CgTy::SimdVec(Box::new(CgTy::U64), 2)),
            "u64x4" => Some(CgTy::SimdVec(Box::new(CgTy::U64), 4)),
            "f16x8" => Some(CgTy::SimdVec(Box::new(CgTy::F16), 8)),
            "bf16x8" => Some(CgTy::SimdVec(Box::new(CgTy::BF16), 8)),
            "f32x4" => Some(CgTy::SimdVec(Box::new(CgTy::F32), 4)),
            "f32x8" => Some(CgTy::SimdVec(Box::new(CgTy::F32), 8)),
            "f64x2" => Some(CgTy::SimdVec(Box::new(CgTy::F64), 2)),
            "f64x4" => Some(CgTy::SimdVec(Box::new(CgTy::F64), 4)),
            _ => None,
        }
    }

    pub(crate) fn lower_vec_type_args(&mut self, args: &[TypeArg], subst: &HashMap<String, CgTy>) -> CgTy {
        let elem = args
            .first()
            .and_then(|a| match a {
                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                _ => None,
            })
            .unwrap_or(CgTy::U8);
        let len = args
            .get(1)
            .and_then(|a| match a {
                TypeArg::ConstExpr(e) => self.eval_const_i64(e).map(|v| v as usize),
                _ => None,
            })
            .unwrap_or(16);
        CgTy::SimdVec(Box::new(elem), len)
    }

    pub(crate) fn emit_simd_vec_static_call(
        &mut self,
        vty: &CgTy,
        method: &str,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let vll = vty.llvm_name(self.opts.target);
        match method {
            "zero" => Val {
                reg: "zeroinitializer".to_string(),
                ty: vty.clone(),
            },
            "splat" if !args.is_empty() => {
                let s = self.emit_expr(&args[0].value, fctx);
                self.coerce_val(s, vty)
            }
            "load" | "load_aligned" if !args.is_empty() => {
                let mut ptr = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                if let Some(off_arg) = args.get(1) {
                    let off = self.emit_expr(&off_arg.value, fctx);
                    let off64 = self.coerce_val(off, &CgTy::I64);
                    let p2 = self.fresh_tmp();
                    writeln!(self.body_ir, "  {p2} = getelementptr inbounds i8, ptr {ptr}, i64 {}", off64.reg)
                        .unwrap();
                    ptr = p2;
                }
                let al = if method == "load_aligned" {
                    vty.align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
                } else {
                    1
                };
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = load {vll}, ptr {ptr}, align {al}").unwrap();
                Val {
                    reg: t,
                    ty: vty.clone(),
                }
            }
            "from_array" if !args.is_empty() => {
                let av = self.emit_expr(&args[0].value, fctx);
                let ptr = if av.ty.is_aggregate() {
                    av.reg
                } else {
                    self.store_to_slot(&av).ptr
                };
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = load {vll}, ptr {ptr}, align 1").unwrap();
                Val {
                    reg: t,
                    ty: vty.clone(),
                }
            }
            _ => Val {
                reg: "zeroinitializer".to_string(),
                ty: vty.clone(),
            },
        }
    }

    pub(crate) fn emit_simd_vec_method(
        &mut self,
        bval: Val,
        elem: CgTy,
        n: usize,
        field: &str,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let vll = bval.ty.llvm_name(self.opts.target);
        let ell = elem.llvm_name(self.opts.target);
        match field {
            "len" | "lanes" => Val {
                reg: n.to_string(),
                ty: CgTy::U64,
            },
            "bitmask" => {
                // Canonical LLVM idiom -> `PMOVMSKB` (x86_64) / NEON bitmask (ARM64)!
                let mask_vec = if matches!(elem, CgTy::I1) {
                    bval.reg.clone()
                } else {
                    // For integer vectors, extract MSB of each lane (`icmp slt <N x iW> %v, zeroinitializer`)
                    let m = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {m} = icmp slt {vll} {}, zeroinitializer",
                        bval.reg
                    )
                    .unwrap();
                    m
                };
                let bits_ty = format!("i{n}");
                let bc = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {bc} = bitcast <{n} x i1> {mask_vec} to {bits_ty}"
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                if n == 64 {
                    Val {
                        reg: bc,
                        ty: CgTy::U64,
                    }
                } else if n < 64 {
                    let z = self.fresh_tmp();
                    writeln!(self.body_ir, "  {z} = zext {bits_ty} {bc} to i64").unwrap();
                    Val {
                        reg: z,
                        ty: CgTy::U64,
                    }
                } else {
                    let tr = self.fresh_tmp();
                    writeln!(self.body_ir, "  {tr} = trunc {bits_ty} {bc} to i64").unwrap();
                    Val {
                        reg: tr,
                        ty: CgTy::U64,
                    }
                }
            }
            "shuffle" if !args.is_empty() => {
                // Dynamic byte-table lookup (`table.shuffle(indices)` -> PSHUFB / VPSHUFB / NEON TBL!)
                let idx_v = self.emit_expr(&args[0].value, fctx);
                let iv = self.coerce_val(idx_v, &bval.ty);
                if matches!(elem, CgTy::U8 | CgTy::I8) && n == 16 {
                    if self.opts.target == TargetArch::X86_64
                        && (self.has_active_cpu_feature(fctx, "ssse3")
                            || self.has_active_cpu_feature(fctx, "avx2"))
                    {
                        self.declare_intrinsic(
                            "declare <16 x i8> @llvm.x86.ssse3.pshuf.b.128(<16 x i8>, <16 x i8>)",
                        );
                        let t = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {t} = call <16 x i8> @llvm.x86.ssse3.pshuf.b.128(<16 x i8> {}, <16 x i8> {})",
                            bval.reg, iv.reg
                        )
                        .unwrap();
                        self.stats.intrinsics_lowered += 1;
                        return Val {
                            reg: t,
                            ty: bval.ty,
                        };
                    }
                    if self.opts.target == TargetArch::Arm64 {
                        self.declare_intrinsic(
                            "declare <16 x i8> @llvm.aarch64.neon.tbl1.v16i8(<16 x i8>, <16 x i8>)",
                        );
                        // Mask index with 0x8F so high-bit-set (>= 128) maps >= 16 -> 0, matching PSHUFB!
                        let m = self.fresh_tmp();
                        let t = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {m} = and <16 x i8> {}, <i8 -113, i8 -113, i8 -113, i8 -113, i8 -113, i8 -113, i8 -113, i8 -113, i8 -113, i8 -113, i8 -113, i8 -113, i8 -113, i8 -113, i8 -113, i8 -113>",
                            iv.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {t} = call <16 x i8> @llvm.aarch64.neon.tbl1.v16i8(<16 x i8> {}, <16 x i8> {m})",
                            bval.reg
                        )
                        .unwrap();
                        self.stats.intrinsics_lowered += 1;
                        return Val {
                            reg: t,
                            ty: bval.ty,
                        };
                    }
                }
                if matches!(elem, CgTy::U8 | CgTy::I8)
                    && n == 32
                    && self.opts.target == TargetArch::X86_64
                    && self.has_active_cpu_feature(fctx, "avx2")
                {
                    self.declare_intrinsic(
                        "declare <32 x i8> @llvm.x86.avx2.pshuf.b(<32 x i8>, <32 x i8>)",
                    );
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call <32 x i8> @llvm.x86.avx2.pshuf.b(<32 x i8> {}, <32 x i8> {})",
                        bval.reg, iv.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: bval.ty,
                    };
                }
                // Portable exact PSHUFB fallback (works on baseline x86_64 SSE2 too!)
                let mut cur = "zeroinitializer".to_string();
                let lane_mask = (n - 1).min(15);
                for lane in 0..n {
                    let base = (lane / 16) * 16;
                    let idx_b = self.fresh_tmp();
                    let is_neg = self.fresh_tmp();
                    let lo = self.fresh_tmp();
                    let idx_full = self.fresh_tmp();
                    let ext = self.fresh_tmp();
                    let sel = self.fresh_tmp();
                    let next = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {idx_b} = extractelement {vll} {}, i32 {lane}",
                        iv.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {is_neg} = icmp slt {ell} {idx_b}, 0").unwrap();
                    writeln!(self.body_ir, "  {lo} = and {ell} {idx_b}, {lane_mask}").unwrap();
                    if base > 0 {
                        writeln!(self.body_ir, "  {idx_full} = add {ell} {lo}, {base}").unwrap();
                    } else {
                        writeln!(self.body_ir, "  {idx_full} = add {ell} {lo}, 0").unwrap();
                    }
                    writeln!(
                        self.body_ir,
                        "  {ext} = extractelement {vll} {}, {ell} {idx_full}",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {sel} = select i1 {is_neg}, {ell} 0, {ell} {ext}"
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {next} = insertelement {vll} {cur}, {ell} {sel}, i32 {lane}"
                    )
                    .unwrap();
                    cur = next;
                }
                Val {
                    reg: cur,
                    ty: bval.ty,
                }
            }
            "fma" if args.len() >= 2 && elem.is_float() => {
                let bv = self.emit_expr(&args[0].value, fctx);
                let cv = self.emit_expr(&args[1].value, fctx);
                let b = self.coerce_val(bv, &bval.ty);
                let c = self.coerce_val(cv, &bval.ty);
                let fb = elem.float_bits();
                let suffix = match elem {
                    CgTy::BF16 => format!("v{n}bf16"),
                    _ => format!("v{n}f{fb}"),
                };
                let intr = format!("llvm.fma.{suffix}");
                self.declare_intrinsic(&format!("declare {vll} @{intr}({vll}, {vll}, {vll})"));
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call {vll} @{intr}({vll} {}, {vll} {}, {vll} {})",
                    bval.reg, b.reg, c.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: bval.ty,
                }
            }
            "sum" | "hsum" => {
                let t = self.fresh_tmp();
                if elem.is_float() {
                    let fb = elem.float_bits();
                    let suffix = match elem {
                        CgTy::BF16 => format!("v{n}bf16"),
                        _ => format!("v{n}f{fb}"),
                    };
                    let intr = format!("llvm.vector.reduce.fadd.{suffix}");
                    self.declare_intrinsic(&format!("declare {ell} @{intr}({ell}, {vll})"));
                    let fmf = self.fmf();
                    let zero_f = if matches!(elem, CgTy::F16 | CgTy::BF16) {
                        let zt = self.fresh_tmp();
                        writeln!(self.body_ir, "  {zt} = fptrunc double 0.0 to {ell}").unwrap();
                        zt
                    } else {
                        "0.0".to_string()
                    };
                    writeln!(
                        self.body_ir,
                        "  {t} = call {fmf}{ell} @{intr}({ell} {zero_f}, {vll} {})",
                        bval.reg
                    )
                    .unwrap();
                } else {
                    let bits = elem.int_bits();
                    let intr = format!("llvm.vector.reduce.add.v{n}i{bits}");
                    self.declare_intrinsic(&format!("declare {ell} @{intr}({vll})"));
                    writeln!(self.body_ir, "  {t} = call {ell} @{intr}({vll} {})", bval.reg)
                        .unwrap();
                }
                self.stats.intrinsics_lowered += 1;
                Val { reg: t, ty: elem }
            }
            "dot" if !args.is_empty() => {
                let rv = self.emit_expr(&args[0].value, fctx);
                let prod = self.emit_binop(BinOp::Mul, bval, rv);
                let (pe, pn) = match &prod.ty {
                    CgTy::SimdVec(e, n) => ((**e).clone(), *n),
                    _ => return prod,
                };
                self.emit_simd_vec_method(prod, pe, pn, "sum", &[], fctx)
            }
            "dot_i8x16" if !args.is_empty() && n == 16 => {
                // Quantized 16-lane int8 dot product -> i32 (lowers to SDOT on ARM64 / VPMADDUBSW on x86_64)
                let rv = self.emit_expr(&args[0].value, fctx);
                let r = self.coerce_val(rv, &bval.ty);
                let ext_op = if elem.is_unsigned() { "zext" } else { "sext" };
                let a32 = self.fresh_tmp();
                let b32 = self.fresh_tmp();
                let prod = self.fresh_tmp();
                let sum = self.fresh_tmp();
                writeln!(self.body_ir, "  {a32} = {ext_op} {vll} {} to <16 x i32>", bval.reg)
                    .unwrap();
                writeln!(self.body_ir, "  {b32} = {ext_op} {vll} {} to <16 x i32>", r.reg)
                    .unwrap();
                writeln!(self.body_ir, "  {prod} = mul <16 x i32> {a32}, {b32}").unwrap();
                self.declare_intrinsic("declare i32 @llvm.vector.reduce.add.v16i32(<16 x i32>)");
                writeln!(
                    self.body_ir,
                    "  {sum} = call i32 @llvm.vector.reduce.add.v16i32(<16 x i32> {prod})"
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: sum,
                    ty: CgTy::I32,
                }
            }
            "min" | "max" if !args.is_empty() => {
                let rv = self.emit_expr(&args[0].value, fctx);
                let r = self.coerce_val(rv, &bval.ty);
                let is_min = field == "min";
                let intr = if elem.is_float() {
                    let fb = elem.float_bits();
                    let suf = match elem {
                        CgTy::BF16 => format!("v{n}bf16"),
                        _ => format!("v{n}f{fb}"),
                    };
                    if is_min {
                        format!("llvm.minnum.{suf}")
                    } else {
                        format!("llvm.maxnum.{suf}")
                    }
                } else {
                    let bits = elem.int_bits();
                    match (is_min, elem.is_unsigned()) {
                        (true, true) => format!("llvm.umin.v{n}i{bits}"),
                        (true, false) => format!("llvm.smin.v{n}i{bits}"),
                        (false, true) => format!("llvm.umax.v{n}i{bits}"),
                        (false, false) => format!("llvm.smax.v{n}i{bits}"),
                    }
                };
                self.declare_intrinsic(&format!("declare {vll} @{intr}({vll}, {vll})"));
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call {vll} @{intr}({vll} {}, {vll} {})",
                    bval.reg, r.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: bval.ty,
                }
            }
            "sat_add" | "sat_sub" if !args.is_empty() && elem.is_int() => {
                let rv = self.emit_expr(&args[0].value, fctx);
                let op = if field == "sat_add" {
                    BinOp::Add
                } else {
                    BinOp::Sub
                };
                self.try_emit_saturating_binop(op, &bval, &rv)
                    .unwrap_or(bval)
            }
            "store" | "store_aligned" | "stream_store" if !args.is_empty() => {
                let mut ptr = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                if let Some(off_arg) = args.get(1) {
                    let off = self.emit_expr(&off_arg.value, fctx);
                    let off64 = self.coerce_val(off, &CgTy::I64);
                    let p2 = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {p2} = getelementptr inbounds i8, ptr {ptr}, i64 {}",
                        off64.reg
                    )
                    .unwrap();
                    ptr = p2;
                }
                let al = if field == "store" {
                    1
                } else {
                    bval.ty
                        .align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
                };
                if field == "stream_store" {
                    let md = self.nontemporal_md();
                    writeln!(
                        self.body_ir,
                        "  store {vll} {}, ptr {ptr}, align {al}, !nontemporal !{md}",
                        bval.reg
                    )
                    .unwrap();
                } else {
                    writeln!(
                        self.body_ir,
                        "  store {vll} {}, ptr {ptr}, align {al}",
                        bval.reg
                    )
                    .unwrap();
                }
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "to_array" => {
                let fa_ty = CgTy::FixedArray(Box::new(elem), n);
                let out = self.alloc_agg(&fa_ty);
                writeln!(
                    self.body_ir,
                    "  store {vll} {}, ptr {}, align 1",
                    bval.reg, out.reg
                )
                .unwrap();
                out
            }
            "get" if !args.is_empty() => {
                let iv = self.emit_expr(&args[0].value, fctx);
                let i64v = self.coerce_val(iv, &CgTy::I64);
                let clamped = self.fresh_tmp();
                let t = self.fresh_tmp();
                if n.is_power_of_two() {
                    let mask = (n as u64).saturating_sub(1);
                    writeln!(self.body_ir, "  {clamped} = and i64 {}, {mask}", i64v.reg).unwrap();
                } else {
                    writeln!(self.body_ir, "  {clamped} = urem i64 {}, {n}", i64v.reg).unwrap();
                }
                writeln!(
                    self.body_ir,
                    "  {t} = extractelement {vll} {}, i64 {clamped}",
                    bval.reg
                )
                .unwrap();
                Val { reg: t, ty: elem }
            }
            _ => bval,
        }
    }

}
