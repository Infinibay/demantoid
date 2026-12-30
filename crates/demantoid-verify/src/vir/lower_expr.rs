use super::*;

impl<'a> VirLowerer<'a> {
    pub(super) fn lower_expr_internal(
        &self,
        expr: &Expr,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> VirExpr {
        self.lower_expr_with_consts(expr, self_replacement, env, var_types, &mut HashSet::new())
    }

    pub(super) fn lower_expr_with_consts(
        &self,
        expr: &Expr,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        active_consts: &mut HashSet<String>,
    ) -> VirExpr {
        match &expr.kind {
            ExprKind::IntLit(raw) => VirExpr::Int(parse_int_lit(raw)),
            ExprKind::BoolLit(b) => VirExpr::Bool(*b),
            ExprKind::Nil => VirExpr::ctor("None", Vec::new()),
            ExprKind::Ident(name) => {
                if name == "self" {
                    if let Some(rep) = self_replacement {
                        return rep.clone();
                    }
                }
                if let Some(mapped) = env.get(name) {
                    mapped.clone()
                } else if !var_types.contains_key(name) {
                    if name == "Unit" {
                        return VirExpr::Unit;
                    }
                    if name == "None" {
                        return VirExpr::ctor("None", Vec::new());
                    }
                    // Implicit zero-arg method call on `self` inside `impl`/`extend`
                    if let Some(Ty::Struct { name: st_name, .. }) =
                        var_types.get("self").map(|t| t.base_ty())
                    {
                        if self
                            .checked
                            .methods
                            .contains_key(&(st_name.clone(), name.clone()))
                        {
                            let self_val = self_replacement
                                .cloned()
                                .or_else(|| env.get("self").cloned())
                                .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                            return VirExpr::FnCall {
                                name: format!("{st_name}.{name}"),
                                args: vec![self_val],
                            };
                        }
                    }
                    if let Some((const_mod, const_key, (_, const_expr))) =
                        self.lookup_unqualified_const(name)
                    {
                        if active_consts.insert(const_key.clone()) {
                            let prev_mod = self.current_mod_prefix.replace(const_mod);
                            let v = self.lower_expr_with_consts(
                                const_expr,
                                None,
                                &HashMap::new(),
                                &HashMap::new(),
                                active_consts,
                            );
                            self.current_mod_prefix.replace(prev_mod);
                            active_consts.remove(&const_key);
                            v
                        } else {
                            VirExpr::Var(name.clone())
                        }
                    } else {
                        VirExpr::Var(name.clone())
                    }
                } else {
                    VirExpr::Var(name.clone())
                }
            }
            ExprKind::FieldRef(field) => {
                let base = if let Some(rep) = self_replacement {
                    rep.clone()
                } else if let Some(mapped) = env.get("self") {
                    mapped.clone()
                } else {
                    VirExpr::Var("self".to_string())
                };
                VirExpr::Field {
                    base: Box::new(base),
                    field: field.clone(),
                }
            }
            ExprKind::Path { base, member } => {
                if let ExprKind::Ident(b) = &base.kind {
                    match (b.as_str(), member.as_str()) {
                        ("Int128" | "I128", "MIN") => {
                            return VirExpr::Int(BigInt::from_i128(i128::MIN));
                        }
                        ("Int128" | "I128", "MAX") => {
                            return VirExpr::Int(BigInt::from_i128(i128::MAX));
                        }
                        ("UInt128" | "U128", "MAX") => {
                            return VirExpr::Int(BigInt::from_u128(u128::MAX));
                        }
                        ("UInt128" | "U128", "MIN") => return VirExpr::int(0),
                        ("Int64" | "I64" | "Int" | "ISize", "MIN") => return VirExpr::Int(i64_min()),
                        ("Int64" | "I64" | "Int" | "ISize", "MAX") => return VirExpr::Int(i64_max()),
                        ("UInt64" | "U64" | "UInt" | "Size" | "USize", "MAX") => {
                            return VirExpr::Int(u64_max());
                        }
                        ("UInt64" | "U64" | "UInt" | "Size" | "USize", "MIN") => {
                            return VirExpr::int(0)
                        }
                        ("Int32" | "I32", "MIN") => return VirExpr::int(i32::MIN as i64),
                        ("Int32" | "I32", "MAX") => return VirExpr::int(i32::MAX as i64),
                        ("UInt32" | "U32", "MAX") => {
                            return VirExpr::Int(BigInt::from_u64(u32::MAX as u64))
                        }
                        ("UInt32" | "U32", "MIN") => return VirExpr::int(0),
                        ("Int16" | "I16", "MIN") => return VirExpr::int(i16::MIN as i64),
                        ("Int16" | "I16", "MAX") => return VirExpr::int(i16::MAX as i64),
                        ("UInt16" | "U16", "MAX") => return VirExpr::int(u16::MAX as i64),
                        ("UInt16" | "U16", "MIN") => return VirExpr::int(0),
                        ("Int8" | "I8", "MIN") => return VirExpr::int(-128),
                        ("Int8" | "I8", "MAX") => return VirExpr::int(127),
                        ("UInt8" | "U8" | "Byte", "MAX") => return VirExpr::int(255),
                        ("UInt8" | "U8" | "Byte", "MIN") => return VirExpr::int(0),
                        _ => {}
                    }
                    if self.enums.contains_key(b) {
                        return VirExpr::ctor(format!("{b}::{member}"), Vec::new());
                    }
                }
                VirExpr::Field {
                    base: Box::new(self.lower_expr_with_consts(
                        base,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    )),
                    field: member.clone(),
                }
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if matches!(&base.kind, ExprKind::Ident(b) if b == "gpu")
                    && !env.contains_key("gpu")
                {
                    let gpu_var = match field.as_str() {
                        "id" | "global_id" | "global_id_x" => Some("__gpu_id"),
                        "block_id" | "block_id_x" => Some("__gpu_block_id_x"),
                        "thread_id" | "thread_id_x" => Some("__gpu_thread_id_x"),
                        "block_dim" | "block_dim_x" => Some("__gpu_block_dim_x"),
                        "grid_dim" | "grid_dim_x" => Some("__gpu_grid_dim_x"),
                        "block_id_y" => Some("__gpu_block_id_y"),
                        "thread_id_y" => Some("__gpu_thread_id_y"),
                        "block_dim_y" => Some("__gpu_block_dim_y"),
                        "grid_dim_y" => Some("__gpu_grid_dim_y"),
                        "subgroup_size" => Some("__gpu_subgroup_size"),
                        "lane_id" => Some("__gpu_lane_id"),
                        _ => None,
                    };
                    if let Some(gv) = gpu_var {
                        return VirExpr::Var(gv.to_string());
                    }
                }
                if field == "len"
                    && matches!(
                        self.infer_expr_ty(base, var_types)
                            .as_ref()
                            .map(|t| t.base_ty()),
                        Some(Ty::GpuSlice(_) | Ty::Array(_))
                    )
                {
                    return VirExpr::Field {
                        base: Box::new(self.lower_expr_with_consts(
                            base,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        )),
                        field: "size".to_string(),
                    };
                }
                if let Some((target_mod, const_key, (_, const_expr))) =
                    self.resolve_module_const(base, field, Some(env), Some(var_types))
                {
                    if active_consts.insert(const_key.clone()) {
                        let prev_mod = self.current_mod_prefix.replace(Some(target_mod));
                        let v = self.lower_expr_with_consts(
                            const_expr,
                            None,
                            &HashMap::new(),
                            &HashMap::new(),
                            active_consts,
                        );
                        self.current_mod_prefix.replace(prev_mod);
                        active_consts.remove(&const_key);
                        return v;
                    }
                }
                if field == "sum" {
                    if let Some(seq_sum) = self.try_lower_seq_sum(
                        base,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    ) {
                        return seq_sum;
                    }
                }
                if matches!(field.as_str(), "unbox" | "into_inner")
                    || (field == "value"
                        && matches!(
                            self.infer_expr_ty(base, var_types).as_ref().map(|t| t.base_ty()),
                            Some(Ty::Box(_))
                        ))
                {
                    return self.lower_expr_with_consts(
                        base,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    );
                }
                if field == "to_int"
                    || field == "to_i128"
                    || field == "to_u64_exact"
                    || field == "to_i64_exact"
                {
                    let non_int = matches!(
                        self.infer_expr_ty(base, var_types).as_ref().map(|t| t.base_ty()),
                        Some(
                            Ty::Float64
                                | Ty::Float32
                                | Ty::String
                                | Ty::Str
                                | Ty::Bytes
                                | Ty::Bool
                                | Ty::Char
                        )
                    );
                    if !non_int {
                        return self.lower_expr_with_consts(
                            base,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        );
                    }
                }
                let lossless_widen = matches!(
                    (
                        field.as_str(),
                        self.infer_expr_ty(base, var_types)
                            .as_ref()
                            .map(|t| t.base_ty()),
                    ),
                    ("to_u16", Some(Ty::UInt8))
                        | ("to_u32", Some(Ty::UInt8 | Ty::UInt16))
                        | (
                            "to_u64" | "to_size" | "to_usize",
                            Some(Ty::UInt8 | Ty::UInt16 | Ty::UInt32)
                        )
                        | ("to_i16", Some(Ty::Int8 | Ty::UInt8))
                        | ("to_i32", Some(Ty::Int8 | Ty::UInt8 | Ty::Int16 | Ty::UInt16))
                        | (
                            "to_i64",
                            Some(
                                Ty::Int8
                                    | Ty::UInt8
                                    | Ty::Int16
                                    | Ty::UInt16
                                    | Ty::Int32
                                    | Ty::UInt32
                            ),
                        )
                );
                if lossless_widen {
                    return self.lower_expr_with_consts(
                        base,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    );
                }
                if field == "to_u128" {
                    // Soundly treat `.to_u128` as exact identity only when receiver is known unsigned
                    if self
                        .infer_expr_ty(base, var_types)
                        .map(|t| Self::is_unsigned_ty(&t))
                        .unwrap_or(false)
                    {
                        return self.lower_expr_with_consts(
                            base,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        );
                    }
                }
                if let Some((callee_name, Some(recv_vir))) =
                    self.resolve_verified_callee(expr, self_replacement, env, var_types)
                {
                    if self
                        .fn_has_mut_params
                        .get(&callee_name)
                        .copied()
                        .or_else(|| self.fn_summaries.get(&callee_name).map(|s| s.has_mut_params))
                        .unwrap_or(false)
                    {
                        return VirExpr::Opaque(self.fresh_tmp("mut_call"));
                    }
                    if let Some(resolved_args) = self.resolve_call_args(
                        &callee_name,
                        Some(recv_vir),
                        &[],
                        self_replacement,
                        env,
                        var_types,
                    ) {
                        return VirExpr::FnCall {
                            name: callee_name,
                            args: resolved_args,
                        };
                    }
                }
                VirExpr::Field {
                    base: Box::new(self.lower_expr_with_consts(
                        base,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    )),
                    field: field.clone(),
                }
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::Ident(name) = &callee.kind {
                    if name == "old" && args.len() == 1 {
                        // Preserve alpha-renamed quantifier bindings (`__q_*`) inside `old(...)`
                        // while clearing local SSA bindings so `old(x)` refers to entry-state `x`.
                        let q_env: HashMap<String, VirExpr> = env
                            .iter()
                            .filter(|(_, v)| {
                                matches!(v, VirExpr::Var(vn) if vn.starts_with("__q_"))
                            })
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect();
                        return self.lower_expr_with_consts(
                            &args[0].value,
                            self_replacement,
                            &q_env,
                            var_types,
                            active_consts,
                        );
                    }
                    if matches!(name.as_str(), "Ok" | "Err" | "Some") && args.len() == 1 {
                        let inner = self.lower_expr_with_consts(
                            &args[0].value,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        );
                        return VirExpr::ctor(name.clone(), vec![inner]);
                    }
                    // Struct literal constructor `MyStruct(f1: v1, ...)`
                    if let Some(st) = self.structs.get(name) {
                        if let Some(fields) = self.lower_struct_ctor_args(
                            st,
                            args,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        ) {
                            return VirExpr::StructLit {
                                name: name.clone(),
                                fields,
                            };
                        }
                    }
                }
                // Enum tuple variant constructor `EnumName::Variant(args...)`
                if let ExprKind::Path { base, member } = &callee.kind {
                    if let ExprKind::Ident(en) = &base.kind {
                        if self.enums.contains_key(en) {
                            let lowered_args = args
                                .iter()
                                .map(|a| {
                                    self.lower_expr_with_consts(
                                        &a.value,
                                        self_replacement,
                                        env,
                                        var_types,
                                        active_consts,
                                    )
                                })
                                .collect();
                            return VirExpr::ctor(format!("{en}::{member}"), lowered_args);
                        }
                    }
                }
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "trunc_div" && args.len() == 1 {
                        let l = self.lower_expr_with_consts(
                            base,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        );
                        let r = self.lower_expr_with_consts(
                            &args[0].value,
                            self_replacement,
                            env,
                            var_types,
                            active_consts,
                        );
                        return VirExpr::tdiv(l, r);
                    }
                    // Transparent `Box.new(x)` / `Box[T].new(x)` in VIR
                    if field == "new" && args.len() == 1 && !self.structs.contains_key("Box") {
                        let is_box = match &base.kind {
                            ExprKind::Ident(n) => n == "Box",
                            ExprKind::Call { callee: inner_c, .. } => {
                                matches!(&inner_c.kind, ExprKind::Ident(n) if n == "Box")
                            }
                            _ => false,
                        };
                        if is_box {
                            return self.lower_expr_with_consts(
                                &args[0].value,
                                self_replacement,
                                env,
                                var_types,
                                active_consts,
                            );
                        }
                    }
                    // Struct auto-constructor `MyStruct.new(field: val, ...)` (when no custom `def new`)
                    if field == "new" {
                        if let ExprKind::Ident(st_name) = &base.kind {
                            if !self
                                .checked
                                .methods
                                .contains_key(&(st_name.clone(), "new".to_string()))
                            {
                                if let Some(st) = self.structs.get(st_name) {
                                    if let Some(fields) = self.lower_struct_ctor_args(
                                        st,
                                        args,
                                        self_replacement,
                                        env,
                                        var_types,
                                        active_consts,
                                    ) {
                                        return VirExpr::StructLit {
                                            name: st_name.clone(),
                                            fields,
                                        };
                                    }
                                }
                            }
                        }
                    }
                    // Sequence boolean count: `arr.view.count(|u| !u)` / `arr.count(|u| u)`
                    if field == "count" && args.len() == 1 {
                        if let Some(target) = extract_count_bool_lambda(&args[0].value) {
                            let arr_ast = match &base.kind {
                                ExprKind::FieldAccess {
                                    base: inner,
                                    field: f2,
                                    ..
                                } if f2 == "view" => inner.as_ref(),
                                _ => base.as_ref(),
                            };
                            let arr_vir = self.lower_expr_with_consts(
                                arr_ast,
                                self_replacement,
                                env,
                                var_types,
                                active_consts,
                            );
                            let len_vir = self.array_len_expr(arr_ast, &arr_vir, env, var_types);
                            return VirExpr::CountBool {
                                array: Box::new(arr_vir),
                                len: Box::new(len_vir),
                                target,
                            };
                        }
                    }
                }
                if let Some((callee_name, receiver)) =
                    self.resolve_verified_callee(callee, self_replacement, env, var_types)
                {
                    if self
                        .fn_has_mut_params
                        .get(&callee_name)
                        .copied()
                        .or_else(|| self.fn_summaries.get(&callee_name).map(|s| s.has_mut_params))
                        .unwrap_or(false)
                    {
                        return VirExpr::Opaque(self.fresh_tmp("mut_call"));
                    }
                    if let Some(resolved_args) = self.resolve_call_args(
                        &callee_name,
                        receiver,
                        args,
                        self_replacement,
                        env,
                        var_types,
                    ) {
                        return VirExpr::FnCall {
                            name: callee_name,
                            args: resolved_args,
                        };
                    }
                }
                if let ExprKind::Ident(name) = &callee.kind {
                    if !name.ends_with('!') && args.iter().all(|a| a.name.is_none()) {
                        // Check if this is an implicit `self` method call inside `impl`/`extend`
                        if let Some(st_name) = var_types.get("self").and_then(ty_owner_name) {
                            if !self.checked.functions.contains_key(name)
                                && self
                                    .checked
                                    .methods
                                    .contains_key(&(st_name.clone(), name.clone()))
                            {
                                let self_val = self_replacement
                                    .cloned()
                                    .or_else(|| env.get("self").cloned())
                                    .unwrap_or_else(|| VirExpr::Var("self".to_string()));
                                let mut lowered_args = vec![self_val];
                                for a in args {
                                    lowered_args.push(self.lower_expr_with_consts(
                                        &a.value,
                                        self_replacement,
                                        env,
                                        var_types,
                                        active_consts,
                                    ));
                                }
                                return VirExpr::FnCall {
                                    name: format!("{st_name}.{name}"),
                                    args: lowered_args,
                                };
                            }
                        }
                        let lowered_args = args
                            .iter()
                            .map(|a| {
                                self.lower_expr_with_consts(
                                    &a.value,
                                    self_replacement,
                                    env,
                                    var_types,
                                    active_consts,
                                )
                            })
                            .collect();
                        return VirExpr::FnCall {
                            name: self.resolve_unqualified_any_fn(name),
                            args: lowered_args,
                        };
                    }
                }
                VirExpr::Opaque(self.fresh_tmp("call"))
            }
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Not => VirExpr::not(self.lower_expr_with_consts(
                    inner,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                )),
                UnaryOp::Neg => VirExpr::Neg(Box::new(self.lower_expr_with_consts(
                    inner,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                ))),
                UnaryOp::Take | UnaryOp::Mut => self.lower_expr_with_consts(
                    inner,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                ),
                UnaryOp::Try => VirExpr::Opaque(self.fresh_tmp("try")),
            },
            ExprKind::Binary { op, left, right } => {
                if matches!(op, BinOp::In) {
                    return self.lower_in_expr(left, right, self_replacement, env, var_types);
                }
                let l = self.lower_expr_with_consts(
                    left,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                );
                let r = self.lower_expr_with_consts(
                    right,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                );
                match op {
                    BinOp::Implies => VirExpr::implies(l, r),
                    BinOp::And => VirExpr::and(l, r),
                    BinOp::Or => VirExpr::or(l, r),
                    BinOp::Eq => VirExpr::eq(l, r),
                    BinOp::Ne => VirExpr::ne(l, r),
                    BinOp::Lt => VirExpr::lt(l, r),
                    BinOp::Le => VirExpr::le(l, r),
                    BinOp::Gt => VirExpr::gt(l, r),
                    BinOp::Ge => VirExpr::ge(l, r),
                    BinOp::Add => VirExpr::add(l, r),
                    BinOp::Sub => VirExpr::sub(l, r),
                    BinOp::Mul => VirExpr::mul(l, r),
                    BinOp::Div => VirExpr::tdiv(l, r),
                    BinOp::Rem => VirExpr::tmod(l, r),
                    BinOp::BitAnd => VirExpr::BitAnd(Box::new(l), Box::new(r)),
                    BinOp::BitOr => VirExpr::BitOr(Box::new(l), Box::new(r)),
                    BinOp::BitXor => VirExpr::BitXor(Box::new(l), Box::new(r)),
                    BinOp::Shl => VirExpr::Shl(Box::new(l), Box::new(r)),
                    BinOp::Shr => VirExpr::Shr(Box::new(l), Box::new(r)),
                    BinOp::Coalesce | BinOp::In => VirExpr::Opaque(self.fresh_tmp("binop")),
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let mut expr_env = env.clone();
                if let Some(rep) = self_replacement {
                    expr_env.insert("self".to_string(), rep.clone());
                }
                self.lower_if_cps(
                    cond,
                    then_branch,
                    elsifs,
                    else_branch.as_deref(),
                    &expr_env,
                    var_types,
                    &VirExpr::Unit,
                    &|v, _, _, _| v,
                    None,
                    &|v, _, _, _| v,
                )
            }
            ExprKind::Match { scrutinee, arms } => {
                let mut expr_env = env.clone();
                if let Some(rep) = self_replacement {
                    expr_env.insert("self".to_string(), rep.clone());
                }
                self.lower_match_cps(
                    scrutinee,
                    arms,
                    &expr_env,
                    var_types,
                    &VirExpr::Unit,
                    &|v, _, _, _| v,
                    None,
                    &|v, _, _, _| v,
                )
            }
            ExprKind::Index { base, index } => {
                let arr = self.lower_expr_with_consts(
                    base,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                );
                let idx = self.lower_expr_with_consts(
                    index,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                );
                VirExpr::select(arr, idx)
            }
            ExprKind::Forall { var, domain, body } => {
                if let ExprKind::Range {
                    start: Some(lo),
                    end: Some(hi),
                    inclusive,
                } = &domain.kind
                {
                    let lo_v = self.lower_expr_with_consts(
                        lo,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    );
                    let raw_hi_v = self.lower_expr_with_consts(
                        hi,
                        self_replacement,
                        env,
                        var_types,
                        active_consts,
                    );
                    // Honor Demantoid range semantics: `..` and `..=` are inclusive (`[lo, hi]`
                    // == `[lo, hi + 1)`), while `...` is exclusive (`[lo, hi)`).
                    let hi_v = if *inclusive {
                        VirExpr::add(raw_hi_v, VirExpr::int(1))
                    } else {
                        raw_hi_v
                    };
                    // Alpha-rename binder to a fresh name so outer SSA expressions referencing
                    // `var` can never be captured by the quantifier.
                    let qv = self.fresh_tmp(&format!("q_{var}"));
                    let mut q_env = env.clone();
                    q_env.insert(var.clone(), VirExpr::Var(qv.clone()));
                    let mut q_types = var_types.clone();
                    q_types.insert(var.clone(), Ty::Int64);
                    let body_v = self.lower_expr_with_consts(
                        body,
                        self_replacement,
                        &q_env,
                        &q_types,
                        active_consts,
                    );
                    VirExpr::ForallRange {
                        var: qv,
                        lo: Box::new(lo_v),
                        hi: Box::new(hi_v),
                        body: Box::new(body_v),
                    }
                } else {
                    VirExpr::Opaque(self.fresh_tmp("forall"))
                }
            }
            ExprKind::StructUpdate { base, updates } => {
                let b = self.lower_expr_with_consts(
                    base,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                );
                if updates.is_empty() {
                    b
                } else {
                    let ups = updates
                        .iter()
                        .map(|(fname, fval)| {
                            (
                                fname.clone(),
                                self.lower_expr_with_consts(
                                    fval,
                                    self_replacement,
                                    env,
                                    var_types,
                                    active_consts,
                                ),
                            )
                        })
                        .collect();
                    VirExpr::StructUpdate {
                        base: Box::new(b),
                        updates: ups,
                    }
                }
            }
            _ => VirExpr::Opaque(self.fresh_tmp("expr")),
        }
    }

