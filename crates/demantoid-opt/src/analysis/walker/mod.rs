mod calls;
mod loops;

use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::Ty;

use crate::config::OptConfig;

use super::ast_helpers::{
    collect_modified_vars, collect_modified_vars_expr, collect_pattern_bound_vars,
    expr_mentions_ident, expr_mentions_self, expr_root_ident,
    is_safe_non_capturing_container_mut_method, stmt_mentions_ident, stmt_mentions_self,
};
use super::classify::{
    is_builtin_readonly_aggregate_ty, is_droppable_ty, is_impure_builtin_name,
    is_impure_capability_ty, is_impure_module_or_type, is_int_ty, is_pure_math_method,
    is_readonly_aggregate_method, is_scalar_ty, resolve_simple_ty, type_expr_mentions_trait,
};
use super::facts::extract_fn_param_bounds;
use super::types::{
    AliasEntity, CandidateParLoop, CandidateVecLoop, CaptureEntity, CollectedFn, IntRangeBound,
    Purity, SharedIndex,
};

pub(super) struct FnWalker<'a> {
    pub(super) f: &'a CollectedFn<'a>,
    pub(super) index: &'a SharedIndex<'a>,
    pub(super) cfg: &'a OptConfig,
    pub(super) purity: Purity,
    pub(super) callees: HashSet<String>,
    pub(super) stmt_count: usize,
    pub(super) loop_depth: usize,
    pub(super) has_loops: bool,
    pub(super) has_unbounded_loop: bool,
    pub(super) has_nested_loops: bool,
    pub(super) has_trusted: bool,
    pub(super) has_defer: bool,
    pub(super) has_task_scope: bool,
    pub(super) has_trapping: bool,
    pub(super) has_droppable_local: bool,
    pub(super) has_free_or_unknown_call: bool,
    pub(super) has_sync_or_io_call: bool,
    pub(super) has_addr_of_or_raw_ptr: bool,
    pub(super) has_uses_param: bool,
    pub(super) uses_self: bool,
    pub(super) static_method_calls: HashSet<String>,
    pub(super) local_types: HashMap<String, Ty>,
    pub(super) fn_param_bounds: HashMap<String, IntRangeBound>,
    pub(super) param_names: HashSet<String>,
    pub(super) mut_param_idx_by_name: HashMap<String, usize>,
    pub(super) borrow_params: HashSet<String>,
    pub(super) mutated_params: HashSet<String>,
    pub(super) borrow_readonly_deps: Vec<(String, String, String)>,
    pub(super) all_mutated_params: HashSet<String>,
    pub(super) captured_params: HashSet<String>,
    pub(super) self_captured: bool,
    pub(super) capture_deps: Vec<(CaptureEntity, String, CaptureEntity)>,
    pub(super) aliased_entities: Vec<AliasEntity>,
    pub(super) alias_edges: Vec<(AliasEntity, AliasEntity)>,
    pub(super) vectorizable_loops: Vec<CandidateVecLoop>,
    pub(super) parallel_loops: Vec<CandidateParLoop>,
    pub(super) non_wrapping_inc_spans: Vec<Span>,
    // Track simple local scalar initializations for loop analysis: var -> (init_expr, inferred_ty)
    pub(super) var_inits: HashMap<String, (Expr, Ty)>,
}

impl<'a> FnWalker<'a> {
    pub(super) fn new(f: &'a CollectedFn<'a>, index: &'a SharedIndex<'a>, cfg: &'a OptConfig) -> Self {
        Self::new_with_mode(f, index, cfg, false)
    }

