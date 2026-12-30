use std::collections::{HashMap, HashSet};

use demantoid_ast::*;

use crate::{Checker, FnCtx, FnSig, Origin, StructInfo, Ty, VarInfo};

impl Checker {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn check_call_expr(
        &mut self,
        callee: &Expr,
        type_args: &[TypeArg],
        args: &[Arg],
        block: &Option<Block>,
        span: Span,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> (Ty, Origin) {
        if let Some(res) = self.try_check_factory_call(callee, args, span, env, ctx) {
            return res;
        }
        if let Some(res) =
            self.try_check_testing_call(callee, args, block, span, env, ctx)
        {
            return res;
        }
        if let Some(res) =
            self.try_check_ffi_indirect_call(callee, type_args, args, block, span, env, ctx)
        {
            return res;
        }
        if let Some(res) =
            self.try_check_ffi_fn_addr(callee, type_args, args, block, span, env)
        {
            return res;
        }
        if let Some(res) =
            self.try_check_mem_offset_of(callee, type_args, args, block, span, env)
        {
            return res;
        }
        // MVS Rule 3: Exclusive mutability — check no two `mut` args alias the same root
        // (variable or `@field`), no root is both `mut` and borrowed/taken in the same call,
        // and no method receiver aliases a `mut`/`take` argument.
        let mut mut_roots: HashMap<String, Span> = HashMap::new();
        let mut borrow_roots: HashMap<String, Span> = HashMap::new();
        let mut take_roots: HashMap<String, Span> = HashMap::new();

        if let ExprKind::FieldAccess { base, .. } = &callee.kind {
            if let Some(root) = Self::extract_root_key(base) {
                let is_value_receiver =
                    root.starts_with('@') || env.contains_key(&root);
                if is_value_receiver {
                    borrow_roots.insert(root, base.span);
                }
            }
        }

        for arg in args {
            match &arg.value.kind {
                ExprKind::Unary {
                    op: UnaryOp::Mut,
                    expr: inner,
                } => {
                    if let Some(root) = Self::extract_root_key(inner) {
                        if mut_roots.contains_key(&root) {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "cannot pass `mut {root}` more than once in the same call (mutable aliasing violates MVS exclusive mutability)"
                                    ),
                                    arg.span,
                                )
                                .with_code("M0004")
                                .with_label(format!("second mutable access to `{root}` in this call"))
                                .with_help("MVS requires exclusive mutable access: copy/clone one value or split into two separate calls"),
                            );
                        } else if borrow_roots.contains_key(&root) {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "cannot pass `mut {root}` while `{root}` is also borrowed in the same call (MVS rule)"
                                    ),
                                    arg.span,
                                )
                                .with_code("M0004")
                                .with_label(format!("mutable access conflicts with read of `{root}`"))
                                .with_help(format!("read/clone the value from `{root}` into a local variable before this call")),
                            );
                        } else if take_roots.contains_key(&root) {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "cannot pass `mut {root}` while `{root}` is also moved via `take` in the same call (MVS rule)"
                                    ),
                                    arg.span,
                                )
                                .with_code("M0004")
                                .with_label(format!("mutable access conflicts with `take {root}`"))
                                .with_help("pass a `.clone` for one of the arguments or split the operation"),
                            );
                        }
                        mut_roots.insert(root, arg.span);
                    }
                }
                ExprKind::Unary {
                    op: UnaryOp::Take,
                    expr: inner,
                } => {
                    if let Some(root) = Self::extract_root_key(inner) {
                        let is_copy = !root.starts_with('@')
                            && env.get(&root).is_some_and(|v| self.is_ty_copy(&v.ty));
                        if !is_copy {
                            if mut_roots.contains_key(&root) {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "cannot move `take {root}` while `{root}` is also passed as `mut` in the same call (MVS rule)"
                                        ),
                                        arg.span,
                                    )
                                    .with_code("M0004")
                                    .with_label(format!("`take {root}` conflicts with `mut {root}`"))
                                    .with_help(format!("clone `{root}` or separate the mutation from the move")),
                                );
                            } else if borrow_roots.contains_key(&root) {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "cannot move `take {root}` while `{root}` is also borrowed in the same call (MVS rule)"
                                        ),
                                        arg.span,
                                    )
                                    .with_code("M0004")
                                    .with_label(format!("`take {root}` conflicts with borrow of `{root}`"))
                                    .with_help(format!("copy/extract what you need from `{root}` into a local variable before moving it")),
                                );
                            }
                            take_roots.insert(root, arg.span);
                        }
                    }
                }
                _ => {
                    if let Some(root) = Self::extract_root_key(&arg.value) {
                        if mut_roots.contains_key(&root) {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "cannot borrow `{root}` while it is also passed as `mut {root}` in the same call (MVS rule)"
                                    ),
                                    arg.span,
                                )
                                .with_code("M0004")
                                .with_label(format!("read of `{root}` conflicts with `mut {root}`"))
                                .with_help(format!("bind `{root}` (or a copy of it) to a temporary before the call")),
                            );
                        } else if take_roots.contains_key(&root) {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "cannot borrow `{root}` while it is also moved via `take {root}` in the same call (MVS rule)"
                                    ),
                                    arg.span,
                                )
                                .with_code("M0004")
                                .with_label(format!("read of `{root}` conflicts with `take {root}`"))
                                .with_help(format!("extract values from `{root}` before moving it with `take {root}`")),
                            );
                        }
                        borrow_roots.insert(root, arg.span);
                    }
                }
            }
        }

        let mut call_generics: Option<Vec<GenericParam>> = None;
        let (callee_ty, callee_origin, mut call_sig) = match &callee.kind {
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav,
            } => {
                if let ExprKind::Ident(bname) = &base.kind {
                    if !env.contains_key(bname) {
                        if let Some(mname) = self.import_aliases.get(bname) {
                            call_generics = self
                                .module_fn_generics
                                .get(&(mname.clone(), field.clone()))
                                .cloned();
                        } else {
                            call_generics = self
                                .method_generics
                                .get(&(bname.clone(), field.clone()))
                                .cloned();
                        }
                    }
                }
                self.check_field_access(base, field, *safe_nav, callee.span, env, ctx)
            }
            _ => {
                let (t, o) = self.check_expr(callee, env, ctx);
                (t, o, None)
            }
        };
        if call_sig.is_none() {
            if let ExprKind::Ident(name) = &callee.kind {
                if !env.contains_key(name) {
                    let method_sig = ctx
                        .self_struct
                        .as_ref()
                        .and_then(|s| self.methods.get(&(s.clone(), name.clone())).cloned());
                    let fn_sig = self.functions.get(name).cloned();
                    call_sig = match (method_sig, fn_sig) {
                        (Some(ms), Some(fs)) => {
                            if args.len() > ms.params.len() && args.len() <= fs.params.len() {
                                call_generics = self.fn_generics.get(name).cloned();
                                Some(fs)
                            } else {
                                if let Some(s) = &ctx.self_struct {
                                    call_generics = self
                                        .method_generics
                                        .get(&(s.clone(), name.clone()))
                                        .cloned();
                                }
                                Some(ms)
                            }
                        }
                        (Some(ms), None) => {
                            if let Some(s) = &ctx.self_struct {
                                call_generics = self
                                    .method_generics
                                    .get(&(s.clone(), name.clone()))
                                    .cloned();
                            }
                            Some(ms)
                        }
                        (None, Some(fs)) => {
                            call_generics = self.fn_generics.get(name).cloned();
                            Some(fs)
                        }
                        (None, None) => None,
                    };
                }
            }
        }
        if call_generics.is_none() {
            if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                if let Some(sname) = match &base.kind {
                    ExprKind::Ident(v) => env.get(v).and_then(|vi| match vi.ty.base_ty() {
                        Ty::Struct { name, .. } => Some(name.clone()),
                        _ => None,
                    }),
                    _ => None,
                } {
                    call_generics = self.method_generics.get(&(sname, field.clone())).cloned();
                }
            }
        }

        if call_sig.is_none() {
            if let Ty::Fn { params, ret } = callee_ty.base_ty().clone() {
                let n = params.len();
                call_sig = Some(FnSig {
                    name: "<fn>".to_string(),
                    params: params
                        .into_iter()
                        .enumerate()
                        .map(|(idx, t)| (ParamMode::Borrow, format!("arg{idx}"), t))
                        .collect(),
                    param_defaults: vec![None; n],
                    ffi_param_ownership: vec![None; n],
                    ret: *ret,
                    is_verified: false,
                    is_total: false,
                    is_view: false,
                    is_async: false,
                    is_trusted: false,
                    requires_caller_trusted: false,
                    is_extern: false,
                    is_safe_extern: false,
                    extern_sandbox: ExternSandbox::None,
                    is_delegate_stub: false,
                });
            }
        }

        if let Some(ref sig) = call_sig {
            self.check_trusted_call_requirement(sig, span, ctx);
        }

        // Resolve expected struct field types for `Struct.new(field: |x| ...)` / `Struct(field: |x| ...)`
        let ctor_struct_info: Option<StructInfo> = match &callee.kind {
            ExprKind::Ident(name) => self.structs.get(name).cloned(),
            ExprKind::FieldAccess { base, field, .. } if field == "new" => {
                Self::extract_type_expr_ident(base)
                    .and_then(|n| self.structs.get(n).cloned())
            }
            _ => None,
        };

        let is_scoped_iter_call = matches!(
            &callee.kind,
            ExprKind::FieldAccess { field, .. }
                if matches!(
                    field.as_str(),
                    "map"
                        | "filter"
                        | "select"
                        | "reject"
                        | "each"
                        | "each_with_index"
                        | "find"
                        | "any?"
                        | "all?"
                        | "none?"
                        | "count"
                        | "reduce"
                        | "fold"
                        | "flat_map"
                        | "sort_by"
                        | "min_by"
                        | "max_by"
                        | "take_while"
                        | "drop_while"
                        | "partition"
                        | "group_by"
                        | "times"
                )
        );

        let mut arg_origin = callee_origin;
        let mut arg_tys = Vec::with_capacity(args.len() + usize::from(block.is_some()));
        for (arg_idx, arg) in args.iter().enumerate() {
            let expected_arg_ty: Option<Ty> = if let Some(ref aname) = arg.name {
                ctor_struct_info
                    .as_ref()
                    .and_then(|st| st.field_map.get(aname).cloned())
                    .or_else(|| {
                        call_sig.as_ref().and_then(|sig| {
                            sig.params
                                .iter()
                                .find(|(_, pn, _)| pn == aname)
                                .map(|(_, _, t)| t.clone())
                        })
                    })
            } else {
                call_sig
                    .as_ref()
                    .and_then(|sig| sig.params.get(arg_idx).map(|(_, _, t)| t.clone()))
            };
            let (t, o) = if is_scoped_iter_call {
                if let ExprKind::Lambda {
                    params,
                    param_types,
                    ret_ty,
                    body,
                    block_body,
                } = &arg.value.kind
                {
                    self.check_lambda_scoped(
                        params,
                        param_types,
                        ret_ty.as_ref(),
                        body,
                        block_body.as_deref(),
                        expected_arg_ty.as_ref(),
                        env,
                        ctx,
                    )
                } else {
                    self.check_expr_with_expected(&arg.value, expected_arg_ty.as_ref(), env, ctx)
                }
            } else {
                self.check_expr_with_expected(&arg.value, expected_arg_ty.as_ref(), env, ctx)
            };
            arg_tys.push(t);
            if o == Origin::LocalOwned {
                arg_origin = Origin::LocalOwned;
            } else if o == Origin::Param && arg_origin == Origin::StaticLit {
                arg_origin = Origin::Param;
            }
        }

        // First-use element/entry type inference for empty `[]` / `{}` on `.push!(v)` / `.set!(k, v)`
        if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
            if let ExprKind::Ident(vname) = &base.kind {
                if field == "push!" && !arg_tys.is_empty() && !matches!(arg_tys[0], Ty::Unknown) {
                    if let Some(info) = env.get_mut(vname) {
                        if matches!(&info.ty, Ty::Array(elem) if matches!(elem.as_ref(), Ty::Unknown)) {
                            info.ty = Ty::Array(Box::new(arg_tys[0].clone()));
                        }
                    }
                } else if field == "set!"
                    && arg_tys.len() >= 2
                    && !matches!(arg_tys[0], Ty::Unknown)
                    && !matches!(arg_tys[1], Ty::Unknown)
                {
                    if let Some(info) = env.get_mut(vname) {
                        if matches!(&info.ty, Ty::Map(k, v) if matches!(k.as_ref(), Ty::Unknown) && matches!(v.as_ref(), Ty::Unknown)) {
                            info.ty = Ty::Map(
                                Box::new(arg_tys[0].clone()),
                                Box::new(arg_tys[1].clone()),
                            );
                        }
                    }
                }
            }
        }

        // Check `no_alloc` on enum variant constructors containing `indirect` / `Box[T]` fields.
        if self.no_alloc {
            if let ExprKind::Path { base, member } = &callee.kind {
                if let ExprKind::Ident(ename) = &base.kind {
                    if let Some(ftys) = self.enum_variants.get(&(ename.clone(), member.clone())).cloned() {
                        for (i, fty) in ftys.iter().enumerate() {
                            let is_boxed_alloc = match fty.base_ty() {
                                Ty::Box(_) => true,
                                Ty::Option(inner) if matches!(inner.base_ty(), Ty::Box(_)) => args
                                    .get(i)
                                    .is_some_and(|a| !Self::is_nil_expr(&a.value)),
                                _ => false,
                            };
                            if is_boxed_alloc {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "`{ename}::{member}` allocates an `indirect`/`Box` payload on the heap, which is forbidden in a `no_alloc` module"
                                        ),
                                        span,
                                    )
                                    .with_code("N0001")
                                    .with_label("heap allocation via `indirect`/`Box` forbidden in `no_alloc`")
                                    .with_help("use stack/fixed-capacity types (`FixedArray[T, N]`) or remove `no_alloc`"),
                                );
                                break;
                            }
                        }
                    }
                }
            }
        }

        // Enforce MVS linear ownership for custom-`Drop` structs placed into struct
        // literals (`Holder.new(a: a)`) or `Some`/`Ok`/`Err`:
        // moving a local marks it moved (so subsequent use is a compile error), while
        // moving out of a borrowed parameter or `@field` is rejected outright!
        let is_builtin_wrapper_ctor = match &callee.kind {
            ExprKind::Ident(n) => matches!(n.as_str(), "Some" | "Ok" | "Err"),
            ExprKind::Path { base, member } => matches!(
                (&base.kind, member.as_str()),
                (ExprKind::Ident(b), "Some") if b == "Option"
            ) || matches!(
                (&base.kind, member.as_str()),
                (ExprKind::Ident(b), "Ok" | "Err") if b == "Result"
            ),
            ExprKind::FieldAccess { base, field, .. } if field == "new" => {
                matches!(Self::extract_root_ident(base), Some("Shared"))
                    || (matches!(Self::extract_root_ident(base), Some("Box"))
                        && !self.structs.contains_key("Box"))
            }
            _ => false,
        };
        let is_struct_ctor_call = ctor_struct_info.is_some()
            && (call_sig.is_none() || args.iter().any(|a| a.name.is_some()));
        if is_struct_ctor_call || is_builtin_wrapper_ctor {
            for (arg, arg_ty) in args.iter().zip(arg_tys.iter()) {
                if !matches!(
                    arg.value.kind,
                    ExprKind::Unary {
                        op: UnaryOp::Take,
                        ..
                    }
                ) && self.contains_custom_drop(arg_ty)
                {
                    if let ExprKind::Ident(vname) = &arg.value.kind {
                        if let Some(info) = env.get_mut(vname) {
                            if info.origin == Origin::Param {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "cannot move non-Copy `Drop` value `{vname}` out of borrowed parameter"
                                        ),
                                        arg.span,
                                    )
                                    .with_code("M0006")
                                    .with_label(format!("`{vname}` is a borrowed parameter"))
                                    .with_help(format!("declare the parameter as `take {vname}: ...` to transfer ownership")),
                                );
                            } else {
                                info.moved = true;
                                info.moved_span = Some(arg.span);
                            }
                        }
                    } else if matches!(arg.value.kind, ExprKind::FieldRef(_)) {
                        self.errors.push(
                            Diagnostic::new(
                                "cannot move non-Copy `Drop` value out of struct field",
                                arg.span,
                            )
                            .with_code("M0006")
                            .with_label("cannot move owned `Drop` resource out of `@field`")
                            .with_help("borrow the field instead, or replace it with a sentinel/Option via `.take!`"),
                        );
                    }
                }
            }
        }

        // Trailing `do ... end` block passed as the final `Fn(...)` parameter
        // (e.g. RSpec `describe("math") do ... end`, `before_each do ... end`, `router.get("/hi") do |req| ... end`).
        let mut block_used_as_fn_arg = false;
        let mut synthetic_args_owned: Option<Vec<Arg>> = None;
        if let (Some(blk), Some(sig)) = (block.as_ref(), call_sig.as_ref()) {
            if args.len() < sig.params.len() {
                if let Some((_, _, last_pty)) = sig.params.get(args.len()) {
                    if matches!(last_pty.base_ty(), Ty::Fn { .. }) {
                        let ptypes = vec![None; blk.params.len()];
                        let dummy = Expr {
                            kind: ExprKind::Nil,
                            span: blk.span,
                        };
                        let (bt, _) = self.check_lambda(
                            &blk.params,
                            &ptypes,
                            None,
                            &dummy,
                            Some(&blk.body),
                            Some(last_pty),
                            env,
                            ctx,
                        );
                        arg_tys.push(bt);
                        let mut all_args = args.to_vec();
                        all_args.push(Arg {
                            name: None,
                            value: dummy,
                            span: blk.span,
                        });
                        synthetic_args_owned = Some(all_args);
                        block_used_as_fn_arg = true;
                    }
                }
            }
        }
        let eff_args: &[Arg] = synthetic_args_owned.as_deref().unwrap_or(args);
        let first_arg_ty = arg_tys.first().cloned().unwrap_or(Ty::Unknown);

        // MVS immutability check: reject passing an immutable parameter (or a `String`
        // field of one, e.g. `mut h.name` or implicit `h.name`) to a `mut` argument.
        {
            let mut m_pos = 0usize;
            let mut m_used = vec![false; call_sig.as_ref().map_or(0, |s| s.params.len())];
            for (arg, arg_ty) in eff_args.iter().zip(arg_tys.iter()) {
                let is_explicit_mut = matches!(
                    arg.value.kind,
                    ExprKind::Unary {
                        op: UnaryOp::Mut,
                        ..
                    }
                );
                let is_sig_mut = if let Some(sig) = &call_sig {
                    let pidx = if let Some(ref aname) = arg.name {
                        sig.params.iter().position(|(_, p, _)| p == aname)
                    } else {
                        while m_pos < sig.params.len() && m_used[m_pos] {
                            m_pos += 1;
                        }
                        if m_pos < sig.params.len() {
                            let i = m_pos;
                            m_pos += 1;
                            Some(i)
                        } else {
                            None
                        }
                    };
                    if let Some(i) = pidx {
                        m_used[i] = true;
                        sig.params[i].0 == ParamMode::Mut
                    } else {
                        false
                    }
                } else {
                    false
                };
                if is_explicit_mut || is_sig_mut {
                    let inner_expr = match &arg.value.kind {
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            expr,
                        } => expr.as_ref(),
                        _ => &arg.value,
                    };
                    if let Some(root) = Self::extract_root_key(inner_expr) {
                        if !root.starts_with('@') {
                            if let Some(info) = env.get(&root) {
                                if matches!(info.ty.base_ty(), Ty::Shared(_))
                                    && !matches!(inner_expr.kind, ExprKind::Ident(_))
                                {
                                    self.errors.push(
                                        Diagnostic::new(
                                            format!(
                                                "cannot pass field/element of immutable `Shared` binding `{root}` as `mut` (acyclic ARC is strictly read-only)"
                                            ),
                                            arg.span,
                                        )
                                        .with_code("M0002")
                                        .with_label(format!("`{root}` is an immutable `Shared[T]`"))
                                        .with_help("extract an owned copy via `.get`, or use `Locked[T]` (`std.sync.mutex`) for shared mutable state"),
                                    );
                                } else if info.is_immutable_param
                                    && (matches!(info.ty.base_ty(), Ty::String)
                                        || matches!(arg_ty.base_ty(), Ty::String))
                                {
                                    self.errors.push(
                                        Diagnostic::new(
                                            format!(
                                                "cannot pass immutable parameter `{root}` as `mut` (MVS rule: declare parameter as `mut {root}`)"
                                            ),
                                            arg.span,
                                        )
                                        .with_code("M0003")
                                        .with_label(format!("`{root}` is immutable"))
                                        .with_help(format!("change the parameter declaration to `mut {root}`")),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut generic_subst: HashMap<String, Ty> = HashMap::new();
        if let Some(sig) = &call_sig {
            // Enforce MVS Rule 3 aliasing & move-marking even when the caller omits
            // explicit `mut`/`take` keywords at the call site.
            let mut sig_mut_roots: HashMap<String, Span> = HashMap::new();
            let mut sig_borrow_roots: HashMap<String, Span> = HashMap::new();
            let mut sig_pos = 0usize;
            let mut sig_used = vec![false; sig.params.len()];
            for arg in eff_args {
                let pidx = if let Some(ref aname) = arg.name {
                    sig.params.iter().position(|(_, p, _)| p == aname)
                } else {
                    while sig_pos < sig.params.len() && sig_used[sig_pos] {
                        sig_pos += 1;
                    }
                    if sig_pos < sig.params.len() {
                        let i = sig_pos;
                        sig_pos += 1;
                        Some(i)
                    } else {
                        None
                    }
                };
                if let Some(i) = pidx {
                    sig_used[i] = true;
                    let pmode = sig.params[i].0;
                    let already_explicit = matches!(
                        arg.value.kind,
                        ExprKind::Unary {
                            op: UnaryOp::Mut | UnaryOp::Take,
                            ..
                        }
                    );
                    if !already_explicit {
                        if let Some(root) = Self::extract_root_key(&arg.value) {
                            match pmode {
                                ParamMode::Mut => {
                                    if sig_mut_roots.contains_key(&root)
                                        || mut_roots.contains_key(&root)
                                    {
                                        self.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "cannot pass `{root}` to multiple `mut` parameters in the same call (MVS exclusive mutability)"
                                                ),
                                                arg.span,
                                            )
                                            .with_code("M0004")
                                            .with_label(format!("`{root}` is already passed as `mut`"))
                                            .with_help("pass a `.clone` or split into separate calls"),
                                        );
                                    } else if sig_borrow_roots.contains_key(&root) {
                                        self.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "cannot pass `{root}` as `mut` while `{root}` is also borrowed in the same call (MVS rule)"
                                                ),
                                                arg.span,
                                            )
                                            .with_code("M0004")
                                            .with_label(format!("`mut` conflicts with borrow of `{root}`"))
                                            .with_help(format!("copy the borrowed value from `{root}` into a local before this call")),
                                        );
                                    }
                                    sig_mut_roots.insert(root, arg.span);
                                }
                                ParamMode::Take => {
                                    if !root.starts_with('@') {
                                        let is_ffi_consumes = matches!(
                                            sig.ffi_param_ownership.get(i),
                                            Some(Some(FfiParamOwnership::Consumes { .. }))
                                        );
                                        let should_move = is_ffi_consumes
                                            || env
                                                .get(&root)
                                                .is_some_and(|info| !self.is_ty_copy(&info.ty));
                                        if should_move {
                                            if let Some(info) = env.get_mut(&root) {
                                                info.moved = true;
                                                info.moved_span = Some(arg.span);
                                            }
                                        }
                                    }
                                }
                                _ => {
                                    if sig_mut_roots.contains_key(&root) {
                                        self.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "cannot borrow `{root}` while it is also passed to a `mut` parameter in the same call (MVS rule)"
                                                ),
                                                arg.span,
                                            )
                                            .with_code("M0004")
                                            .with_label(format!("borrow conflicts with `mut {root}`"))
                                            .with_help(format!("extract a local copy from `{root}` before calling this function")),
                                        );
                                    }
                                    sig_borrow_roots.insert(root, arg.span);
                                }
                            }
                        }
                    } else if pmode == ParamMode::Mut {
                        if let ExprKind::Unary { expr: inner, .. } = &arg.value.kind {
                            if let Some(root) = Self::extract_root_key(inner) {
                                sig_mut_roots.insert(root, arg.span);
                            }
                        }
                    }
                }
            }

            if let Some(generics) = &call_generics {
                let type_param_names: Vec<String> = generics
                    .iter()
                    .filter_map(|g| match g {
                        GenericParam::Type { name, .. } => Some(name.clone()),
                        GenericParam::Const { .. } => None,
                    })
                    .collect();
                let explicit_tys: Vec<Ty> = type_args
                    .iter()
                    .filter_map(|a| match a {
                        TypeArg::Type(t) => Some(self.resolve_type(t)),
                        TypeArg::ConstExpr(_) => None,
                    })
                    .collect();
                for (tp_name, ety) in type_param_names.iter().zip(explicit_tys.iter()) {
                    generic_subst.insert(tp_name.clone(), ety.clone());
                }
                self.infer_generic_subst(sig, eff_args, &arg_tys, &mut generic_subst, span);
                self.check_generic_bounds(generics, &generic_subst, &sig.name, span);
            }

            // Struct literal constructor `MyStruct.new(field1: v1, ...)` coexists with
            // user-defined `def new(...)` convenience methods (e.g. `Deque[T].new(buf: ...)`).
            let is_struct_field_ctor = match &callee.kind {
                ExprKind::FieldAccess { base, field, .. } if field == "new" => {
                    let sname = Self::extract_type_expr_ident(base);
                    sname.and_then(|n| self.structs.get(n)).is_some_and(|st| {
                        !eff_args.is_empty()
                            && eff_args.iter().all(|a| {
                                a.name
                                    .as_deref()
                                    .is_some_and(|fnm| st.field_map.contains_key(fnm))
                            })
                    })
                }
                _ => false,
            };
            if is_struct_field_ctor {
                if let Some(st) = &ctor_struct_info {
                    self.check_struct_ctor_args(st, eff_args, &arg_tys, span);
                }
            } else if generic_subst.is_empty() {
                self.check_call_args(sig, eff_args, &arg_tys, span);
            } else {
                let mut inst_sig = sig.clone();
                for (_, _, pty) in &mut inst_sig.params {
                    *pty = pty.subst(&generic_subst);
                }
                inst_sig.ret = inst_sig.ret.subst(&generic_subst);
                self.check_call_args(&inst_sig, eff_args, &arg_tys, span);
            }
        } else if let Some(st) = &ctor_struct_info {
            if !type_args.is_empty() {
                if let Some(generics) = self.struct_generics.get(&st.name).cloned() {
                    let mut subst = HashMap::new();
                    let type_param_names: Vec<String> = generics
                        .iter()
                        .filter_map(|g| match g {
                            GenericParam::Type { name, .. } => Some(name.clone()),
                            GenericParam::Const { .. } => None,
                        })
                        .collect();
                    let explicit_tys: Vec<Ty> = type_args
                        .iter()
                        .filter_map(|a| match a {
                            TypeArg::Type(t) => Some(self.resolve_type(t)),
                            TypeArg::ConstExpr(_) => None,
                        })
                        .collect();
                    for (tp_name, ety) in type_param_names.iter().zip(explicit_tys.iter()) {
                        subst.insert(tp_name.clone(), ety.clone());
                    }
                    self.check_generic_bounds(&generics, &subst, &st.name, span);
                }
            }
            if !eff_args.is_empty() && eff_args.iter().any(|a| a.name.is_some()) {
                self.check_struct_ctor_args(st, eff_args, &arg_tys, span);
            }
        }

        let mut locked_block_ret_ty: Option<Ty> = None;
        let mut task_scope_handled = false;
        if !block_used_as_fn_arg {
            if let Some(blk) = block {
                if matches!(&callee.kind, ExprKind::Ident(n) if n == "task_scope" || n == "io_scope") {
                    self.check_task_scope_block(blk, env, ctx);
                    task_scope_handled = true;
                }
            }
        }
        if !block_used_as_fn_arg && !task_scope_handled {
            if let Some(blk) = block {
                // `Locked[T].lock! do |mut e| ... end`: bind `e` to `T` and infer return type from block body.
                let locked_inner_ty: Option<Ty> = if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "lock!" {
                        let (rty, _) = self.check_expr(base, env, ctx);
                        if let Ty::Struct { name, .. } = rty.base_ty() {
                            if name == "Locked" || name.starts_with("Locked[") {
                                let inner = self
                                    .structs
                                    .get(name)
                                    .and_then(|st| st.field_map.get("slot"))
                                    .and_then(|slot_ty| match slot_ty.base_ty() {
                                        Ty::Array(elem) if !matches!(elem.base_ty(), Ty::TypeParam(_)) => {
                                            Some((**elem).clone())
                                        }
                                        _ => None,
                                    })
                                    .unwrap_or(Ty::Unknown);
                                Some(inner)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(inner_t) = locked_inner_ty {
                    if let Some(outer_span) = ctx.in_locked_block {
                        self.errors.push(
                            Diagnostic::new(
                                "cannot acquire a nested `Locked[T].lock!` while already holding another lock (AB-BA deadlock risk)",
                                span,
                            )
                            .with_code("M0040")
                            .with_label("nested `lock!` acquisition here")
                            .with_secondary_label(outer_span, "outer `Locked[T].lock!` is still held here")
                            .with_help(
                                "release the outer lock before acquiring the second lock, or combine both fields into a single `Locked[State]`",
                            ),
                        );
                    }
                    let lock_ctx = FnCtx {
                        in_locked_block: Some(span),
                        ..ctx.clone()
                    };
                    let mut inner = env.clone();
                    for p in &blk.params {
                        inner.insert(p.clone(), VarInfo::new(inner_t.clone(), Origin::LocalOwned));
                    }
                    let mut blk_ret = Ty::Unit;
                    let len = blk.body.len();
                    for (idx, s) in blk.body.iter().enumerate() {
                        if idx + 1 == len {
                            if let StmtKind::Expr(e) = &s.kind {
                                let (t, _) = self.check_expr(e, &mut inner, &lock_ctx);
                                blk_ret = t;
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut inner, &lock_ctx, false);
                    }
                    Self::propagate_moves(env, &inner);
                    Self::propagate_unnarrowings(env, &inner);
                    locked_block_ret_ty = Some(blk_ret);
                } else {
                    // Check `pool.each_mut do |h, mut node| ... end` and `pool.with_pair!(a, b) do |mut na, mut nb| ... end`
                    let pool_blk_info: Option<(String, Ty)> =
                        if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                            if matches!(field.as_str(), "each_mut" | "with_pair!") {
                                let (rty, _) = self.check_expr(base, env, ctx);
                                if let Ty::Pool(elem) = rty.base_ty() {
                                    Some((field.clone(), (**elem).clone()))
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                    let mut inner = env.clone();
                    if let Some((ref method_name, ref elem_ty)) = pool_blk_info {
                        if method_name == "each_mut" {
                            if let Some(p0) = blk.params.first() {
                                inner.insert(
                                    p0.clone(),
                                    VarInfo::new(Ty::Handle(Box::new(elem_ty.clone())), Origin::StaticLit),
                                );
                            }
                            if let Some(p1) = blk.params.get(1) {
                                inner.insert(p1.clone(), VarInfo::new(elem_ty.clone(), Origin::LocalOwned));
                            }
                        } else {
                            for p in &blk.params {
                                inner.insert(p.clone(), VarInfo::new(elem_ty.clone(), Origin::LocalOwned));
                            }
                        }
                    } else {
                        for p in &blk.params {
                            inner.insert(p.clone(), VarInfo::new(Ty::Unknown, Origin::Param));
                        }
                    }
                    let blk_ctx = FnCtx {
                        in_loop: pool_blk_info.as_ref().is_none_or(|(m, _)| m == "each_mut"),
                        ..ctx.clone()
                    };
                    for s in &blk.body {
                        self.check_stmt(s, &mut inner, &blk_ctx, false);
                    }
                    if blk_ctx.in_loop {
                        self.check_loop_moved_outer_vars(env, &inner, &blk.body);
                    }
                    Self::propagate_moves(env, &inner);
                    Self::propagate_unnarrowings(env, &inner);
                }
            }
        }

        let ret_ty = if let Some(lret) = locked_block_ret_ty {
            lret
        } else {
            match &callee.kind {
            ExprKind::Ident(name) => {
                if let Some(sig) = &call_sig {
                    let base_ret = if generic_subst.is_empty() {
                        sig.ret.clone()
                    } else {
                        sig.ret.subst(&generic_subst)
                    };
                    if sig.is_async {
                        Ty::Task(Box::new(base_ret))
                    } else {
                        base_ret
                    }
                } else if let Some(st) = self.structs.get(name) {
                    Ty::Struct {
                        name: st.name.clone(),
                        is_view: st.is_view,
                    }
                } else if matches!(
                    name.as_str(),
                    "puts" | "print" | "eputs" | "eprint" | "assert"
                ) {
                    if name == "assert"
                        && matches!(first_arg_ty.base_ty(), Ty::SimdVec(_, _))
                    {
                        let got_s = first_arg_ty.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!("`assert` condition must be `Bool`, found `{got_s}`"),
                                args.first().map(|a| a.span).unwrap_or(span),
                            )
                            .with_code("T0001")
                            .with_label(format!("expected `Bool`, found `{got_s}`"))
                            .with_help("reduce SIMD comparison masks to `Bool` with `.all?` or `.any?`"),
                        );
                    }
                    Ty::Unit
                } else if name == "Ok" {
                    Ty::Result(Box::new(first_arg_ty), Box::new(Ty::Unknown))
                } else if name == "Err" {
                    Ty::Result(Box::new(Ty::Unknown), Box::new(first_arg_ty))
                } else if name == "Some" {
                    Ty::Option(Box::new(first_arg_ty))
                } else {
                    Ty::Unknown
                }
            }
            ExprKind::Path { base, member }
                if matches!(
                    (&base.kind, member.as_str()),
                    (ExprKind::Ident(b), "Some") if b == "Option"
                ) =>
            {
                Ty::Option(Box::new(first_arg_ty))
            }
            ExprKind::Path { base, member }
                if matches!(
                    (&base.kind, member.as_str()),
                    (ExprKind::Ident(b), "Ok") if b == "Result"
                ) =>
            {
                Ty::Result(Box::new(first_arg_ty), Box::new(Ty::Unknown))
            }
            ExprKind::Path { base, member }
                if matches!(
                    (&base.kind, member.as_str()),
                    (ExprKind::Ident(b), "Err") if b == "Result"
                ) =>
            {
                Ty::Result(Box::new(Ty::Unknown), Box::new(first_arg_ty))
            }
            ExprKind::FieldAccess { base, field, .. }
                if matches!(field.as_str(), "new" | "with_capacity" | "filled") =>
            {
                if field == "new" && matches!(Self::extract_root_ident(base), Some("Shared")) {
                    if first_arg_ty.contains_view() {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "`Shared.new` cannot store borrowed view type `{}` on the heap",
                                    first_arg_ty.display_name()
                                ),
                                span,
                            )
                            .with_code("M0005")
                            .with_label("view type cannot escape into `Shared[T]`")
                            .with_help("convert views to owned values (e.g., `.to_string`) before wrapping in `Shared.new`"),
                        );
                    }
                    let explicit = self.resolve_constructor_type(base, field);
                    if let Some(Ty::Shared(inner)) = explicit {
                        if !matches!(inner.as_ref(), Ty::Unknown) {
                            Ty::Shared(inner)
                        } else {
                            Ty::Shared(Box::new(first_arg_ty))
                        }
                    } else {
                        Ty::Shared(Box::new(first_arg_ty))
                    }
                } else if field == "new"
                    && matches!(Self::extract_root_ident(base), Some("Box"))
                    && !self.structs.contains_key("Box")
                {
                    if first_arg_ty.contains_view() {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "`Box.new` cannot store borrowed view type `{}` on the heap",
                                    first_arg_ty.display_name()
                                ),
                                span,
                            )
                            .with_code("M0005")
                            .with_label("view type cannot escape into `Box[T]`")
                            .with_help("convert views to owned values (e.g., `.to_string`) before wrapping in `Box.new`"),
                        );
                    }
                    let explicit = self.resolve_constructor_type(base, field);
                    if let Some(Ty::Box(inner)) = explicit {
                        if !matches!(inner.as_ref(), Ty::Unknown) {
                            Ty::Box(inner)
                        } else {
                            Ty::Box(Box::new(first_arg_ty))
                        }
                    } else {
                        Ty::Box(Box::new(first_arg_ty))
                    }
                } else {
                let ctor_ty = if !matches!(callee_ty, Ty::Unknown) {
                    if generic_subst.is_empty() {
                        callee_ty
                    } else {
                        callee_ty.subst(&generic_subst)
                    }
                } else {
                    self.resolve_constructor_type(base, field)
                        .unwrap_or(callee_ty)
                };
                if field == "filled" {
                    if let Ty::Array(elem_ty) = ctor_ty.base_ty() {
                        if args.len() != 2 {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "`Array.filled` expects 2 arguments `(n, val)`, found {}",
                                        args.len()
                                    ),
                                    span,
                                )
                                .with_code("T0005")
                                .with_label(format!("expected 2 arguments, found {}", args.len()))
                                .with_help("call `Array.filled(count, initial_value)`"),
                            );
                            ctor_ty
                        } else {
                            let n_ty = &arg_tys[0];
                            if !matches!(n_ty.base_ty(), Ty::Int64 | Ty::UInt64)
                                && !n_ty.is_unresolved()
                            {
                                let n_s = n_ty.display_name();
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "`Array.filled` length must be `Int64` or `UInt64`, found `{n_s}`"
                                        ),
                                        args[0].span,
                                    )
                                    .with_code("T0001")
                                    .with_label(format!("expected `Int64` or `UInt64`, found `{n_s}`")),
                                );
                            }
                            let val_ty = &arg_tys[1];
                            let effective_elem = if elem_ty.is_unresolved() {
                                val_ty.clone()
                            } else {
                                if !val_ty.can_coerce_to(elem_ty) {
                                    let exp_s = elem_ty.display_name();
                                    let got_s = val_ty.display_name();
                                    self.errors.push(
                                        Diagnostic::new(
                                            format!(
                                                "`Array.filled` value type mismatch: expected `{exp_s}`, found `{got_s}`"
                                            ),
                                            args[1].span,
                                        )
                                        .with_code("T0001")
                                        .with_label(format!("expected `{exp_s}`, found `{got_s}`")),
                                    );
                                }
                                (**elem_ty).clone()
                            };
                            if !effective_elem.is_unresolved()
                                && self.is_droppable_ty(&effective_elem)
                            {
                                let elem_s = effective_elem.display_name();
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "`Array.filled` requires a copyable (non-droppable) element type, found `{elem_s}`"
                                        ),
                                        args[1].span,
                                    )
                                    .with_code("M0006")
                                    .with_label(format!("`{elem_s}` is not Copy"))
                                    .with_help("populate non-Copy elements in a loop with `.push!` instead of `Array.filled`"),
                                );
                            }
                            if elem_ty.is_unresolved() && !effective_elem.is_unresolved() {
                                Ty::Array(Box::new(effective_elem))
                            } else {
                                ctor_ty
                            }
                        }
                    } else {
                        ctor_ty
                    }
                } else {
                    ctor_ty
                }
                }
            }
            ExprKind::FieldAccess { field, .. } if field == "extend_bytes!" => {
                if args.len() != 1 {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "`Array[UInt8].extend_bytes!` expects 1 argument, found {}",
                                args.len()
                            ),
                            span,
                        )
                        .with_code("T0005")
                        .with_label(format!("expected 1 argument, found {}", args.len()))
                        .with_help("pass a `StrView`, `String`, or `Bytes` slice to `.extend_bytes!(src)`"),
                    );
                } else {
                    let src_ty = &arg_tys[0];
                    if !matches!(src_ty.base_ty(), Ty::Str | Ty::String | Ty::Bytes)
                        && !src_ty.is_unresolved()
                    {
                        let src_s = src_ty.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "`Array[UInt8].extend_bytes!` expects `StrView`, `String`, or `Bytes`, found `{src_s}`"
                                ),
                                args[0].span,
                            )
                            .with_code("T0001")
                            .with_label(format!("expected `StrView`, `String`, or `Bytes`, found `{src_s}`"))
                            .with_help("convert the source to bytes (e.g. `.as_bytes`)"),
                        );
                    }
                }
                Ty::Unit
            }
            ExprKind::FieldAccess { field, .. }
                if matches!(field.as_str(), "reduce" | "inject")
                    && matches!(callee_ty, Ty::Unknown)
                    && !arg_tys.is_empty() =>
            {
                first_arg_ty
            }
            _ => {
                if let Ty::Fn { ret, .. } = callee_ty.base_ty() {
                    if generic_subst.is_empty() {
                        (**ret).clone()
                    } else {
                        ret.subst(&generic_subst)
                    }
                } else if generic_subst.is_empty() {
                    callee_ty
                } else {
                    callee_ty.subst(&generic_subst)
                }
            }
        }
        };

        // Invalidate any live `PoolCursor`s derived from a `Pool` that is mutated by this call!
        for (mroot, mspan) in &mut_roots {
            Self::invalidate_pool_cursors(mroot, *mspan, env);
        }
        for (troot, tspan) in &take_roots {
            Self::invalidate_pool_cursors(troot, *tspan, env);
        }
        if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
            if matches!(
                field.as_str(),
                "insert!" | "remove!" | "take!" | "each_mut" | "with_pair!"
            ) {
                if let Some(proot) = Self::extract_root_key(base) {
                    Self::invalidate_pool_cursors(&proot, span, env);
                }
            }
        }

        let res_origin = if ret_ty.is_copy() && !ret_ty.is_view() {
            Origin::StaticLit
        } else if ret_ty.is_view() || matches!(ret_ty, Ty::Unknown) {
            arg_origin
        } else {
            Origin::LocalOwned
        };
        (ret_ty, res_origin)
    }

    pub(crate) fn check_struct_ctor_args(
        &mut self,
        st: &StructInfo,
        args: &[Arg],
        arg_tys: &[Ty],
        _call_span: Span,
    ) {
        let mut seen = HashSet::new();
        for (arg, arg_ty) in args.iter().zip(arg_tys.iter()) {
            let Some(ref fname) = arg.name else {
                continue;
            };
            if !seen.insert(fname.clone()) {
                self.errors.push(
                    Diagnostic::new(
                        format!("duplicate field `{fname}` in constructor for `{}`", st.name),
                        arg.span,
                    )
                    .with_code("T0011")
                    .with_label(format!("`{fname}` was already provided"))
                    .with_help(format!("remove the duplicate `{fname}:` argument")),
                );
            }
            if let Some(expected) = st.field_map.get(fname) {
                if self.no_alloc {
                    let is_boxed_alloc = match expected.base_ty() {
                        Ty::Box(_) => true,
                        Ty::Option(inner) if matches!(inner.base_ty(), Ty::Box(_)) => {
                            !Self::is_nil_expr(&arg.value)
                        }
                        _ => false,
                    };
                    if is_boxed_alloc {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "initializing `indirect`/`Box` field `{fname}` in `{}` allocates on the heap, which is forbidden in a `no_alloc` module",
                                    st.name
                                ),
                                arg.span,
                            )
                            .with_code("N0001")
                            .with_label("heap allocation via `indirect`/`Box` forbidden in `no_alloc`")
                            .with_help("use stack/fixed-capacity types or remove `no_alloc`"),
                        );
                    }
                }
                if !arg_ty.can_coerce_to(expected) {
                    self.errors.push(Self::type_mismatch_diag(
                        format!(
                            "type mismatch for field `{fname}` in `{}`: expected `{expected:?}`, found `{arg_ty:?}`",
                            st.name
                        ),
                        expected,
                        arg_ty,
                        arg.span,
                    ));
                }
            } else {
                let mut diag = Diagnostic::new(
                    format!("unknown field `{fname}` in constructor for `{}`", st.name),
                    arg.span,
                )
                .with_code("T0003")
                .with_label(format!("no field `{fname}` on `{}`", st.name));
                if let Some(cand) =
                    Self::closest_match(fname, st.field_map.keys().map(String::as_str))
                {
                    diag = diag.with_help(format!("did you mean `{cand}`?"));
                }
                self.errors.push(diag);
            }
        }
    }

    pub(crate) fn check_call_args(&mut self, sig: &FnSig, args: &[Arg], arg_tys: &[Ty], call_span: Span) {
        if sig.is_delegate_stub {
            return;
        }
        let n_params = sig.params.len();
        let mut provided = vec![false; n_params];
        let mut pos_idx = 0usize;

        for (arg, arg_ty) in args.iter().zip(arg_tys.iter()) {
            if let Some(aname) = &arg.name {
                let matched_idx = sig
                    .params
                    .iter()
                    .position(|(_, p, _)| p == aname)
                    .or_else(|| {
                        if aname == "using" {
                            sig.params
                                .iter()
                                .enumerate()
                                .position(|(i, (m, _, _))| *m == ParamMode::Using && !provided[i])
                        } else {
                            None
                        }
                    });
                if let Some(idx) = matched_idx {
                    if provided[idx] {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "duplicate argument `{aname}` in call to `{}`",
                                    sig.name
                                ),
                                arg.span,
                            )
                            .with_code("T0005")
                            .with_label(format!("`{aname}` was already supplied"))
                            .with_help(format!("remove the duplicate `{aname}:` argument")),
                        );
                    }
                    provided[idx] = true;
                    let expected = &sig.params[idx].2;
                    if !arg_ty.can_coerce_to(expected) {
                        self.errors.push(Self::type_mismatch_diag(
                            format!(
                                "type mismatch for argument `{aname}` in call to `{}`: expected `{expected:?}`, found `{arg_ty:?}`",
                                sig.name
                            ),
                            expected,
                            arg_ty,
                            arg.span,
                        ));
                    }
                } else {
                    let mut diag = Diagnostic::new(
                        format!("unknown named argument `{aname}` in call to `{}`", sig.name),
                        arg.span,
                    )
                    .with_code("T0005")
                    .with_label(format!("`{}` has no parameter named `{aname}`", sig.name));
                    if let Some(cand) = Self::closest_match(
                        aname,
                        sig.params.iter().map(|(_, p, _)| p.as_str()),
                    ) {
                        diag = diag.with_help(format!("did you mean `{cand}:`?"));
                    }
                    self.errors.push(diag);
                }
            } else {
                while pos_idx < n_params && provided[pos_idx] {
                    pos_idx += 1;
                }
                if pos_idx < n_params {
                    provided[pos_idx] = true;
                    let expected = &sig.params[pos_idx].2;
                    if !arg_ty.can_coerce_to(expected) {
                        self.errors.push(Self::type_mismatch_diag(
                            format!(
                                "type mismatch for argument `{}` in call to `{}`: expected `{expected:?}`, found `{arg_ty:?}`",
                                sig.params[pos_idx].1, sig.name
                            ),
                            expected,
                            arg_ty,
                            arg.span,
                        ));
                    }
                    pos_idx += 1;
                } else {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "too many arguments in call to `{}`: expected at most {n_params}, got {}",
                                sig.name,
                                args.len()
                            ),
                            arg.span,
                        )
                        .with_code("T0005")
                        .with_label(format!("unexpected extra argument ({} of max {n_params})", args.len()))
                        .with_help(format!("remove the extra argument(s); `{}` accepts at most {n_params}", sig.name)),
                    );
                    break;
                }
            }
        }

        for (i, (mode, pname, _)) in sig.params.iter().enumerate() {
            if !provided[i] {
                let has_default = sig
                    .param_defaults
                    .get(i)
                    .is_some_and(|d| d.is_some());
                let is_optional = *mode == ParamMode::Using || has_default;
                if !is_optional {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "missing required argument `{pname}` in call to `{}`",
                                sig.name
                            ),
                            call_span,
                        )
                        .with_code("T0005")
                        .with_label(format!("missing `{pname}`"))
                        .with_help(format!("pass `{pname}` positionally or as `{pname}: <value>`")),
                    );
                }
            }
        }
    }

    pub(crate) fn check_trusted_call_requirement(&mut self, sig: &FnSig, span: Span, ctx: &FnCtx) {
        if ctx.in_trusted {
            return;
        }
        if sig.is_extern && !sig.is_safe_extern && sig.extern_sandbox == ExternSandbox::None {
            self.errors.push(
                Diagnostic::new(
                    format!(
                        "cannot call `extern_spec` function `{}` outside a `trusted(reason: \"...\")` block or `trusted def`",
                        sig.name
                    ),
                    span,
                )
                .with_code("F0001")
                .with_label("FFI call requires a `trusted` context")
                .with_help(
                    "wrap this call in `trusted(reason: \"...\") do ... end` (or mark pointer-free C functions `safe def`)",
                ),
            );
        } else if sig.requires_caller_trusted {
            self.errors.push(
                Diagnostic::new(
                    format!(
                        "cannot call `trusted def` function `{}` outside a `trusted(reason: \"...\")` block or `trusted` function",
                        sig.name
                    ),
                    span,
                )
                .with_code("F0002")
                .with_label("`trusted def` requires a `trusted` caller")
                .with_help("wrap this call in `trusted(reason: \"...\") do ... end`"),
            );
        }
    }

    fn is_thread_safe_sync_ty(ty: &Ty) -> bool {
        match ty.base_ty() {
            Ty::Struct { name, .. } => {
                let base = name.split('[').next().unwrap_or(name.as_str());
                matches!(
                    base,
                    "AtomicI64"
                        | "AtomicU64"
                        | "AtomicI32"
                        | "AtomicU32"
                        | "AtomicBool"
                        | "AtomicU128"
                        | "Mutex"
                        | "MutexI64"
                        | "RwLock"
                        | "Condvar"
                        | "Barrier"
                        | "OnceFlag"
                        | "Semaphore"
                        | "Locked"
                        | "OnceCell"
                        | "Channel"
                        | "ChannelI64"
                        | "ChannelStr"
                        | "SpscRingI64"
                        | "CancelToken"
                        | "PollSet"
                        | "TimerQueue"
                        | "Pipe"
                        | "TcpListener"
                        | "TcpStream"
                        | "UdpSocket"
                        | "UnixListener"
                        | "UnixStream"
                )
            }
            _ => false,
        }
    }

    fn collect_mutated_idents_in_stmts(stmts: &[Stmt], out: &mut Vec<(String, Span)>) {
        for s in stmts {
            Self::collect_mutated_idents_in_stmt(s, out);
        }
    }

    fn collect_mutated_idents_in_if_cond(cond: &IfCond, out: &mut Vec<(String, Span)>) {
        match cond {
            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                Self::collect_mutated_idents_in_expr(e, out);
            }
        }
    }

    fn collect_read_idents_in_if_cond(cond: &IfCond, out: &mut HashSet<String>) {
        match cond {
            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                Self::collect_read_idents_in_expr(e, out);
            }
        }
    }

    fn collect_mutated_idents_in_stmt(stmt: &Stmt, out: &mut Vec<(String, Span)>) {
        match &stmt.kind {
            StmtKind::Assign { target, value, .. } => {
                match target {
                    AssignTarget::Expr(e) => {
                        if let Some(root) = Self::extract_root_ident(e) {
                            out.push((root.to_string(), e.span));
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        for e in targets {
                            if let Some(root) = Self::extract_root_ident(e) {
                                out.push((root.to_string(), e.span));
                            }
                        }
                    }
                    AssignTarget::Tuple(names) => {
                        for n in names {
                            out.push((n.clone(), stmt.span));
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        for (_, binding) in fields {
                            out.push((binding.clone(), stmt.span));
                        }
                    }
                }
                Self::collect_mutated_idents_in_expr(value, out);
            }
            StmtKind::Expr(e) | StmtKind::Return { value: Some(e), .. } => {
                Self::collect_mutated_idents_in_expr(e, out);
            }
            StmtKind::TypedLet { value, .. } => {
                Self::collect_mutated_idents_in_expr(value, out);
            }
            StmtKind::While { cond, body, .. } => {
                Self::collect_mutated_idents_in_expr(cond, out);
                Self::collect_mutated_idents_in_stmts(body, out);
            }
            StmtKind::For { iter, body, .. } => {
                Self::collect_mutated_idents_in_expr(iter, out);
                Self::collect_mutated_idents_in_stmts(body, out);
            }
            StmtKind::Defer(body) => Self::collect_mutated_idents_in_stmts(body, out),
            _ => {}
        }
    }

    fn collect_mutated_idents_in_expr(expr: &Expr, out: &mut Vec<(String, Span)>) {
        match &expr.kind {
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field.ends_with('!') {
                        if let Some(root) = Self::extract_root_ident(base) {
                            out.push((root.to_string(), expr.span));
                        }
                    }
                    Self::collect_mutated_idents_in_expr(base, out);
                } else {
                    Self::collect_mutated_idents_in_expr(callee, out);
                }
                for a in args {
                    if let ExprKind::Unary {
                        op: UnaryOp::Mut,
                        expr: inner,
                    } = &a.value.kind
                    {
                        if let Some(root) = Self::extract_root_ident(inner) {
                            out.push((root.to_string(), a.span));
                        }
                    }
                    Self::collect_mutated_idents_in_expr(&a.value, out);
                }
                if let Some(blk) = block {
                    Self::collect_mutated_idents_in_stmts(&blk.body, out);
                }
            }
            ExprKind::Binary { left, op, right } => {
                if matches!(op, BinOp::Shl) {
                    if let Some(root) = Self::extract_root_ident(left) {
                        out.push((root.to_string(), expr.span));
                    }
                }
                Self::collect_mutated_idents_in_expr(left, out);
                Self::collect_mutated_idents_in_expr(right, out);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                Self::collect_mutated_idents_in_if_cond(cond, out);
                Self::collect_mutated_idents_in_stmts(then_branch, out);
                for (ec, eb) in elsifs {
                    Self::collect_mutated_idents_in_if_cond(ec, out);
                    Self::collect_mutated_idents_in_stmts(eb, out);
                }
                if let Some(eb) = else_branch {
                    Self::collect_mutated_idents_in_stmts(eb, out);
                }
            }
            ExprKind::Match {
                scrutinee, arms, ..
            } => {
                Self::collect_mutated_idents_in_expr(scrutinee, out);
                for arm in arms {
                    Self::collect_mutated_idents_in_stmts(&arm.body, out);
                }
            }
            ExprKind::TrustedBlock { body: stmts, .. }
            | ExprKind::SaturatingBlock { body: stmts } => {
                Self::collect_mutated_idents_in_stmts(stmts, out);
            }
            ExprKind::Unary { expr: e, .. } | ExprKind::FieldAccess { base: e, .. } => {
                Self::collect_mutated_idents_in_expr(e, out);
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
                for e in es {
                    Self::collect_mutated_idents_in_expr(e, out);
                }
            }
            _ => {}
        }
    }

    fn collect_read_idents_in_stmts(stmts: &[Stmt], out: &mut HashSet<String>) {
        for s in stmts {
            match &s.kind {
                StmtKind::Expr(e) | StmtKind::Return { value: Some(e), .. } => {
                    Self::collect_read_idents_in_expr(e, out);
                }
                StmtKind::TypedLet { value, .. } => Self::collect_read_idents_in_expr(value, out),
                StmtKind::Assign { target, value, .. } => {
                    if let AssignTarget::Expr(e) = target {
                        Self::collect_read_idents_in_expr(e, out);
                    }
                    Self::collect_read_idents_in_expr(value, out);
                }
                StmtKind::While { cond, body, .. } => {
                    Self::collect_read_idents_in_expr(cond, out);
                    Self::collect_read_idents_in_stmts(body, out);
                }
                StmtKind::For { iter, body, .. } => {
                    Self::collect_read_idents_in_expr(iter, out);
                    Self::collect_read_idents_in_stmts(body, out);
                }
                StmtKind::Defer(body) => Self::collect_read_idents_in_stmts(body, out),
                _ => {}
            }
        }
    }

    fn collect_read_idents_in_expr(expr: &Expr, out: &mut HashSet<String>) {
        match &expr.kind {
            ExprKind::Ident(n) => {
                out.insert(n.clone());
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                Self::collect_read_idents_in_expr(callee, out);
                for a in args {
                    Self::collect_read_idents_in_expr(&a.value, out);
                }
                if let Some(blk) = block {
                    Self::collect_read_idents_in_stmts(&blk.body, out);
                }
            }
            ExprKind::FieldAccess { base, .. } | ExprKind::Unary { expr: base, .. } => {
                Self::collect_read_idents_in_expr(base, out);
            }
            ExprKind::Binary {
                left: lhs,
                right: rhs,
                ..
            }
            | ExprKind::Index {
                base: lhs,
                index: rhs,
            } => {
                Self::collect_read_idents_in_expr(lhs, out);
                Self::collect_read_idents_in_expr(rhs, out);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                Self::collect_read_idents_in_if_cond(cond, out);
                Self::collect_read_idents_in_stmts(then_branch, out);
                for (ec, eb) in elsifs {
                    Self::collect_read_idents_in_if_cond(ec, out);
                    Self::collect_read_idents_in_stmts(eb, out);
                }
                if let Some(eb) = else_branch {
                    Self::collect_read_idents_in_stmts(eb, out);
                }
            }
            ExprKind::Match {
                scrutinee, arms, ..
            } => {
                Self::collect_read_idents_in_expr(scrutinee, out);
                for arm in arms {
                    Self::collect_read_idents_in_stmts(&arm.body, out);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        Self::collect_read_idents_in_expr(e, out);
                    }
                }
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
                for e in es {
                    Self::collect_read_idents_in_expr(e, out);
                }
            }
            ExprKind::TrustedBlock { body: stmts, .. }
            | ExprKind::SaturatingBlock { body: stmts } => {
                Self::collect_read_idents_in_stmts(stmts, out);
            }
            _ => {}
        }
    }

    fn extract_spawn_call<'a>(expr: &'a Expr, scope_var: &str) -> Option<(&'a [Arg], &'a Block)> {
        if let ExprKind::Call {
            callee,
            args,
            block: Some(blk),
            ..
        } = &expr.kind
        {
            if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                if field == "spawn" {
                    if let ExprKind::Ident(b) = &base.kind {
                        if b == scope_var {
                            return Some((args.as_slice(), blk));
                        }
                    }
                }
            }
        }
        None
    }

    pub(crate) fn check_task_scope_block(
        &mut self,
        blk: &Block,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) {
        let scope_var = blk.params.first().cloned().unwrap_or_default();
        let mut inner = env.clone();
        for p in &blk.params {
            inner.insert(p.clone(), VarInfo::new(Ty::Unknown, Origin::Param));
        }
        let mut borrowed_by_spawn: HashSet<String> = HashSet::new();
        let mut spawned_handles: HashMap<String, Span> = HashMap::new();
        let mut used_handles: HashSet<String> = HashSet::new();

        for stmt in &blk.body {
            let spawn_info: Option<(Option<String>, &[Arg], &Block, Span)> = match &stmt.kind {
                StmtKind::Assign {
                    target: AssignTarget::Expr(lhs_expr),
                    value,
                    ..
                } => {
                    if let ExprKind::Ident(lhs) = &lhs_expr.kind {
                        Self::extract_spawn_call(value, &scope_var)
                            .map(|(a, b)| (Some(lhs.clone()), a, b, stmt.span))
                    } else {
                        None
                    }
                }
                StmtKind::TypedLet { name, value, .. } => {
                    Self::extract_spawn_call(value, &scope_var)
                        .map(|(a, b)| (Some(name.clone()), a, b, stmt.span))
                }
                StmtKind::Expr(e) => Self::extract_spawn_call(e, &scope_var)
                    .map(|(a, b)| (None, a, b, stmt.span)),
                _ => None,
            };

            if let Some((lhs_name, spawn_args, spawn_blk, sp_span)) = spawn_info {
                let mut spawn_env = inner.clone();
                let mut moved_params: HashSet<String> = HashSet::new();
                for (idx, a) in spawn_args.iter().enumerate() {
                    let (inner_expr, is_take) = match &a.value.kind {
                        ExprKind::Unary {
                            op: UnaryOp::Take,
                            expr: inner_e,
                        } => (inner_e.as_ref(), true),
                        _ => (&a.value, false),
                    };
                    let (aty, _) = self.check_expr(inner_expr, &mut inner, ctx);
                    if is_take {
                        if let ExprKind::Ident(src_name) = &inner_expr.kind {
                            if let Some(vi) = inner.get_mut(src_name) {
                                if !vi.ty.is_copy() {
                                    vi.moved = true;
                                    vi.moved_span = Some(a.span);
                                }
                            }
                        }
                    }
                    let pname = spawn_blk
                        .params
                        .get(idx)
                        .cloned()
                        .or_else(|| match &inner_expr.kind {
                            ExprKind::Ident(id) => Some(id.clone()),
                            _ => None,
                        });
                    if let Some(pn) = pname {
                        moved_params.insert(pn.clone());
                        spawn_env.insert(pn, VarInfo::new(aty, Origin::LocalOwned));
                    }
                }

                // Forbid mutating outer non-sync locals inside `s.spawn`
                let mut mutated = Vec::new();
                Self::collect_mutated_idents_in_stmts(&spawn_blk.body, &mut mutated);
                let mut reported: HashSet<String> = HashSet::new();
                for (mname, mspan) in mutated {
                    if moved_params.contains(&mname) || mname == scope_var {
                        continue;
                    }
                    if let Some(vi) = inner.get(&mname) {
                        if !Self::is_thread_safe_sync_ty(&vi.ty) && reported.insert(mname.clone()) {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "cannot mutate captured local `{mname}` inside `task_scope` spawn (potential data race)"
                                    ),
                                    mspan,
                                )
                                .with_code("M0010")
                                .with_label(format!("`{mname}` is borrowed from the enclosing scope"))
                                .with_help(format!(
                                    "transfer ownership via `{scope_var}.spawn(take {mname}) do |mut {mname}| ... end`, or wrap shared mutable state in `Locked[T]`, `Atomic*`, or `Channel[T]`"
                                )),
                            );
                        }
                    }
                }

                // Record non-sync outer locals captured by this spawn
                let mut reads = HashSet::new();
                Self::collect_read_idents_in_stmts(&spawn_blk.body, &mut reads);
                for r in reads {
                    if moved_params.contains(&r) || r == scope_var {
                        continue;
                    }
                    if let Some(vi) = inner.get(&r) {
                        if !Self::is_thread_safe_sync_ty(&vi.ty) && !vi.ty.is_copy() {
                            borrowed_by_spawn.insert(r);
                        }
                    }
                }

                let spawn_ctx = FnCtx {
                    in_loop: false,
                    in_locked_block: None,
                    ..ctx.clone()
                };
                for bs in &spawn_blk.body {
                    self.check_stmt(bs, &mut spawn_env, &spawn_ctx, false);
                }

                if let Some(hname) = lhs_name {
                    inner.insert(hname.clone(), VarInfo::new(Ty::Unknown, Origin::LocalOwned));
                    if !hname.starts_with('_') {
                        spawned_handles.insert(hname, sp_span);
                    }
                }
                continue;
            }

            // Forbid mutating any local borrowed by an active spawn in the parent body
            let mut parent_muts = Vec::new();
            Self::collect_mutated_idents_in_stmt(stmt, &mut parent_muts);
            for (mname, mspan) in parent_muts {
                if borrowed_by_spawn.contains(&mname) {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "cannot mutate local `{mname}` while borrowed by an active `task_scope` task"
                            ),
                            mspan,
                        )
                        .with_code("M0010")
                        .with_label(format!("`{mname}` is concurrently read by a spawned task"))
                        .with_help(
                            "wait until `task_scope` finishes before mutating, or use `Locked[T]`",
                        ),
                    );
                }
            }

            let mut stmt_reads = HashSet::new();
            Self::collect_read_idents_in_stmts(std::slice::from_ref(stmt), &mut stmt_reads);
            for r in stmt_reads {
                if spawned_handles.contains_key(&r) {
                    used_handles.insert(r);
                }
            }

            self.check_stmt(stmt, &mut inner, ctx, false);
        }

        for (hname, hspan) in spawned_handles {
            if !used_handles.contains(&hname) {
                self.warnings.push(
                    Diagnostic::warning(
                        format!(
                            "unused task handle `{hname}` in `task_scope` (auto-joined on scope exit; return value discarded)"
                        ),
                        hspan,
                    )
                    .with_code("W0001")
                    .with_label("never joined")
                    .with_help(format!(
                        "call `{hname}.join` to retrieve the result, or rename to `_{hname}` if fire-and-forget is intentional"
                    )),
                );
            }
        }

        Self::propagate_moves(env, &inner);
        Self::propagate_unnarrowings(env, &inner);
    }

    fn is_c_abi_scalar(ty: &Ty) -> bool {
        matches!(
            ty.base_ty(),
            Ty::Bool
                | Ty::Char
                | Ty::Int8
                | Ty::Int16
                | Ty::Int32
                | Ty::Int64
                | Ty::Int128
                | Ty::UInt8
                | Ty::UInt16
                | Ty::UInt32
                | Ty::UInt64
                | Ty::UInt128
                | Ty::Float32
                | Ty::Float64
                | Ty::RawPtr
                | Ty::CStr
                | Ty::Unknown
                | Ty::TypeParam(_)
        )
    }

    fn is_c_abi_ret(ty: &Ty) -> bool {
        matches!(ty.base_ty(), Ty::Unit) || Self::is_c_abi_scalar(ty)
    }

    #[allow(clippy::too_many_arguments)]
    fn try_check_ffi_indirect_call(
        &mut self,
        callee: &Expr,
        type_args: &[TypeArg],
        args: &[Arg],
        block: &Option<Block>,
        span: Span,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> Option<(Ty, Origin)> {
        let ExprKind::FieldAccess {
            base,
            field,
            safe_nav: false,
        } = &callee.kind
        else {
            return None;
        };
        let ExprKind::Ident(bname) = &base.kind else {
            return None;
        };
        if bname != "Ffi"
            || !matches!(field.as_str(), "call" | "call_stdcall" | "call_system")
            || env.contains_key("Ffi")
        {
            return None;
        }
        let call_name = format!("Ffi.{field}");

        if !ctx.in_trusted {
            self.errors.push(
                Diagnostic::new(
                    format!(
                        "indirect C FFI call `{call_name}` requires a `trusted(reason: \"...\")` block or `trusted def`"
                    ),
                    span,
                )
                .with_code("F0001")
                .with_label("indirect function-pointer call requires a `trusted` context")
                .with_help(
                    "wrap this call in `trusted(reason: \"...\") do ... end` so `dm audit` can track it",
                ),
            );
        }

        if block.is_some() {
            self.errors.push(
                Diagnostic::new(format!("`{call_name}` does not accept a trailing block"), span)
                    .with_code("T0004")
                    .with_label(format!("unexpected block on `{call_name}`")),
            );
        }

        let ret_ty = if type_args.len() != 1 {
            self.errors.push(
                Diagnostic::new(
                    format!(
                        "`{call_name}` requires exactly 1 return type argument (`{call_name}[Ret](fp, ...)`), found {}",
                        type_args.len()
                    ),
                    span,
                )
                .with_code("T0004")
                .with_label("specify the C return type in `[...]`")
                .with_help(
                    format!("example: `{call_name}[UInt32](fn_ptr, arg0, arg1)` or `{call_name}[Unit](fn_ptr)`"),
                ),
            );
            Ty::Unknown
        } else {
            match &type_args[0] {
                TypeArg::Type(t) => {
                    let resolved = self.resolve_type(t);
                    if !Self::is_c_abi_ret(&resolved) {
                        let rs = resolved.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "`{call_name}` return type `{rs}` is not a valid C-ABI scalar or `Unit`"
                                ),
                                span,
                            )
                            .with_code("F0005")
                            .with_label(format!("unsupported C return type `{rs}`"))
                            .with_help(
                                "use `Unit`, `RawPtr`, `CStr`, `Bool`, `Float32`/`Float64`, or a fixed-width integer (`Int32`, `UInt32`, `Int64`, `UInt64`, `Size`, ...)",
                            ),
                        );
                    }
                    resolved
                }
                TypeArg::ConstExpr(_) => {
                    self.errors.push(
                        Diagnostic::new(
                            format!("`{call_name}` expects a return type argument, not a constant expression"),
                            span,
                        )
                        .with_code("T0004")
                        .with_label("expected a type like `UInt32`, `Int32`, `RawPtr`, or `Unit`"),
                    );
                    Ty::Unknown
                }
            }
        };

        if args.is_empty() {
            self.errors.push(
                Diagnostic::new(
                    format!("`{call_name}` requires at least 1 argument: the `RawPtr` C function pointer"),
                    span,
                )
                .with_code("T0004")
                .with_label("missing function pointer argument")
                .with_help(
                    format!("pass a `RawPtr` from `dlsym` / vtable as the first argument: `{call_name}[Ret](fp, ...)`"),
                ),
            );
            return Some((ret_ty, Origin::StaticLit));
        }

        for (i, arg) in args.iter().enumerate() {
            if arg.name.is_some() {
                self.errors.push(
                    Diagnostic::new(format!("`{call_name}` only accepts positional arguments"), arg.span)
                        .with_code("T0004")
                        .with_label("unexpected named argument in C ABI call"),
                );
            }
            let (aty, _) = self.check_expr(&arg.value, env, ctx);
            if i == 0 {
                if !matches!(aty.base_ty(), Ty::RawPtr | Ty::Unknown | Ty::TypeParam(_)) {
                    let as_s = aty.display_name();
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "first argument to `{call_name}` must be a `RawPtr` function pointer, found `{as_s}`"
                            ),
                            arg.span,
                        )
                        .with_code("T0001")
                        .with_label(format!("expected `RawPtr`, found `{as_s}`"))
                        .with_help("obtain a function pointer via `Ffi.fn_addr(...)`, `dlsym`, or `ffi.u64_to_ptr(...)`"),
                    );
                }
            } else if !Self::is_c_abi_scalar(&aty) {
                let as_s = aty.display_name();
                self.errors.push(
                    Diagnostic::new(
                        format!(
                            "argument {i} of `{call_name}` has non-C-ABI type `{as_s}`"
                        ),
                        arg.span,
                    )
                    .with_code("F0005")
                    .with_label(format!("cannot pass `{as_s}` directly across C ABI"))
                    .with_help(
                        "pass a C scalar (`Int32`, `UInt32`, `UInt64`, `Float32`, `Float64`, `Bool`), `RawPtr` (via `.as_ptr` / `Mem.addr_of(...)`), or `CStr` (via `.as_cstr`)",
                    ),
                );
            }
        }

        Some((ret_ty, Origin::StaticLit))
    }

    fn try_check_ffi_fn_addr(
        &mut self,
        callee: &Expr,
        type_args: &[TypeArg],
        args: &[Arg],
        block: &Option<Block>,
        span: Span,
        env: &mut HashMap<String, VarInfo>,
    ) -> Option<(Ty, Origin)> {
        let ExprKind::FieldAccess {
            base,
            field,
            safe_nav: false,
        } = &callee.kind
        else {
            return None;
        };
        let ExprKind::Ident(bname) = &base.kind else {
            return None;
        };
        if bname != "Ffi" || field != "fn_addr" || env.contains_key("Ffi") {
            return None;
        }
        if block.is_some() {
            self.errors.push(
                Diagnostic::new("`Ffi.fn_addr` does not accept a trailing block", span)
                    .with_code("T0004")
                    .with_label("unexpected block on `Ffi.fn_addr`"),
            );
        }
        if !type_args.is_empty() {
            self.errors.push(
                Diagnostic::new("`Ffi.fn_addr` does not take type arguments", span)
                    .with_code("T0004")
                    .with_label("unexpected type arguments on `Ffi.fn_addr`"),
            );
        }
        if args.len() != 1 || args[0].name.is_some() {
            self.errors.push(
                Diagnostic::new(
                    format!(
                        "`Ffi.fn_addr` requires exactly 1 positional function name argument, found {}",
                        args.len()
                    ),
                    span,
                )
                .with_code("T0004")
                .with_label("expected a single function identifier, e.g. `Ffi.fn_addr(my_callback)`"),
            );
            return Some((Ty::RawPtr, Origin::StaticLit));
        }

        let target = &args[0].value;
        match &target.kind {
            ExprKind::Ident(fname) => {
                let is_known_fn = self.functions.contains_key(fname)
                    || self.module_pub_fns.keys().any(|(_, f)| f == fname)
                    || env
                        .get(fname)
                        .is_some_and(|v| matches!(v.ty.base_ty(), Ty::Fn { .. } | Ty::RawPtr));
                if !is_known_fn {
                    self.errors.push(
                        Diagnostic::new(
                            format!("`Ffi.fn_addr`: unknown function `{fname}`"),
                            target.span,
                        )
                        .with_code("T0003")
                        .with_label(format!("no function named `{fname}` in scope"))
                        .with_help("pass a free function or module-qualified function such as `Ffi.fn_addr(my_fn)` or `Ffi.fn_addr(mod.my_fn)`"),
                    );
                }
            }
            ExprKind::FieldAccess {
                base: mbase,
                field: fname,
                safe_nav: false,
            }
            | ExprKind::Path {
                base: mbase,
                member: fname,
            } => {
                let mut found = false;
                if let ExprKind::Ident(mname) = &mbase.kind {
                    let resolved_mod = self
                        .import_aliases
                        .get(mname)
                        .cloned()
                        .unwrap_or_else(|| mname.clone());
                    if self.module_pub_fns.contains_key(&(resolved_mod, fname.clone()))
                        || self.module_pub_fns.contains_key(&(mname.clone(), fname.clone()))
                    {
                        found = true;
                    }
                }
                if !found {
                    self.errors.push(
                        Diagnostic::new(
                            format!("`Ffi.fn_addr`: unknown module function `{fname}`"),
                            target.span,
                        )
                        .with_code("T0003")
                        .with_label(format!("could not resolve `{fname}` as a public function")),
                    );
                }
            }
            _ => {
                self.errors.push(
                    Diagnostic::new(
                        "`Ffi.fn_addr` expects a function name (`Ffi.fn_addr(my_fn)` or `Ffi.fn_addr(mod.my_fn)`)",
                        target.span,
                    )
                    .with_code("T0004")
                    .with_label("expected a function identifier"),
                );
            }
        }

        Some((Ty::RawPtr, Origin::StaticLit))
    }

    fn try_check_mem_offset_of(
        &mut self,
        callee: &Expr,
        type_args: &[TypeArg],
        args: &[Arg],
        block: &Option<Block>,
        span: Span,
        env: &HashMap<String, VarInfo>,
    ) -> Option<(Ty, Origin)> {
        let ExprKind::FieldAccess {
            base,
            field,
            safe_nav: false,
        } = &callee.kind
        else {
            return None;
        };
        let ExprKind::Ident(bname) = &base.kind else {
            return None;
        };
        if bname != "Mem" || field != "offset_of" || env.contains_key("Mem") {
            return None;
        }
        if block.is_some() {
            self.errors.push(
                Diagnostic::new("`Mem.offset_of` does not accept a trailing block", span)
                    .with_code("T0004")
                    .with_label("unexpected block on `Mem.offset_of`"),
            );
        }

        let target_ty = match type_args.first() {
            Some(TypeArg::Type(te)) => self.resolve_type(te),
            _ => {
                self.errors.push(
                    Diagnostic::new(
                        "`Mem.offset_of` requires a struct type argument (`Mem.offset_of[MyStruct, :field]()` or `Mem.offset_of[MyStruct](\"field\")`)",
                        span,
                    )
                    .with_code("T0004")
                    .with_label("missing struct type argument"),
                );
                return Some((Ty::UInt64, Origin::StaticLit));
            }
        };

        let field_name: Option<(String, Span)> = if type_args.len() == 2 && args.is_empty() {
            match &type_args[1] {
                TypeArg::ConstExpr(e) => match &e.kind {
                    ExprKind::Symbol(s) | ExprKind::StringLit(s) => Some((s.clone(), e.span)),
                    _ => None,
                },
                TypeArg::Type(_) => None,
            }
        } else if type_args.len() == 1 && args.len() == 1 && args[0].name.is_none() {
            match &args[0].value.kind {
                ExprKind::Symbol(s) | ExprKind::StringLit(s) => {
                    Some((s.clone(), args[0].value.span))
                }
                _ => None,
            }
        } else {
            None
        };

        let Some((fname, fspan)) = field_name else {
            self.errors.push(
                Diagnostic::new(
                    "`Mem.offset_of` requires a compile-time field symbol or string literal (`Mem.offset_of[T, :field]()` or `Mem.offset_of[T](\"field\")`)",
                    span,
                )
                .with_code("T0004")
                .with_label("expected `:field` or `\"field\"`"),
            );
            return Some((Ty::UInt64, Origin::StaticLit));
        };

        match target_ty.base_ty() {
            Ty::Struct { name, .. } => {
                if let Some(sinfo) = self.structs.get(name) {
                    if !sinfo.field_map.contains_key(&fname) {
                        self.errors.push(
                            Diagnostic::new(
                                format!("`Mem.offset_of`: struct `{name}` has no field `{fname}`"),
                                fspan,
                            )
                            .with_code("T0003")
                            .with_label(format!("unknown field `{fname}` on struct `{name}`")),
                        );
                    }
                } else {
                    self.errors.push(
                        Diagnostic::new(
                            format!("`Mem.offset_of`: unknown struct type `{name}`"),
                            span,
                        )
                        .with_code("T0003")
                        .with_label(format!("unknown struct `{name}`")),
                    );
                }
            }
            Ty::Unknown | Ty::TypeParam(_) => {}
            other => {
                let oname = other.display_name();
                self.errors.push(
                    Diagnostic::new(
                        format!("`Mem.offset_of` requires a concrete struct type, found `{oname}`"),
                        span,
                    )
                    .with_code("T0001")
                    .with_label(format!("`{oname}` is not a struct")),
                );
            }
        }

        Some((Ty::UInt64, Origin::StaticLit))
    }

    pub(crate) fn builtin_sig(name: &str, params: Vec<(&str, Ty)>, ret: Ty) -> FnSig {
        let n = params.len();
        FnSig {
            name: name.to_string(),
            params: params
                .into_iter()
                .map(|(p, t)| (ParamMode::Borrow, p.to_string(), t))
                .collect(),
            param_defaults: vec![None; n],
            ffi_param_ownership: vec![None; n],
            ret,
            is_verified: false,
            is_total: false,
            is_view: false,
            is_async: false,
            is_trusted: false,
            requires_caller_trusted: false,
            is_extern: false,
            is_safe_extern: false,
            extern_sandbox: ExternSandbox::None,
            is_delegate_stub: false,
        }
    }
}