    pub(super) fn lower_in_expr(
        &self,
        left: &Expr,
        right: &Expr,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> VirExpr {
        let l = self.lower_expr_internal(left, self_replacement, env, var_types);
        match &right.kind {
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => match (start.as_deref(), end.as_deref()) {
                (Some(s), Some(e)) => {
                    let sv = self.lower_expr_internal(s, self_replacement, env, var_types);
                    let ev = self.lower_expr_internal(e, self_replacement, env, var_types);
                    let hi = if *inclusive {
                        VirExpr::le(l.clone(), ev)
                    } else {
                        VirExpr::lt(l.clone(), ev)
                    };
                    VirExpr::and(VirExpr::le(sv, l), hi)
                }
                (Some(s), None) => VirExpr::le(
                    self.lower_expr_internal(s, self_replacement, env, var_types),
                    l,
                ),
                (None, Some(e)) => {
                    let ev = self.lower_expr_internal(e, self_replacement, env, var_types);
                    if *inclusive {
                        VirExpr::le(l, ev)
                    } else {
                        VirExpr::lt(l, ev)
                    }
                }
                (None, None) => VirExpr::Bool(true),
            },
            ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) => {
                if elems.is_empty() {
                    VirExpr::Bool(false)
                } else {
                    let mut iter = elems.iter().map(|el| {
                        VirExpr::eq(
                            l.clone(),
                            self.lower_expr_internal(el, self_replacement, env, var_types),
                        )
                    });
                    let first = iter.next().unwrap();
                    iter.fold(first, VirExpr::or)
                }
            }
            // Sound fallback: unknown container membership is opaque (NOT `false`!)
            _ => self.opaque_bool("in"),
        }
    }