    pub(super) fn new_with_mode(
        f: &'a CollectedFn<'a>,
        index: &'a SharedIndex<'a>,
        cfg: &'a OptConfig,
        allow_generic_copy: bool,
    ) -> Self {
        let mut purity = Purity::Pure;
        let mut local_types = HashMap::new();
        let mut param_names = HashSet::new();
        let mut mut_param_idx_by_name = HashMap::new();
        let mut borrow_params = HashSet::new();
        let has_trait_param = f.decl.params.iter().any(|p| match p {
            Param::Regular { ty, .. } => type_expr_mentions_trait(ty, &index.checked.traits),
            _ => false,
        });
        let is_generic_fn = (!allow_generic_copy && f.is_generic) || has_trait_param;

        let mut has_free_or_unknown_call = f.decl.modifiers.trusted_reason.is_some()
            || f.decl.body.is_none()
            || is_generic_fn;
        let mut has_sync_or_io_call = f.decl.modifiers.trusted_reason.is_some()
            || f.decl.body.is_none()
            || is_generic_fn;

        if f.decl.modifiers.trusted_reason.is_some()
            || f.decl.body.is_none()
            || is_generic_fn
            || (cfg.runtime_contracts && !f.decl.contracts.is_empty())
        {
            purity = Purity::Impure;
        }
        if let Some(owner) = &f.owner {
            if is_impure_module_or_type(owner) {
                purity = Purity::Impure;
                has_free_or_unknown_call = true;
                has_sync_or_io_call = true;
            } else {
                // Method reads self aggregate through pointer -> at most ReadOnly.
                purity = purity.meet(Purity::ReadOnly);
            }
            local_types.insert(
                "self".to_string(),
                Ty::Struct {
                    name: owner.clone(),
                    is_view: index
                        .checked
                        .structs
                        .get(owner)
                        .is_some_and(|s| s.is_view),
                },
            );
        }

        let mut reg_p_idx = 0usize;
        let mut has_uses_param = false;
        let mut captured_params = HashSet::new();
        let all_captured_initially =
            f.decl.modifiers.trusted_reason.is_some() || f.decl.body.is_none();
        let mut self_captured = all_captured_initially
            || f.owner
                .as_ref()
                .is_some_and(|o| is_impure_module_or_type(o));
        for p in &f.decl.params {
            match p {
                Param::Regular { mode, name, ty, .. } => {
                    let rty = resolve_simple_ty(ty, index.checked);
                    if matches!(mode, ParamMode::Mut | ParamMode::Using)
                        || is_impure_capability_ty(&rty)
                    {
                        purity = Purity::Impure;
                    } else if !is_scalar_ty(&rty) {
                        purity = purity.meet(Purity::ReadOnly);
                    }
                    if is_impure_capability_ty(&rty) {
                        has_free_or_unknown_call = true;
                        has_sync_or_io_call = true;
                    }
                    if *mode == ParamMode::Take && is_droppable_ty(&rty, index) {
                        // Taking ownership of a droppable aggregate may drop/free it on return
                        // (and user `impl Drop` may perform arbitrary side effects / sync).
                        purity = Purity::Impure;
                        has_free_or_unknown_call = true;
                        has_sync_or_io_call = true;
                    }
                    if all_captured_initially
                        || matches!(rty.base_ty(), Ty::RawPtr | Ty::CStr)
                        || is_impure_capability_ty(&rty)
                        || (is_generic_fn && *mode == ParamMode::Take)
                    {
                        captured_params.insert(name.clone());
                    }
                    if *mode == ParamMode::Mut {
                        mut_param_idx_by_name.insert(name.clone(), reg_p_idx);
                    }
                    if *mode == ParamMode::Borrow {
                        borrow_params.insert(name.clone());
                    }
                    param_names.insert(name.clone());
                    local_types.insert(name.clone(), rty);
                    reg_p_idx += 1;
                }
                Param::Uses { items, .. } => {
                    has_uses_param = true;
                    for it in items {
                        if it.is_mut {
                            purity = Purity::Impure;
                        } else {
                            purity = purity.meet(Purity::ReadOnly);
                        }
                    }
                }
            }
        }
        if has_uses_param {
            self_captured = true;
        }

        let fn_param_bounds = if (f.decl.modifiers.is_verified
            && f.decl.modifiers.trusted_reason.is_none()
            && !f.is_generic)
            || (cfg.runtime_contracts && !f.decl.contracts.is_empty() && !f.is_generic)
        {
            extract_fn_param_bounds(
                f.decl,
                &index.type_refinements,
                &index.checked.type_aliases,
                &index.const_vals,
            )
        } else {
            HashMap::new()
        };

        if let Some(ret) = &f.decl.ret {
            let rty = resolve_simple_ty(&ret.ty, index.checked);
            if matches!(rty.base_ty(), Ty::String | Ty::Array(_) | Ty::Pool(_) | Ty::Region) {
                // Returning heap-owned types almost always allocates or transfers heap memory.
                purity = purity.meet(Purity::ReadOnly);
            }
        }

        Self {
            f,
            index,
            cfg,
            purity,
            callees: HashSet::new(),
            stmt_count: 0,
            loop_depth: 0,
            has_loops: false,
            has_unbounded_loop: false,
            has_nested_loops: false,
            has_trusted: f.decl.modifiers.trusted_reason.is_some(),
            has_defer: false,
            has_task_scope: false,
            has_trapping: cfg.runtime_contracts && !f.decl.contracts.is_empty(),
            has_droppable_local: false,
            has_free_or_unknown_call,
            has_sync_or_io_call,
            has_addr_of_or_raw_ptr: false,
            has_uses_param,
            uses_self: false,
            static_method_calls: HashSet::new(),
            local_types,
            fn_param_bounds,
            param_names,
            mut_param_idx_by_name,
            borrow_params,
            mutated_params: HashSet::new(),
            borrow_readonly_deps: Vec::new(),
            all_mutated_params: HashSet::new(),
            captured_params,
            self_captured,
            capture_deps: Vec::new(),
            aliased_entities: Vec::new(),
            alias_edges: Vec::new(),
            vectorizable_loops: Vec::new(),
            parallel_loops: Vec::new(),
            non_wrapping_inc_spans: Vec::new(),
            var_inits: HashMap::new(),
        }
    }