    pub(super) fn try_lower_seq_sum(
        &self,
        base: &Expr,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        active_consts: &mut HashSet<String>,
    ) -> Option<VirExpr> {
        // Pattern 1: `arr(.view)?.map(|a| a.field(.to_int)?).sum`
        if let ExprKind::Call { callee, args, .. } = &base.kind {
            if args.len() == 1 {
                if let ExprKind::FieldAccess {
                    base: map_recv,
                    field: map_f,
                    ..
                } = &callee.kind
                {
                    if map_f == "map" {
                        if let Some(field_opt) = extract_sum_field_lambda(&args[0].value) {
                            let arr_ast = match &map_recv.kind {
                                ExprKind::FieldAccess {
                                    base: inner,
                                    field: f2,
                                    ..
                                } if f2 == "view" => inner.as_ref(),
                                _ => map_recv.as_ref(),
                            };
                            let arr_vir = self.lower_expr_with_consts(
                                arr_ast,
                                self_replacement,
                                env,
                                var_types,
                                active_consts,
                            );
                            let len_vir = self.array_len_expr(arr_ast, &arr_vir, env, var_types);
                            return Some(VirExpr::SeqSum {
                                array: Box::new(arr_vir),
                                len: Box::new(len_vir),
                                field: field_opt,
                            });
                        }
                    }
                }
            }
        }
        // Pattern 2: `arr.view.sum` (direct sum of integer array)
        if let ExprKind::FieldAccess {
            base: inner,
            field: f2,
            ..
        } = &base.kind
        {
            if f2 == "view" {
                let arr_vir = self.lower_expr_with_consts(
                    inner,
                    self_replacement,
                    env,
                    var_types,
                    active_consts,
                );
                let len_vir = self.array_len_expr(inner, &arr_vir, env, var_types);
                return Some(VirExpr::SeqSum {
                    array: Box::new(arr_vir),
                    len: Box::new(len_vir),
                    field: None,
                });
            }
        }
        None
    }

    pub(super) fn lower_struct_ctor_args(
        &self,
        st: &StructDecl,
        args: &[Arg],
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
        active_consts: &mut HashSet<String>,
    ) -> Option<Vec<(String, VirExpr)>> {
        let mut fields = Vec::with_capacity(args.len());
        for (idx, arg) in args.iter().enumerate() {
            let fname = if let Some(n) = &arg.name {
                n.clone()
            } else {
                st.fields.get(idx)?.name.clone()
            };
            let fval = self.lower_expr_with_consts(
                &arg.value,
                self_replacement,
                env,
                var_types,
                active_consts,
            );
            fields.push((fname, fval));
        }
        Some(fields)
    }

    pub(super) fn resolve_const_pattern_variant<'b>(
        &'b self,
        path: &'b [String],
        args: &[Pattern],
        scrut_ty: Option<&Ty>,
    ) -> Option<(&'b str, &'b Expr)> {
        if path.len() != 1 || !args.is_empty() {
            return None;
        }
        let name = path[0].as_str();
        let is_ty_variant = match scrut_ty.map(|t| t.base_ty()) {
            Some(Ty::Option(_)) => name == "None",
            Some(Ty::Result(_, _)) => matches!(name, "Ok" | "Err"),
            Some(Ty::Enum(ename)) => self
                .enums
                .get(ename)
                .is_some_and(|en| en.variants.iter().any(|v| v.name == name)),
            Some(_) => false,
            None => {
                matches!(name, "None" | "Some" | "Ok" | "Err")
                    || self
                        .enums
                        .values()
                        .any(|en| en.variants.iter().any(|v| v.name == name))
            }
        };
        if !is_ty_variant {
            if let Some((_, const_expr)) = self.consts.get(name) {
                return Some((name, const_expr));
            }
        }
        None
    }

    pub(super) fn lower_pattern_match(
        &self,
        scrut: &VirExpr,
        scrut_ty: Option<&Ty>,
        pat: &Pattern,
        self_replacement: Option<&VirExpr>,
        env: &HashMap<String, VirExpr>,
        var_types: &HashMap<String, Ty>,
    ) -> Option<(VirExpr, Vec<(String, VirExpr)>)> {
        match pat {
            Pattern::Wildcard => Some((VirExpr::Bool(true), Vec::new())),
            Pattern::Ident(name) => {
                if let Some((_, const_expr)) = self.consts.get(name) {
                    let mut active = HashSet::new();
                    active.insert(name.clone());
                    let cv = self.lower_expr_with_consts(
                        const_expr,
                        None,
                        &HashMap::new(),
                        &HashMap::new(),
                        &mut active,
                    );
                    Some((VirExpr::eq(scrut.clone(), cv), Vec::new()))
                } else {
                    Some((VirExpr::Bool(true), vec![(name.clone(), scrut.clone())]))
                }
            }
            Pattern::Literal(lit_expr) => {
                let lit_v = self.lower_expr_internal(lit_expr, self_replacement, env, var_types);
                Some((VirExpr::eq(scrut.clone(), lit_v), Vec::new()))
            }
            Pattern::Range {
                start,
                end,
                inclusive,
            } => {
                let sv = self.lower_expr_internal(start, self_replacement, env, var_types);
                let ev = self.lower_expr_internal(end, self_replacement, env, var_types);
                let hi = if *inclusive {
                    VirExpr::le(scrut.clone(), ev)
                } else {
                    VirExpr::lt(scrut.clone(), ev)
                };
                Some((VirExpr::and(VirExpr::le(sv, scrut.clone()), hi), Vec::new()))
            }
            Pattern::Or(pats) => {
                let mut conds = Vec::with_capacity(pats.len());
                for p in pats {
                    let (c, binds) = self.lower_pattern_match(
                        scrut,
                        scrut_ty,
                        p,
                        self_replacement,
                        env,
                        var_types,
                    )?;
                    if !binds.is_empty() {
                        return None;
                    }
                    conds.push(c);
                }
                let cond = conds
                    .into_iter()
                    .reduce(VirExpr::or)
                    .unwrap_or(VirExpr::Bool(false));
                Some((cond, Vec::new()))
            }
            Pattern::Variant { path, args } => {
                if let Some((cname, const_expr)) =
                    self.resolve_const_pattern_variant(path, args, scrut_ty)
                {
                    let mut active = HashSet::new();
                    active.insert(cname.to_string());
                    let cv = self.lower_expr_with_consts(
                        const_expr,
                        None,
                        &HashMap::new(),
                        &HashMap::new(),
                        &mut active,
                    );
                    return Some((VirExpr::eq(scrut.clone(), cv), Vec::new()));
                }
                let tag = if path.len() == 1 {
                    let vname = &path[0];
                    match scrut_ty.map(|t| t.base_ty()) {
                        Some(Ty::Enum(en)) => format!("{en}::{vname}"),
                        Some(Ty::Option(_)) if vname == "Some" || vname == "None" => vname.clone(),
                        Some(Ty::Result(_, _)) if vname == "Ok" || vname == "Err" => vname.clone(),
                        _ if matches!(vname.as_str(), "Some" | "None" | "Ok" | "Err") => {
                            vname.clone()
                        }
                        _ => return None,
                    }
                } else {
                    path.join("::")
                };
                let mut cond = VirExpr::is_variant(scrut.clone(), tag.clone());
                let mut bindings = Vec::new();
                for (idx, arg_pat) in args.iter().enumerate() {
                    let proj = VirExpr::ctor_arg(scrut.clone(), tag.clone(), idx);
                    let arg_ty = match (scrut_ty.map(|t| t.base_ty()), path.last().map(|s| s.as_str()), idx) {
                        (Some(Ty::Option(inner)), Some("Some"), 0) => Some(inner.as_ref()),
                        (Some(Ty::Result(ok, _)), Some("Ok"), 0) => Some(ok.as_ref()),
                        (Some(Ty::Result(_, err)), Some("Err"), 0) => Some(err.as_ref()),
                        _ => None,
                    };
                    let (sub_cond, sub_binds) = self.lower_pattern_match(
                        &proj,
                        arg_ty,
                        arg_pat,
                        self_replacement,
                        env,
                        var_types,
                    )?;
                    if sub_cond != VirExpr::Bool(true) {
                        cond = VirExpr::and(cond, sub_cond);
                    }
                    bindings.extend(sub_binds);
                }
                Some((cond, bindings))
            }
            Pattern::Tuple(_) => None,
        }
    }
}