    fn infer_expr_ty(&self, expr: &Expr) -> Ty {
        match &expr.kind {
            ExprKind::IntLit(raw) => {
                if raw.ends_with("_u8") {
                    Ty::UInt8
                } else if raw.ends_with("_u16") {
                    Ty::UInt16
                } else if raw.ends_with("_u32") {
                    Ty::UInt32
                } else if raw.ends_with("_u64") {
                    Ty::UInt64
                } else if raw.ends_with("_i8") {
                    Ty::Int8
                } else if raw.ends_with("_i16") {
                    Ty::Int16
                } else if raw.ends_with("_i32") {
                    Ty::Int32
                } else {
                    Ty::Int64
                }
            }
            ExprKind::FloatLit(raw) => {
                if raw.ends_with("_f32") {
                    Ty::Float32
                } else {
                    Ty::Float64
                }
            }
            ExprKind::CharLit(_) => Ty::Char,
            ExprKind::BoolLit(_) => Ty::Bool,
            ExprKind::Nil => Ty::Option(Box::new(Ty::Unknown)),
            ExprKind::StringLit(_) => Ty::Str,
            ExprKind::InterpolatedString(_) => Ty::String,
            ExprKind::ArrayLit(elems) => {
                let inner = elems
                    .first()
                    .map(|e| self.infer_expr_ty(e))
                    .unwrap_or(Ty::Unknown);
                Ty::Array(Box::new(inner))
            }
            ExprKind::MapLit(entries) => {
                let (k, v) = entries
                    .first()
                    .map(|(ke, ve)| (self.infer_expr_ty(ke), self.infer_expr_ty(ve)))
                    .unwrap_or((Ty::Unknown, Ty::Unknown));
                Ty::Map(Box::new(k), Box::new(v))
            }
            ExprKind::StructUpdate { base, .. } => self.infer_expr_ty(base),
            ExprKind::Spread(inner) => match self.infer_expr_ty(inner) {
                Ty::Array(t) | Ty::FixedArray(t, _) => *t,
                _ => Ty::Unknown,
            },
            ExprKind::Ident(n) => {
                if let Some(t) = self.local_types.get(n) {
                    t.clone()
                } else if self.index.const_names.contains(n) {
                    Ty::Int64
                } else if let Some(sig) = self.index.checked.functions.get(n) {
                    sig.ret.clone()
                } else {
                    Ty::Unknown
                }
            }
            ExprKind::FieldRef(field) => {
                if let Some(owner) = &self.f.owner {
                    if let Some(st) = self.index.checked.structs.get(owner) {
                        if let Some(ft) = st.field_map.get(field) {
                            return ft.clone();
                        }
                    }
                }
                Ty::Unknown
            }
            ExprKind::Unary { op, expr } => match op {
                UnaryOp::Not => Ty::Bool,
                UnaryOp::Neg | UnaryOp::Take | UnaryOp::Mut => self.infer_expr_ty(expr),
                UnaryOp::Try => match self.infer_expr_ty(expr) {
                    Ty::Option(inner) | Ty::Result(inner, _) => *inner,
                    _ => Ty::Unknown,
                },
            },
            ExprKind::Binary { op, left, right } => match op {
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::In
                | BinOp::And
                | BinOp::Or
                | BinOp::Implies => Ty::Bool,
                BinOp::Coalesce => match self.infer_expr_ty(left) {
                    Ty::Option(inner) => *inner,
                    other => other,
                },
                _ => {
                    let lt = self.infer_expr_ty(left);
                    let rt = self.infer_expr_ty(right);
                    if matches!(lt, Ty::Float64) || matches!(rt, Ty::Float64) {
                        Ty::Float64
                    } else if matches!(lt, Ty::Float32) || matches!(rt, Ty::Float32) {
                        Ty::Float32
                    } else if !matches!(lt, Ty::Unknown) {
                        lt
                    } else {
                        rt
                    }
                }
            },
            ExprKind::Index { base, .. } => match self.infer_expr_ty(base) {
                Ty::Array(inner) | Ty::FixedArray(inner, _) => *inner,
                Ty::Map(_, val) => Ty::Option(val),
                Ty::Bytes | Ty::Str | Ty::String => Ty::UInt8,
                _ => Ty::Unknown,
            },
            ExprKind::FieldAccess { base, field, .. } => {
                match field.as_str() {
                    "to_f64" | "to_float" | "sqrt" | "cbrt" | "sin" | "cos" | "tan" | "exp"
                    | "ln" | "log2" | "log10" | "floor" | "ceil" | "round" => return Ty::Float64,
                    "to_f32" => return Ty::Float32,
                    "to_i64" | "to_int" | "len" | "length" | "size" => return Ty::Int64,
                    "to_u64" | "to_size" => return Ty::UInt64,
                    "to_u32" => return Ty::UInt32,
                    "to_u16" => return Ty::UInt16,
                    "to_u8" => return Ty::UInt8,
                    "to_i32" => return Ty::Int32,
                    "to_i16" => return Ty::Int16,
                    "to_i8" => return Ty::Int8,
                    "abs" => return self.infer_expr_ty(base),
                    "empty?" | "is_empty?" | "nan?" | "is_nan?" | "finite?" | "is_finite?" => {
                        return Ty::Bool
                    }
                    _ => {}
                }
                if let Ty::Struct { name, .. } = self.infer_expr_ty(base) {
                    if let Some(st) = self.index.checked.structs.get(&name) {
                        if let Some(ft) = st.field_map.get(field) {
                            return ft.clone();
                        }
                    }
                    if let Some(sig) = self.index.checked.methods.get(&(name, field.clone())) {
                        return sig.ret.clone();
                    }
                }
                Ty::Unknown
            }
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Ident(n) => self
                    .index
                    .checked
                    .functions
                    .get(n)
                    .map(|s| s.ret.clone())
                    .unwrap_or(Ty::Unknown),
                ExprKind::FieldAccess { base, field, .. } => {
                    if let ExprKind::Ident(bname) = &base.kind {
                        if bname == "Math" {
                            return Ty::Float64;
                        }
                        if bname == "String" {
                            return Ty::String;
                        }
                        if bname == "Array" {
                            return Ty::Array(Box::new(Ty::Unknown));
                        }
                        if bname == "Region" {
                            return Ty::Region;
                        }
                        if bname == "Pool" {
                            return Ty::Pool(Box::new(Ty::Unknown));
                        }
                        if let Some(st) = self.index.checked.structs.get(bname) {
                            if field == "new" {
                                return Ty::Struct {
                                    name: st.name.clone(),
                                    is_view: st.is_view,
                                };
                            }
                            if let Some(sig) =
                                self.index.checked.methods.get(&(bname.clone(), field.clone()))
                            {
                                return sig.ret.clone();
                            }
                        }
                    }
                    if let Ty::Struct { name, .. } = self.infer_expr_ty(base) {
                        if let Some(sig) = self.index.checked.methods.get(&(name, field.clone())) {
                            return sig.ret.clone();
                        }
                    }
                    if is_pure_math_method(field) {
                        return self.infer_expr_ty(base);
                    }
                    Ty::Unknown
                }
                _ => Ty::Unknown,
            },
            _ => Ty::Unknown,
        }
    }

    pub(super) fn walk_body(&mut self) {
        match &self.f.decl.body {
            Some(FnBody::Expr(e)) => {
                self.stmt_count += 1;
                self.walk_expr(e);
            }
            Some(FnBody::Block(stmts)) => {
                let empty_inits = HashMap::new();
                self.walk_stmts(stmts, true, &empty_inits);
            }
            None => {}
        }
    }

    fn walk_stmts(
        &mut self,
        stmts: &[Stmt],
        allow_loop_patterns: bool,
        parent_inits: &HashMap<String, (Expr, Ty)>,
    ) {
        let mut block_inits: HashMap<String, (Expr, Ty)> = parent_inits.clone();
        for (idx, stmt) in stmts.iter().enumerate() {
            self.stmt_count += 1;
            match &stmt.kind {
                StmtKind::Expr(e) => {
                    self.walk_expr_with_inits(e, &block_inits);
                    let mut emods = HashSet::new();
                    collect_modified_vars_expr(e, &mut emods);
                    for m in emods {
                        block_inits.remove(&m);
                    }
                }
                StmtKind::TypedLet { name, ty, value } => {
                    if self.param_names.contains(name) {
                        self.all_mutated_params.insert(name.clone());
                    }
                    let rty = resolve_simple_ty(ty, self.index.checked);
                    if is_droppable_ty(&rty, self.index) {
                        self.has_droppable_local = true;
                    }
                    self.walk_expr(value);
                    self.local_types.insert(name.clone(), rty.clone());
                    block_inits.insert(name.clone(), (value.clone(), rty.clone()));
                    self.var_inits.insert(name.clone(), (value.clone(), rty));
                }
                StmtKind::Assign { target, op, value } => {
                    self.walk_expr(value);
                    match target {
                        AssignTarget::Expr(lhs) => {
                            let eff_lhs = match &lhs.kind {
                                ExprKind::Unary {
                                    op: UnaryOp::Mut,
                                    expr: inner,
                                } if *op == AssignOp::Assign
                                    && matches!(inner.kind, ExprKind::Ident(_)) =>
                                {
                                    inner.as_ref()
                                }
                                _ => lhs,
                            };
                            match &eff_lhs.kind {
                            ExprKind::Ident(name) => {
                                if !self.local_types.contains_key(name)
                                    && self.index.static_names.contains(name)
                                {
                                    self.purity = Purity::Impure;
                                } else {
                                    if self.param_names.contains(name) {
                                        self.all_mutated_params.insert(name.clone());
                                    }
                                    if self.borrow_params.contains(name) {
                                        self.mutated_params.insert(name.clone());
                                        self.purity = Purity::Impure;
                                    } else if self.param_names.contains(name) {
                                        self.purity = Purity::Impure;
                                    }
                                    let vty = self.infer_expr_ty(value);
                                    if is_droppable_ty(&vty, self.index) {
                                        self.has_droppable_local = true;
                                    }
                                    if *op == AssignOp::Assign {
                                        if !self.local_types.contains_key(name)
                                            || matches!(self.local_types.get(name), Some(Ty::Unknown))
                                        {
                                            self.local_types.insert(name.clone(), vty.clone());
                                        }
                                        let known_ty = self
                                            .local_types
                                            .get(name)
                                            .cloned()
                                            .unwrap_or(vty);
                                        block_inits.insert(name.clone(), (value.clone(), known_ty.clone()));
                                        self.var_inits.insert(name.clone(), (value.clone(), known_ty));
                                    } else {
                                        block_inits.remove(name);
                                    }
                                }
                            }
                            ExprKind::FieldRef(_) => {
                                self.uses_self = true;
                                self.purity = Purity::Impure;
                            }
                            ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => {
                                if let Some(root) = expr_root_ident(base) {
                                    if self.param_names.contains(root) {
                                        self.all_mutated_params.insert(root.to_string());
                                    }
                                    if self.borrow_params.contains(root) {
                                        self.mutated_params.insert(root.to_string());
                                    }
                                }
                                if matches!(lhs.kind, ExprKind::Index { .. }) {
                                    if let Ty::Struct { name, .. } =
                                        self.infer_expr_ty(base).base_ty()
                                    {
                                        let mut found = false;
                                        for m in ["index_set!", "set!"] {
                                            let mkey = format!("{name}::{m}");
                                            if self.index.known_fns.contains(&mkey) {
                                                self.callees.insert(mkey);
                                                found = true;
                                                break;
                                            }
                                        }
                                        if !found {
                                            self.has_free_or_unknown_call = true;
                                            self.has_sync_or_io_call = true;
                                        }
                                    }
                                }
                                self.purity = Purity::Impure;
                                self.walk_expr(lhs);
                            }
                            _ => {
                                self.purity = Purity::Impure;
                                self.walk_expr(lhs);
                            }
                            }
                        }
                        AssignTarget::Tuple(names) => {
                            let vty = self.infer_expr_ty(value);
                            for (i, n) in names.iter().enumerate() {
                                if n == "_" {
                                    continue;
                                }
                                if !self.local_types.contains_key(n)
                                    && self.index.static_names.contains(n)
                                {
                                    self.purity = Purity::Impure;
                                    continue;
                                }
                                if self.param_names.contains(n) {
                                    self.all_mutated_params.insert(n.clone());
                                }
                                if self.borrow_params.contains(n) {
                                    self.mutated_params.insert(n.clone());
                                    self.purity = Purity::Impure;
                                } else if self.param_names.contains(n) {
                                    self.purity = Purity::Impure;
                                }
                                let ety = match &vty {
                                    Ty::Tuple(ts) => ts.get(i).cloned().unwrap_or(Ty::Unknown),
                                    _ => Ty::Unknown,
                                };
                                if is_droppable_ty(&ety, self.index) {
                                    self.has_droppable_local = true;
                                }
                                self.local_types.entry(n.clone()).or_insert(ety);
                                block_inits.remove(n);
                            }
                        }
                        AssignTarget::Multi(targets) => {
                            let vty = self.infer_expr_ty(value);
                            for (i, t) in targets.iter().enumerate() {
                                let ety = match &vty {
                                    Ty::Tuple(ts) => ts.get(i).cloned().unwrap_or(Ty::Unknown),
                                    _ => Ty::Unknown,
                                };
                                match &t.kind {
                                    ExprKind::Ident(n) => {
                                        if n == "_" {
                                            continue;
                                        }
                                        if !self.local_types.contains_key(n)
                                            && self.index.static_names.contains(n)
                                        {
                                            self.purity = Purity::Impure;
                                            continue;
                                        }
                                        if self.param_names.contains(n) {
                                            self.all_mutated_params.insert(n.clone());
                                        }
                                        if self.borrow_params.contains(n) {
                                            self.mutated_params.insert(n.clone());
                                            self.purity = Purity::Impure;
                                        } else if self.param_names.contains(n) {
                                            self.purity = Purity::Impure;
                                        }
                                        if is_droppable_ty(&ety, self.index) {
                                            self.has_droppable_local = true;
                                        }
                                        self.local_types.entry(n.clone()).or_insert(ety);
                                        block_inits.remove(n);
                                    }
                                    ExprKind::FieldRef(_) => {
                                        self.uses_self = true;
                                        self.purity = Purity::Impure;
                                    }
                                    ExprKind::FieldAccess { base, .. }
                                    | ExprKind::Index { base, .. } => {
                                        if let Some(root) = expr_root_ident(base) {
                                            if self.param_names.contains(root) {
                                                self.all_mutated_params.insert(root.to_string());
                                            }
                                            if self.borrow_params.contains(root) {
                                                self.mutated_params.insert(root.to_string());
                                            }
                                        }
                                        self.purity = Purity::Impure;
                                        self.walk_expr(t);
                                    }
                                    _ => {
                                        self.purity = Purity::Impure;
                                        self.walk_expr(t);
                                    }
                                }
                            }
                        }
                        AssignTarget::StructFields(fields) => {
                            let vty = self.infer_expr_ty(value);
                            let st_name = match vty.base_ty() {
                                Ty::Struct { name, .. } => Some(name.clone()),
                                _ => None,
                            };
                            for (fname, binding) in fields {
                                if binding == "_" {
                                    continue;
                                }
                                if self.param_names.contains(binding) {
                                    self.all_mutated_params.insert(binding.clone());
                                }
                                if self.borrow_params.contains(binding) {
                                    self.mutated_params.insert(binding.clone());
                                    self.purity = Purity::Impure;
                                } else if self.param_names.contains(binding) {
                                    self.purity = Purity::Impure;
                                }
                                let fty = st_name
                                    .as_ref()
                                    .and_then(|sn| self.index.checked.structs.get(sn))
                                    .and_then(|st| st.field_map.get(fname))
                                    .cloned()
                                    .unwrap_or(Ty::Unknown);
                                if is_droppable_ty(&fty, self.index) {
                                    self.has_droppable_local = true;
                                }
                                self.local_types.insert(binding.clone(), fty);
                                block_inits.remove(binding);
                            }
                        }
                    }
                }
                StmtKind::Return { value, guard } => {
                    if let Some(g) = guard {
                        self.walk_guard(g);
                    }
                    if let Some(v) = value {
                        self.walk_expr(v);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(g) = guard {
                        self.walk_guard(g);
                    }
                }
                StmtKind::While {
                    cond,
                    contracts,
                    body,
                } => {
                    self.has_loops = true;
                    let has_verified_decreases = self.f.decl.modifiers.is_verified
                        && self.f.decl.modifiers.trusted_reason.is_none()
                        && !self.cfg.runtime_contracts
                        && contracts
                            .iter()
                            .any(|c| matches!(c.kind, ContractKind::Decreases));
                    if !has_verified_decreases {
                        self.has_unbounded_loop = true;
                    }
                    if self.loop_depth > 0 {
                        self.has_nested_loops = true;
                    }
                    let prior_locals: HashSet<String> = self.local_types.keys().cloned().collect();
                    self.walk_expr(cond);
                    if self.cfg.runtime_contracts && !contracts.is_empty() {
                        self.has_trapping = true;
                        self.purity = Purity::Impure;
                        for c in contracts {
                            self.walk_expr(&c.expr);
                        }
                    }
                    let mut loop_mods = HashSet::new();
                    collect_modified_vars(body, &mut loop_mods);
                    let mut inner_inits = block_inits.clone();
                    for m in &loop_mods {
                        inner_inits.remove(m);
                    }
                    self.loop_depth += 1;
                    self.walk_stmts(body, false, &inner_inits);
                    self.loop_depth -= 1;

                    // Analyze non-wrapping loop increments at ALL nesting depths.
                    self.analyze_while_non_wrapping_incs(cond, body, &block_inits);

                    if allow_loop_patterns
                        && self.loop_depth == 0
                        && !(self.cfg.runtime_contracts && !contracts.is_empty())
                    {
                        self.analyze_while_loop(
                            stmt.span,
                            cond,
                            contracts,
                            body,
                            &stmts[..idx],
                            &block_inits,
                            &prior_locals,
                        );
                    }
                    for m in loop_mods {
                        block_inits.remove(&m);
                    }
                }
                StmtKind::Defer(body) => {
                    self.has_defer = true;
                    self.has_free_or_unknown_call = true;
                    self.purity = Purity::Impure;
                    let empty_inits = HashMap::new();
                    self.walk_stmts(body, false, &empty_inits);
                }
                StmtKind::For {
                    pattern,
                    iter,
                    body,
                } => {
                    self.has_loops = true;
                    self.has_unbounded_loop = true;
                    if self.loop_depth > 0 {
                        self.has_nested_loops = true;
                    }
                    self.walk_expr(iter);
                    self.walk_pattern(pattern);
                    let elem_ty = if matches!(iter.kind, ExprKind::Range { .. }) {
                        Ty::Int64
                    } else {
                        match self.infer_expr_ty(iter).base_ty() {
                            Ty::Array(t) | Ty::FixedArray(t, _) => {
                                self.purity = self.purity.meet(Purity::ReadOnly);
                                (**t).clone()
                            }
                            Ty::Str | Ty::String | Ty::Bytes => {
                                self.purity = self.purity.meet(Purity::ReadOnly);
                                Ty::UInt8
                            }
                            Ty::Map(k, v) => {
                                self.purity = self.purity.meet(Purity::ReadOnly);
                                Ty::Tuple(vec![(**k).clone(), (**v).clone()])
                            }
                            _ => {
                                // Custom iterator/enumerable (`next!`/`iter`/`each`) may mutate state.
                                self.purity = Purity::Impure;
                                Ty::Unknown
                            }
                        }
                    };
                    self.bind_pattern_locals(pattern, &elem_ty);
                    let mut for_mods = HashSet::new();
                    collect_pattern_bound_vars(pattern, &mut for_mods);
                    collect_modified_vars(body, &mut for_mods);
                    let mut inner_inits = block_inits.clone();
                    for m in &for_mods {
                        inner_inits.remove(m);
                    }
                    self.loop_depth += 1;
                    self.walk_stmts(body, false, &inner_inits);
                    self.loop_depth -= 1;
                    for m in for_mods {
                        block_inits.remove(&m);
                    }
                }
                StmtKind::Proof(_) => {}
            }
        }
    }

    fn walk_pattern(&mut self, pat: &Pattern) {
        match pat {
            Pattern::Literal(e) => self.walk_expr(e),
            Pattern::Range { start, end, .. } => {
                self.walk_expr(start);
                self.walk_expr(end);
            }
            Pattern::Or(ps) | Pattern::Tuple(ps) => {
                for p in ps {
                    self.walk_pattern(p);
                }
            }
            Pattern::Variant { args, .. } => {
                for a in args {
                    self.walk_pattern(a);
                }
            }
            Pattern::Ident(n) if n != "_" => {
                if self.param_names.contains(n) {
                    self.all_mutated_params.insert(n.clone());
                }
            }
            Pattern::Wildcard | Pattern::Ident(_) => {}
        }
    }

    fn bind_pattern_locals(&mut self, pat: &Pattern, ty: &Ty) {
        match pat {
            Pattern::Ident(n) if n != "_" => {
                if self.param_names.contains(n) {
                    self.all_mutated_params.insert(n.clone());
                }
                if is_droppable_ty(ty, self.index) {
                    self.has_droppable_local = true;
                }
                self.local_types.insert(n.clone(), ty.clone());
            }
            Pattern::Tuple(ps) => {
                for (i, p) in ps.iter().enumerate() {
                    let elem = match ty {
                        Ty::Tuple(ts) => ts.get(i).cloned().unwrap_or(Ty::Unknown),
                        _ => Ty::Unknown,
                    };
                    self.bind_pattern_locals(p, &elem);
                }
            }
            Pattern::Or(ps) => {
                for p in ps {
                    self.bind_pattern_locals(p, ty);
                }
            }
            Pattern::Variant { args, .. } => {
                for a in args {
                    self.bind_pattern_locals(a, &Ty::Unknown);
                }
            }
            _ => {}
        }
    }

    fn walk_guard(&mut self, guard: &PostfixGuard) {
        match guard {
            PostfixGuard::If(e) | PostfixGuard::Unless(e) => self.walk_expr(e),
        }
    }

    fn walk_expr(&mut self, expr: &Expr) {
        let empty = HashMap::new();
        self.walk_expr_with_inits(expr, &empty);
    }

    fn walk_expr_with_inits(&mut self, expr: &Expr, inits: &HashMap<String, (Expr, Ty)>) {
        match &expr.kind {
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::Nil
            | ExprKind::Symbol(_) => {}
            ExprKind::StringLit(_) => {
                // String literal may read static rodata; keep at most ReadOnly.
                self.purity = self.purity.meet(Purity::ReadOnly);
            }
            ExprKind::InterpolatedString(parts) => {
                // Heap allocates a String!
                self.purity = Purity::Impure;
                self.has_free_or_unknown_call = true;
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.walk_expr(e);
                    }
                }
            }
            ExprKind::ArrayLit(elems) => {
                // Heap allocates an Array!
                self.purity = Purity::Impure;
                self.has_free_or_unknown_call = true;
                for e in elems {
                    self.walk_expr(e);
                }
            }
            ExprKind::Tuple(elems) => {
                for e in elems {
                    self.walk_expr(e);
                }
            }
            ExprKind::Ident(name) => {
                if name == "self" {
                    self.uses_self = true;
                }
                if !self.local_types.contains_key(name) && !self.index.const_names.contains(name) {
                    if self.index.static_names.contains(name) {
                        self.purity = self.purity.meet(Purity::ReadOnly);
                    } else if self.index.extern_methods.contains(name) || is_impure_builtin_name(name) {
                        self.purity = Purity::Impure;
                        self.has_free_or_unknown_call = true;
                        self.has_sync_or_io_call = true;
                    } else if let Some(owner) = &self.f.owner {
                        let mkey = format!("{owner}::{name}");
                        if self.index.known_fns.contains(&mkey) {
                            self.callees.insert(mkey);
                        } else if self.index.known_free_fns.contains(name) {
                            self.callees.insert(name.clone());
                        } else if !self.index.checked.structs.contains_key(name)
                            && !self.index.checked.enums.contains_key(name)
                            && !self.index.checked.traits.contains_key(name)
                            && !matches!(name.as_str(), "Math" | "Int64" | "Float64" | "String" | "Array" | "Option" | "Result")
                        {
                            self.purity = Purity::Impure;
                            self.has_free_or_unknown_call = true;
                            self.has_sync_or_io_call = true;
                        }
                    } else if self.index.known_free_fns.contains(name) {
                        self.callees.insert(name.clone());
                    } else if !self.index.checked.structs.contains_key(name)
                        && !self.index.checked.enums.contains_key(name)
                        && !self.index.checked.traits.contains_key(name)
                        && !matches!(name.as_str(), "Math" | "Int64" | "Float64" | "String" | "Array" | "Option" | "Result")
                    {
                        self.purity = Purity::Impure;
                        self.has_free_or_unknown_call = true;
                        self.has_sync_or_io_call = true;
                    }
                }
            }
            ExprKind::FieldRef(_) => {
                self.uses_self = true;
                self.purity = self.purity.meet(Purity::ReadOnly);
            }
            ExprKind::Unary { op, expr } => {
                if matches!(op, UnaryOp::Mut | UnaryOp::Take) {
                    if let Some(root) = expr_root_ident(expr) {
                        if root == "self" {
                            self.uses_self = true;
                            self.purity = Purity::Impure;
                        }
                        if !self.local_types.contains_key(root)
                            && self.index.static_names.contains(root)
                        {
                            self.purity = Purity::Impure;
                        }
                        if self.param_names.contains(root) {
                            self.all_mutated_params.insert(root.to_string());
                            if self.mut_param_idx_by_name.contains_key(root)
                                || self.borrow_params.contains(root)
                                || matches!(
                                    expr.kind,
                                    ExprKind::FieldRef(_)
                                        | ExprKind::FieldAccess { .. }
                                        | ExprKind::Index { .. }
                                )
                            {
                                self.purity = Purity::Impure;
                            }
                        }
                        if self.borrow_params.contains(root) {
                            self.mutated_params.insert(root.to_string());
                        }
                    } else if matches!(
                        expr.kind,
                        ExprKind::FieldRef(_)
                            | ExprKind::FieldAccess { .. }
                            | ExprKind::Index { .. }
                    ) {
                        self.purity = Purity::Impure;
                    }
                } else if matches!(op, UnaryOp::Neg) {
                    let ety = self.infer_expr_ty(expr);
                    if let Ty::Struct { name, .. } | Ty::Enum(name) = ety.base_ty() {
                        let mkey = format!("{name}::neg");
                        if self.index.known_fns.contains(&mkey) {
                            self.callees.insert(mkey);
                        } else {
                            self.purity = Purity::Impure;
                            self.has_free_or_unknown_call = true;
                            self.has_sync_or_io_call = true;
                        }
                    }
                }
                self.walk_expr(expr);
            }
            ExprKind::Binary { op, left, right } => {
                self.walk_expr(left);
                self.walk_expr(right);
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    let lt = self.infer_expr_ty(left);
                    if !matches!(lt.base_ty(), Ty::Float64 | Ty::Float32) {
                        self.has_trapping = true;
                    }
                }
                {
                    let lt = self.infer_expr_ty(left);
                    if let Ty::Struct { name, .. } | Ty::Enum(name) = lt.base_ty() {
                        let mname = match op {
                            BinOp::Eq | BinOp::Ne => Some("equals?"),
                            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => Some("compare"),
                            BinOp::Add => Some("add"),
                            BinOp::Sub => Some("sub"),
                            BinOp::Mul => Some("mul"),
                            BinOp::Div => Some("div"),
                            BinOp::Rem => Some("rem"),
                            BinOp::BitAnd => Some("bit_and"),
                            BinOp::BitOr => Some("bit_or"),
                            BinOp::BitXor => Some("bit_xor"),
                            BinOp::Shl => Some("shl"),
                            BinOp::Shr => Some("shr"),
                            _ => None,
                        };
                        if let Some(m) = mname {
                            let mkey = format!("{name}::{m}");
                            if self.index.known_fns.contains(&mkey) {
                                self.callees.insert(mkey);
                            } else if !matches!(lt.base_ty(), Ty::Enum(_))
                                || !matches!(op, BinOp::Eq | BinOp::Ne)
                            {
                                self.purity = Purity::Impure;
                                self.has_free_or_unknown_call = true;
                                self.has_sync_or_io_call = true;
                            }
                        }
                    }
                }
                if *op == BinOp::Shl {
                    let lt = self.infer_expr_ty(left);
                    if !is_int_ty(&lt) {
                        // Likely `String << ...` or `Array << ...` heap mutation!
                        if let Some(root) = expr_root_ident(left) {
                            if self.param_names.contains(root) {
                                self.all_mutated_params.insert(root.to_string());
                            }
                            if self.borrow_params.contains(root) {
                                self.mutated_params.insert(root.to_string());
                            }
                        }
                        self.purity = Purity::Impure;
                        self.has_free_or_unknown_call = true;
                        self.has_sync_or_io_call = true;
                    }
                } else if *op == BinOp::In {
                    if !matches!(right.kind, ExprKind::Range { .. } | ExprKind::Tuple(_)) {
                        self.purity = self.purity.meet(Purity::ReadOnly);
                        if let Ty::Struct { name, .. } = self.infer_expr_ty(right) {
                            for m in ["contains?", "has?"] {
                                let mkey = format!("{name}::{m}");
                                if self.index.known_fns.contains(&mkey) {
                                    self.callees.insert(mkey);
                                }
                            }
                        }
                    }
                } else if *op == BinOp::Add {
                    let lt = self.infer_expr_ty(left);
                    let rt = self.infer_expr_ty(right);
                    if matches!(lt.base_ty(), Ty::String | Ty::Str)
                        || matches!(rt.base_ty(), Ty::String | Ty::Str)
                    {
                        // String concatenation allocates on heap!
                        self.purity = Purity::Impure;
                        self.has_free_or_unknown_call = true;
                        self.has_sync_or_io_call = true;
                    }
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.walk_expr(s);
                }
                if let Some(e) = end {
                    self.walk_expr(e);
                }
            }
            ExprKind::Path { base, member } => {
                self.walk_expr(base);
                if let ExprKind::Ident(bname) = &base.kind {
                    if self.index.extern_libs.contains(bname) || is_impure_module_or_type(bname) {
                        self.purity = Purity::Impure;
                        self.has_free_or_unknown_call = true;
                        self.has_sync_or_io_call = true;
                    } else {
                        let key = format!("{bname}::{member}");
                        if self.index.known_fns.contains(&key) {
                            self.static_method_calls.insert(key.clone());
                            self.callees.insert(key);
                        }
                    }
                }
            }
            ExprKind::FieldAccess { base, field, .. } => {
                self.walk_expr(base);
                let bty = self.infer_expr_ty(base);
                // Taking a raw pointer view (`as_ptr`/`as_mut_ptr`/`as_cstr`) captures the address.
                if matches!(
                    field.as_str(),
                    "as_ptr" | "as_mut_ptr" | "as_cstr" | "as_raw_ptr" | "to_raw_ptr"
                ) {
                    self.has_addr_of_or_raw_ptr = true;
                    self.mark_expr_captured(base);
                }
                // C1: Paren-free mutating method call (`arr.clear!`, `m.lock!`) mutates `base`!
                if field.ends_with('!') {
                    if let Some(root) = expr_root_ident(base) {
                        if self.param_names.contains(root) {
                            self.all_mutated_params.insert(root.to_string());
                        }
                        if self.borrow_params.contains(root) {
                            self.mutated_params.insert(root.to_string());
                        }
                    }
                    if let Ty::Struct { name, .. } = &bty {
                        let mkey = format!("{name}::{field}");
                        if self.index.known_fns.contains(&mkey) {
                            self.callees.insert(mkey.clone());
                            self.record_known_call_capture_deps(&mkey, Some(base), &[]);
                            self.purity = Purity::Impure;
                            return;
                        }
                    }
                    if !is_safe_non_capturing_container_mut_method(&bty, field) {
                        self.mark_expr_captured(base);
                    }
                    self.purity = Purity::Impure;
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    return;
                }
                if let ExprKind::Ident(bname) = &base.kind {
                    if self.index.extern_libs.contains(bname) || is_impure_module_or_type(bname) {
                        self.purity = Purity::Impure;
                        self.has_free_or_unknown_call = true;
                        self.has_sync_or_io_call = true;
                        return;
                    }
                    if self.index.checked.structs.contains_key(bname) {
                        let skey = format!("{bname}::{field}");
                        if self.index.known_fns.contains(&skey) {
                            self.static_method_calls.insert(skey.clone());
                            self.callees.insert(skey);
                            return;
                        }
                    }
                }
                if is_impure_builtin_name(field) {
                    self.purity = Purity::Impure;
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    return;
                }
                if let Ty::Struct { name, .. } = &bty {
                    if self
                        .index
                        .checked
                        .structs
                        .get(name)
                        .is_some_and(|st| st.field_map.contains_key(field))
                    {
                        self.purity = self.purity.meet(Purity::ReadOnly);
                        return;
                    }
                    let mkey = format!("{name}::{field}");
                    if self.index.known_fns.contains(&mkey) {
                        self.callees.insert(mkey.clone());
                        self.record_known_call_capture_deps(&mkey, Some(base), &[]);
                        return;
                    }
                }
                if is_scalar_ty(&bty) && is_pure_math_method(field) {
                    return;
                }
                if is_builtin_readonly_aggregate_ty(&bty) && is_readonly_aggregate_method(field) {
                    self.purity = self.purity.meet(Purity::ReadOnly);
                    return;
                }
                if let Some(candidates) = self.index.methods_by_name.get(field) {
                    for c in candidates {
                        self.callees.insert(c.clone());
                    }
                    self.mark_expr_captured(base);
                    self.purity = self.purity.meet(Purity::ReadOnly);
                } else if self.index.struct_fields.contains(field) {
                    self.purity = self.purity.meet(Purity::ReadOnly);
                } else {
                    self.mark_expr_captured(base);
                    self.purity = Purity::Impure;
                }
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                for a in args {
                    self.walk_expr(&a.value);
                }
                if let Some(blk) = block {
                    for p in &blk.params {
                        if self.param_names.contains(p) {
                            self.all_mutated_params.insert(p.clone());
                        }
                    }
                    self.has_loops = true;
                    if self.loop_depth > 0 {
                        self.has_nested_loops = true;
                    }
                    self.loop_depth += 1;
                    self.walk_stmts(&blk.body, false, &HashMap::new());
                    self.loop_depth -= 1;
                }
                self.analyze_call(callee, args);
            }
            ExprKind::Index { base, index } => {
                self.walk_expr(base);
                self.walk_expr(index);
                self.has_trapping = true;
                self.purity = self.purity.meet(Purity::ReadOnly);
                if let Ty::Struct { name, .. } = self.infer_expr_ty(base).base_ty() {
                    let mut found = false;
                    for m in ["index", "get"] {
                        let mkey = format!("{name}::{m}");
                        if self.index.known_fns.contains(&mkey) {
                            self.callees.insert(mkey);
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        self.purity = Purity::Impure;
                        self.has_free_or_unknown_call = true;
                        self.has_sync_or_io_call = true;
                    }
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let allow_loops = self.loop_depth == 0;
                self.walk_if_cond(cond);
                self.walk_stmts(then_branch, allow_loops, inits);
                for (c, b) in elsifs {
                    self.walk_if_cond(c);
                    self.walk_stmts(b, allow_loops, inits);
                }
                if let Some(eb) = else_branch {
                    self.walk_stmts(eb, allow_loops, inits);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.walk_expr(scrutinee);
                let scrut_ty = self.infer_expr_ty(scrutinee);
                for arm in arms {
                    let saved_locals = self.local_types.clone();
                    self.walk_pattern(&arm.pattern);
                    self.bind_pattern_locals(&arm.pattern, &scrut_ty);
                    self.walk_stmts(&arm.body, false, inits);
                    self.local_types = saved_locals;
                }
            }
            ExprKind::OrControl { expr, fallback } => {
                self.walk_expr(expr);
                match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => self.walk_expr(e),
                    OrFallback::Block(stmts) => {
                        self.walk_stmts(stmts, false, inits);
                    }
                    OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
                }
            }
            ExprKind::Lambda {
                params,
                body,
                block_body,
                ..
            } => {
                for p in params {
                    if self.param_names.contains(p) {
                        self.all_mutated_params.insert(p.clone());
                    }
                }
                // A closure/lambda may capture & escape any referenced param or `self`.
                let pnames: Vec<String> = self.param_names.iter().cloned().collect();
                for p in &pnames {
                    if !params.contains(p)
                        && (expr_mentions_ident(body, p)
                            || block_body
                                .as_deref()
                                .is_some_and(|ss| ss.iter().any(|s| stmt_mentions_ident(s, p))))
                    {
                        self.captured_params.insert(p.clone());
                    }
                }
                if self.f.owner.is_some()
                    && (expr_mentions_self(body)
                        || block_body
                            .as_deref()
                            .is_some_and(|ss| ss.iter().any(stmt_mentions_self)))
                {
                    self.self_captured = true;
                }
                self.walk_expr(body);
                if let Some(stmts) = block_body {
                    self.walk_stmts(stmts, false, &HashMap::new());
                }
            }
            ExprKind::TrustedBlock { body, .. } => {
                self.has_trusted = true;
                self.has_free_or_unknown_call = true;
                self.has_sync_or_io_call = true;
                self.purity = Purity::Impure;
                self.mark_all_captured();
                self.walk_stmts(body, false, &HashMap::new());
            }
            ExprKind::SaturatingBlock { body } | ExprKind::FastMathBlock { body } => {
                self.walk_stmts(body, false, inits);
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    self.walk_stmts(&arm.body, false, inits);
                }
                self.walk_stmts(fallback, false, inits);
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                for arm in arms {
                    self.walk_stmts(&arm.body, false, inits);
                }
                self.walk_stmts(fallback, false, inits);
            }
            ExprKind::Forall { domain, body, .. } => {
                self.walk_expr(domain);
                self.walk_expr(body);
            }
            ExprKind::StructUpdate { base, updates } => {
                self.walk_expr(base);
                for (_, v) in updates {
                    self.walk_expr(v);
                }
                let bty = self.infer_expr_ty(base);
                if is_droppable_ty(&bty, self.index) {
                    // Cloning non-Copy fields (e.g. String) allocates on heap.
                    self.purity = Purity::Impure;
                    self.has_droppable_local = true;
                    self.has_free_or_unknown_call = true;
                } else {
                    self.purity = self.purity.meet(Purity::ReadOnly);
                }
            }
            ExprKind::MapLit(entries) => {
                self.purity = Purity::Impure;
                self.has_droppable_local = true;
                self.has_free_or_unknown_call = true;
                for (k, v) in entries {
                    self.walk_expr(k);
                    self.walk_expr(v);
                }
            }
            ExprKind::Yield(args) => {
                self.purity = Purity::Impure;
                for a in args {
                    self.walk_expr(a);
                }
            }
            ExprKind::Spread(inner) => {
                self.purity = self.purity.meet(Purity::ReadOnly);
                self.walk_expr(inner);
            }
            ExprKind::InlineAsm(asm) => {
                // Inline assembly can have arbitrary side effects, synchronization, and memory accesses.
                self.purity = Purity::Impure;
                self.has_sync_or_io_call = true;
                for op in &asm.operands {
                    if let AsmOperand::In { expr, .. } = op {
                        self.mark_expr_captured(expr);
                        self.walk_expr(expr);
                    }
                }
            }
            ExprKind::MethodRef { receiver, method } => {
                self.mark_expr_captured(receiver);
                if let Some(candidates) = self.index.methods_by_name.get(method) {
                    for c in candidates {
                        self.aliased_entities.push(AliasEntity::SelfPtr(c.clone()));
                        if let Some(muts) = self.index.fn_mut_param_indices.get(c) {
                            for &(p_idx, _) in muts {
                                self.aliased_entities
                                    .push(AliasEntity::MutParam(c.clone(), p_idx));
                            }
                        }
                    }
                }
                self.walk_expr(receiver);
            }
        }
    }

    fn walk_if_cond(&mut self, cond: &IfCond) {
        match cond {
            IfCond::Expr(e) => self.walk_expr(e),
            IfCond::Binding { pattern, value } => {
                self.walk_pattern(pattern);
                self.walk_expr(value);
            }
        }
    }
}
