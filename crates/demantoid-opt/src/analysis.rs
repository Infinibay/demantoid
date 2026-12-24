use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::{CheckedProgram, Ty};

use crate::config::{OptConfig, OptLevel, OptStats};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Purity {
    Pure,
    ReadOnly,
    #[default]
    Impure,
}

impl Purity {
    fn meet(self, other: Self) -> Self {
        match (self, other) {
            (Self::Impure, _) | (_, Self::Impure) => Self::Impure,
            (Self::ReadOnly, _) | (_, Self::ReadOnly) => Self::ReadOnly,
            (Self::Pure, Self::Pure) => Self::Pure,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InlineHint {
    #[default]
    Normal,
    InlineHint,
    AlwaysInline,
    Cold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReductionOp {
    AddI64,
    MulI64,
    AddF64,
    MulF64,
}

#[derive(Debug, Clone)]
pub struct ParallelLoopInfo {
    pub loop_span: Span,
    pub induction_var: String,
    pub start_expr: Expr,
    pub end_expr: Expr,
    pub reduction_var: String,
    pub reduction_op: ReductionOp,
    pub rhs_expr: Expr,
}

/// Closed integer interval `[min, max]` (clamped to the integer type's domain) plus
/// optional single excluded values (`x != c`), used for LLVM 23 `range(iN lo, hi)`
/// attributes, proven `nsw`/`nuw` arithmetic, and refinement-aware dead-branch elision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntRangeBound {
    pub bits: u32,
    pub is_unsigned: bool,
    pub min: i128,
    pub max: i128,
    pub excluded: Vec<i128>,
}

impl IntRangeBound {
    pub fn type_min_for(bits: u32, is_unsigned: bool) -> i128 {
        let bits = bits.clamp(1, 127);
        if is_unsigned {
            0
        } else {
            -(1i128 << (bits - 1))
        }
    }

    pub fn type_max_for(bits: u32, is_unsigned: bool) -> i128 {
        let bits = bits.clamp(1, 127);
        if is_unsigned {
            (1i128 << bits) - 1
        } else {
            (1i128 << (bits - 1)) - 1
        }
    }

    pub fn full(bits: u32, is_unsigned: bool) -> Self {
        Self {
            bits,
            is_unsigned,
            min: Self::type_min_for(bits, is_unsigned),
            max: Self::type_max_for(bits, is_unsigned),
            excluded: Vec::new(),
        }
    }

    pub fn exact(bits: u32, is_unsigned: bool, val: i128) -> Self {
        let tmin = Self::type_min_for(bits, is_unsigned);
        let tmax = Self::type_max_for(bits, is_unsigned);
        if val < tmin || val > tmax {
            Self {
                bits,
                is_unsigned,
                min: 1,
                max: 0,
                excluded: Vec::new(),
            }
        } else {
            Self {
                bits,
                is_unsigned,
                min: val,
                max: val,
                excluded: Vec::new(),
            }
        }
    }

    pub fn from_ty(ty: &Ty) -> Option<Self> {
        match ty.base_ty() {
            Ty::Int8 => Some(Self::full(8, false)),
            Ty::Int16 => Some(Self::full(16, false)),
            Ty::Int32 => Some(Self::full(32, false)),
            Ty::Int64 => Some(Self::full(64, false)),
            Ty::UInt8 => Some(Self::full(8, true)),
            Ty::UInt16 => Some(Self::full(16, true)),
            Ty::UInt32 => Some(Self::full(32, true)),
            Ty::UInt64 => Some(Self::full(64, true)),
            _ => None,
        }
    }

    pub fn type_min(&self) -> i128 {
        Self::type_min_for(self.bits, self.is_unsigned)
    }

    pub fn type_max(&self) -> i128 {
        Self::type_max_for(self.bits, self.is_unsigned)
    }

    pub fn is_empty(&self) -> bool {
        self.min > self.max
    }

    pub fn is_full(&self) -> bool {
        self.min == self.type_min() && self.max == self.type_max() && self.excluded.is_empty()
    }

    pub fn is_tighter_than_full(&self) -> bool {
        !self.is_empty() && !self.is_full()
    }

    pub fn normalize(&mut self) {
        if self.is_empty() {
            self.excluded.clear();
            return;
        }
        loop {
            let mut changed = false;
            if self.excluded.contains(&self.min) {
                self.min = self.min.saturating_add(1);
                changed = true;
            }
            if self.min <= self.max && self.excluded.contains(&self.max) {
                self.max = self.max.saturating_sub(1);
                changed = true;
            }
            if !changed || self.is_empty() {
                break;
            }
        }
        let (lo, hi) = (self.min, self.max);
        self.excluded.retain(|&v| v > lo && v < hi);
        self.excluded.sort_unstable();
        self.excluded.dedup();
    }

    pub fn apply_cmp(&mut self, op: BinOp, c: i128) {
        match op {
            BinOp::Eq => {
                self.min = self.min.max(c);
                self.max = self.max.min(c);
            }
            BinOp::Ge => {
                self.min = self.min.max(c);
            }
            BinOp::Gt => {
                self.min = self.min.max(c.saturating_add(1));
            }
            BinOp::Le => {
                self.max = self.max.min(c);
            }
            BinOp::Lt => {
                self.max = self.max.min(c.saturating_sub(1));
            }
            BinOp::Ne if c >= self.min && c <= self.max && !self.excluded.contains(&c) => {
                self.excluded.push(c);
            }
            _ => {}
        }
        self.normalize();
    }

    pub fn intersect(&mut self, other: &Self) {
        if self.bits != other.bits || self.is_unsigned != other.is_unsigned {
            return;
        }
        self.min = self.min.max(other.min);
        self.max = self.max.min(other.max);
        for &e in &other.excluded {
            if !self.excluded.contains(&e) {
                self.excluded.push(e);
            }
        }
        self.normalize();
    }

    /// Converts this bound into a 100% sound, LLVM 23-valid half-open modular range
    /// `(bits, lo_signed, hi_signed)` for `range(iN lo, hi)`.
    /// Guarantees `lo_signed != hi_signed` (never empty, never full set).
    pub fn to_llvm_range(&self) -> Option<(u32, i64, i64)> {
        if !matches!(self.bits, 8 | 16 | 32 | 64) || self.is_empty() || self.is_full() {
            return None;
        }
        let tmin = self.type_min();
        let tmax = self.type_max();
        let mask: u64 = if self.bits == 64 {
            u64::MAX
        } else {
            (1u64 << self.bits) - 1
        };
        let sign_ext = |v: u64| -> i64 {
            let masked = v & mask;
            match self.bits {
                8 => (masked as u8 as i8) as i64,
                16 => (masked as u16 as i16) as i64,
                32 => (masked as u32 as i32) as i64,
                64 => masked as i64,
                _ => unreachable!(),
            }
        };

        if self.min > tmin || self.max < tmax {
            // Strictly smaller contiguous sub-interval [min, max] -> modular [min, max + 1).
            let lo = sign_ext((self.min as i64 as u64) & mask);
            let hi = sign_ext(((self.max.wrapping_add(1)) as i64 as u64) & mask);
            if lo == hi {
                return None;
            }
            return Some((self.bits, lo, hi));
        }

        // Full interval with single excluded value `c` (`x != c`): modular [c + 1, c).
        if let Some(&c) = self.excluded.first() {
            if c >= tmin && c <= tmax {
                let lo = sign_ext(((c.wrapping_add(1)) as i64 as u64) & mask);
                let hi = sign_ext((c as i64 as u64) & mask);
                if lo != hi {
                    return Some((self.bits, lo, hi));
                }
            }
        }
        None
    }

    /// Statically evaluates `var <op> c` ONLY when 100% proved true or 100% proved false
    /// across every element in `[min, max] \ excluded`.
    pub fn eval_cmp_const(&self, op: BinOp, c: i128) -> Option<bool> {
        if self.is_empty() {
            return None;
        }
        match op {
            BinOp::Gt => {
                if self.min > c {
                    Some(true)
                } else if self.max <= c {
                    Some(false)
                } else {
                    None
                }
            }
            BinOp::Ge => {
                if self.min >= c {
                    Some(true)
                } else if self.max < c {
                    Some(false)
                } else {
                    None
                }
            }
            BinOp::Lt => {
                if self.max < c {
                    Some(true)
                } else if self.min >= c {
                    Some(false)
                } else {
                    None
                }
            }
            BinOp::Le => {
                if self.max <= c {
                    Some(true)
                } else if self.min > c {
                    Some(false)
                } else {
                    None
                }
            }
            BinOp::Eq => {
                if self.min == c && self.max == c && !self.excluded.contains(&c) {
                    Some(true)
                } else if c < self.min || c > self.max || self.excluded.contains(&c) {
                    Some(false)
                } else {
                    None
                }
            }
            BinOp::Ne => {
                if c < self.min || c > self.max || self.excluded.contains(&c) {
                    Some(true)
                } else if self.min == c && self.max == c && !self.excluded.contains(&c) {
                    Some(false)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Returns `(nsw, nuw)` proving whether `self + rhs` cannot overflow in signed/unsigned arithmetic.
    pub fn add_no_overflow(&self, rhs: &Self) -> (bool, bool) {
        if self.is_empty() || rhs.is_empty() || self.bits != rhs.bits || self.is_unsigned != rhs.is_unsigned {
            return (false, false);
        }
        let lo = self.min.saturating_add(rhs.min);
        let hi = self.max.saturating_add(rhs.max);
        let smin = Self::type_min_for(self.bits, false);
        let smax = Self::type_max_for(self.bits, false);
        let umax = Self::type_max_for(self.bits, true);
        let nsw = !self.is_unsigned && lo >= smin && hi <= smax;
        let nuw = self.min >= 0 && rhs.min >= 0 && lo >= 0 && hi <= umax;
        (nsw, nuw)
    }

    /// Returns `(nsw, nuw)` proving whether `self - rhs` cannot overflow in signed/unsigned arithmetic.
    pub fn sub_no_overflow(&self, rhs: &Self) -> (bool, bool) {
        if self.is_empty() || rhs.is_empty() || self.bits != rhs.bits || self.is_unsigned != rhs.is_unsigned {
            return (false, false);
        }
        let lo = self.min.saturating_sub(rhs.max);
        let hi = self.max.saturating_sub(rhs.min);
        let smin = Self::type_min_for(self.bits, false);
        let smax = Self::type_max_for(self.bits, false);
        let umax = Self::type_max_for(self.bits, true);
        let nsw = !self.is_unsigned && lo >= smin && hi <= smax;
        let nuw = self.min >= 0 && rhs.min >= 0 && lo >= 0 && hi <= umax;
        (nsw, nuw)
    }

    /// Returns `(nsw, nuw)` proving whether `self * rhs` cannot overflow in signed/unsigned arithmetic.
    pub fn mul_no_overflow(&self, rhs: &Self) -> (bool, bool) {
        if self.is_empty() || rhs.is_empty() || self.bits != rhs.bits || self.is_unsigned != rhs.is_unsigned {
            return (false, false);
        }
        let corners = [
            self.min.checked_mul(rhs.min),
            self.min.checked_mul(rhs.max),
            self.max.checked_mul(rhs.min),
            self.max.checked_mul(rhs.max),
        ];
        let mut lo = i128::MAX;
        let mut hi = i128::MIN;
        for c in corners {
            let Some(v) = c else {
                return (false, false);
            };
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let smin = Self::type_min_for(self.bits, false);
        let smax = Self::type_max_for(self.bits, false);
        let umax = Self::type_max_for(self.bits, true);
        let nsw = !self.is_unsigned && lo >= smin && hi <= smax;
        let nuw = self.min >= 0 && rhs.min >= 0 && lo >= 0 && hi <= umax;
        (nsw, nuw)
    }
}

/// Coarse receiver kind used by `is_safe_assume_expr` so `FieldAccess` ONLY permits
/// real struct data field reads or safe built-in aggregate length/empty getters — NEVER
/// paren-free 0-arg method calls like `opt.unwrap` or `s.trapping_method`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssumeBaseTy {
    Struct(String),
    AggregateWithLen,
    Other,
}

impl AssumeBaseTy {
    pub fn from_ty(ty: &Ty) -> Self {
        match ty.base_ty() {
            Ty::Struct { name, .. } => Self::Struct(name.clone()),
            Ty::Array(_)
            | Ty::FixedArray(_, _)
            | Ty::Str
            | Ty::String
            | Ty::Bytes => Self::AggregateWithLen,
            _ => Self::Other,
        }
    }
}

/// Verified callee postcondition facts (`ensures` & refined return bounds) safe for
/// call-site `@llvm.assume` and `range(...)` optimization.
#[derive(Debug, Clone)]
pub struct CalleeEnsuresFact {
    pub ret_binding: String,
    pub param_names: Vec<(ParamMode, String)>,
    pub ensures_exprs: Vec<Expr>,
    pub ret_bound: Option<IntRangeBound>,
    pub is_extern_spec: bool,
}

#[derive(Debug, Clone, Default)]
pub struct FnOptInfo {
    pub purity: Purity,
    pub will_return: bool,
    pub is_verified: bool,
    pub is_no_alloc: bool,
    pub is_nofree: bool,
    pub is_nosync: bool,
    pub self_nonnull: bool,
    pub self_noalias: bool,
    pub self_non_capturing: bool,
    pub inline_hint: InlineHint,
    pub tail_recursive: bool,
    pub readonly_params: HashSet<String>,
    pub noalias_mut_params: HashSet<String>,
    pub non_capturing_params: HashSet<String>,
    pub mutated_params: HashSet<String>,
    pub param_bounds: HashMap<String, IntRangeBound>,
    pub ret_bound: Option<IntRangeBound>,
    pub param_refinements: Vec<(String, Expr)>,
    pub can_internalize: bool,
    pub stack_promoted_arrays: HashMap<String, usize>,
}

impl FnOptInfo {
    /// Returns `true` if parameter `name` is proven never to have its address captured.
    pub fn is_param_non_capturing(&self, name: &str) -> bool {
        self.non_capturing_params.contains(name)
    }

    /// Returns `true` if `mut` parameter `name` is proven non-aliasing.
    pub fn is_mut_param_noalias(&self, name: &str) -> bool {
        self.noalias_mut_params.contains(name)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProgramAnalysis {
    pub fn_info: HashMap<String, FnOptInfo>,
    pub copy_mono_fn_info: HashMap<String, FnOptInfo>,
    pub vectorizable_loops: HashSet<Span>,
    pub verified_bounded_while_loops: HashSet<Span>,
    pub non_wrapping_inc_spans: HashSet<Span>,
    pub parallel_loops: HashMap<Span, ParallelLoopInfo>,
    pub struct_invariants: HashMap<String, Vec<Expr>>,
    pub struct_field_types: HashMap<String, HashMap<String, AssumeBaseTy>>,
    pub struct_field_bounds: HashMap<(String, String), IntRangeBound>,
    pub type_refinements: HashMap<String, Expr>,
    pub callee_ensures: HashMap<String, CalleeEnsuresFact>,
    pub extern_ensures: HashMap<(String, String), CalleeEnsuresFact>,
    pub spec_fns: HashSet<String>,
}

struct CollectedFn<'a> {
    key: String,
    owner: Option<String>,
    no_alloc: bool,
    is_generic: bool,
    decl: &'a FnDecl,
}

struct SharedIndex<'a> {
    checked: &'a CheckedProgram,
    known_fns: HashSet<String>,
    known_free_fns: HashSet<String>,
    methods_by_name: HashMap<String, Vec<String>>,
    struct_fields: HashSet<String>,
    struct_field_types: HashMap<String, HashMap<String, AssumeBaseTy>>,
    const_names: HashSet<String>,
    const_vals: HashMap<String, i128>,
    type_refinements: HashMap<String, (TypeExpr, Expr)>,
    spec_fns: HashSet<String>,
    extern_libs: HashSet<String>,
    extern_methods: HashSet<String>,
    droppable_types: HashSet<String>,
    fn_param_names: HashMap<String, Vec<String>>,
    fn_param_modes: HashMap<String, Vec<(ParamMode, String)>>,
    fn_mut_param_indices: HashMap<String, Vec<(usize, String)>>,
}

struct CandidateVecLoop {
    span: Span,
    callees: Vec<String>,
    is_verified_bounded: bool,
}

struct CandidateParLoop {
    span: Span,
    info: ParallelLoopInfo,
    callees: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum CaptureEntity {
    SelfPtr,
    Param(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum AliasEntity {
    SelfPtr(String),
    MutParam(String, usize),
}

struct LocalFnAnalysis {
    key: String,
    owner: Option<String>,
    fn_name: String,
    is_main: bool,
    is_total: bool,
    is_verified: bool,
    is_no_alloc: bool,
    local_purity: Purity,
    local_nofree: bool,
    local_nosync: bool,
    copy_mono_local: Option<(Purity, bool, bool, bool, HashSet<String>, bool)>,
    uses_self: bool,
    static_method_calls: HashSet<String>,
    callees: HashSet<String>,
    stmt_count: usize,
    has_loops: bool,
    has_unbounded_loop: bool,
    has_nested_loops: bool,
    has_trusted: bool,
    has_addr_of_or_raw_ptr: bool,
    has_uses_param: bool,
    has_trapping_or_contracts: bool,
    tail_recursive: bool,
    all_param_names: Vec<String>,
    readonly_params: HashSet<String>,
    borrow_readonly_deps: Vec<(String, String, String)>,
    captured_params: HashSet<String>,
    self_captured: bool,
    capture_deps: Vec<(CaptureEntity, String, CaptureEntity)>,
    mut_params: Vec<(usize, String)>,
    mutated_params: HashSet<String>,
    param_bounds: HashMap<String, IntRangeBound>,
    ret_bound: Option<IntRangeBound>,
    param_refinements: Vec<(String, Expr)>,
    callee_ensures: Option<CalleeEnsuresFact>,
    aliased_entities: Vec<AliasEntity>,
    alias_edges: Vec<(AliasEntity, AliasEntity)>,
    vectorizable_loops: Vec<CandidateVecLoop>,
    parallel_loops: Vec<CandidateParLoop>,
    non_wrapping_inc_spans: Vec<Span>,
}

pub fn analyze_program(
    checked: &CheckedProgram,
    cfg: &OptConfig,
    stats: &mut OptStats,
) -> ProgramAnalysis {
    let mut all_fns: Vec<CollectedFn<'_>> = Vec::new();
    let mut const_names: HashSet<String> = HashSet::new();
    let mut const_vals_opt: HashMap<String, Option<i128>> = HashMap::new();
    let mut type_refinements: HashMap<String, (TypeExpr, Expr)> = HashMap::new();
    let mut spec_fns: HashSet<String> = HashSet::new();
    let mut raw_struct_invs: HashMap<String, Vec<Expr>> = HashMap::new();
    let mut extern_specs: Vec<&ExternSpecDecl> = Vec::new();
    let mut extern_libs: HashSet<String> = HashSet::new();
    let mut extern_methods: HashSet<String> = HashSet::new();

    for prog in checked
        .imported_programs
        .iter()
        .chain(std::iter::once(&checked.program))
    {
        let prog_no_alloc = checked.no_alloc
            || prog
                .directives
                .iter()
                .any(|d| matches!(d, Directive::NoAlloc { .. }));
        collect_program_items(
            &prog.items,
            prog_no_alloc,
            &mut all_fns,
            &mut const_names,
            &mut const_vals_opt,
            &mut type_refinements,
            &mut spec_fns,
            &mut raw_struct_invs,
            &mut extern_specs,
            &mut extern_libs,
            &mut extern_methods,
        );
    }
    let const_vals: HashMap<String, i128> = const_vals_opt
        .into_iter()
        .filter_map(|(k, v)| v.map(|val| (k, val)))
        .collect();

    // Resolve chained type alias refinements (e.g. `type A = PositiveU64`).
    let alias_keys: Vec<String> = type_refinements.keys().cloned().collect();
    for _ in 0..alias_keys.len().min(8) {
        let mut changed = false;
        let snapshot = type_refinements.clone();
        for (name, (target, _)) in &snapshot {
            let tname = type_expr_name(target);
            if let Some((_, parent_ref)) = snapshot.get(&tname) {
                if let Some((cur_target, cur_ref)) = type_refinements.get_mut(name) {
                    let combined = Expr {
                        kind: ExprKind::Binary {
                            op: BinOp::And,
                            left: Box::new(parent_ref.clone()),
                            right: Box::new(cur_ref.clone()),
                        },
                        span: cur_ref.span,
                    };
                    if let Some((parent_target, _)) = snapshot.get(&tname) {
                        *cur_target = parent_target.clone();
                    }
                    *cur_ref = combined;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }

    // Deduplicate by key keeping the last definition (matches codegen/typeck override semantics).
    let mut dedup_idx: HashMap<String, usize> = HashMap::new();
    for (idx, f) in all_fns.iter().enumerate() {
        dedup_idx.insert(f.key.clone(), idx);
    }
    let collected: Vec<CollectedFn<'_>> = all_fns
        .into_iter()
        .enumerate()
        .filter(|(idx, f)| dedup_idx.get(&f.key) == Some(idx))
        .map(|(_, f)| f)
        .collect();

    let mut known_fns = HashSet::new();
    let mut known_free_fns = HashSet::new();
    let mut methods_by_name: HashMap<String, Vec<String>> = HashMap::new();
    let mut fn_param_names: HashMap<String, Vec<String>> = HashMap::new();
    let mut fn_param_modes: HashMap<String, Vec<(ParamMode, String)>> = HashMap::new();
    let mut fn_mut_param_indices: HashMap<String, Vec<(usize, String)>> = HashMap::new();

    for f in &collected {
        if f.decl.modifiers.is_spec {
            spec_fns.insert(f.decl.name.clone());
            spec_fns.insert(f.key.clone());
        }
        known_fns.insert(f.key.clone());
        if f.owner.is_none() {
            known_free_fns.insert(f.decl.name.clone());
        } else {
            methods_by_name
                .entry(f.decl.name.clone())
                .or_default()
                .push(f.key.clone());
        }
        let mut reg_idx = 0usize;
        let mut pnames = Vec::new();
        let mut pmodes = Vec::new();
        let mut muts = Vec::new();
        for p in &f.decl.params {
            if let Param::Regular { mode, name, .. } = p {
                pnames.push(name.clone());
                pmodes.push((*mode, name.clone()));
                if *mode == ParamMode::Mut {
                    muts.push((reg_idx, name.clone()));
                }
                reg_idx += 1;
            }
        }
        fn_param_names.insert(f.key.clone(), pnames);
        fn_param_modes.insert(f.key.clone(), pmodes);
        if !muts.is_empty() {
            fn_mut_param_indices.insert(f.key.clone(), muts);
        }
    }

    let mut struct_fields = HashSet::new();
    let mut struct_field_types: HashMap<String, HashMap<String, AssumeBaseTy>> = HashMap::new();
    let mut droppable_types = HashSet::new();
    for (sname, sinfo) in &checked.structs {
        let mut fm = HashMap::new();
        for (fname, fty, _) in &sinfo.fields {
            struct_fields.insert(fname.clone());
            fm.insert(fname.clone(), AssumeBaseTy::from_ty(fty));
        }
        struct_field_types.insert(sname.clone(), fm);
        if !sinfo.is_view
            && (checked
                .trait_impls
                .get(sname)
                .is_some_and(|trs| trs.contains("Drop"))
                || checked
                    .methods
                    .contains_key(&(sname.clone(), "drop!".to_string()))
                || sinfo.fields.iter().any(|(_, ty, _)| !ty.is_copy()))
        {
            droppable_types.insert(sname.clone());
        }
    }

    // Filter struct invariants to safe, non-trapping, non-spec, non-forall clauses.
    let mut struct_invariants: HashMap<String, Vec<Expr>> = HashMap::new();
    for (sname, invs) in raw_struct_invs {
        let mut allowed_types = HashMap::new();
        allowed_types.insert("self".to_string(), AssumeBaseTy::Struct(sname.clone()));
        let mut safe_invs = Vec::new();
        for inv in &invs {
            for part in split_conjunctions(inv) {
                if is_safe_assume_expr(
                    part,
                    &allowed_types,
                    &struct_field_types,
                    &const_names,
                    &spec_fns,
                ) {
                    safe_invs.push(part.clone());
                }
            }
        }
        if !safe_invs.is_empty() {
            struct_invariants.insert(sname, safe_invs);
        }
    }

    // Extract safe `extern_spec` postconditions and return bounds.
    let mut extern_ensures: HashMap<(String, String), CalleeEnsuresFact> = HashMap::new();
    for es in extern_specs {
        for m in &es.methods {
            if let Some(fact) = extract_callee_ensures_fact(
                m,
                true,
                checked,
                &type_refinements,
                &struct_field_types,
                &const_names,
                &const_vals,
                &spec_fns,
            ) {
                extern_ensures.insert((es.lib_name.clone(), m.name.clone()), fact);
            }
        }
    }

    let index = SharedIndex {
        checked,
        known_fns,
        known_free_fns,
        methods_by_name,
        struct_fields,
        struct_field_types,
        const_names,
        const_vals,
        type_refinements,
        spec_fns,
        extern_libs,
        extern_methods,
        droppable_types,
        fn_param_names,
        fn_param_modes,
        fn_mut_param_indices,
    };

    // Analyze functions in parallel when total functions >= 16.
    let locals: Vec<LocalFnAnalysis> = if collected.len() >= 16 {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(collected.len());
        let chunk_size = collected.len().div_ceil(threads);
        let mut results: Vec<Vec<LocalFnAnalysis>> = Vec::with_capacity(threads);
        std::thread::scope(|s| {
            let mut handles = Vec::new();
            for chunk in collected.chunks(chunk_size) {
                let idx_ref = &index;
                handles.push(s.spawn(move || {
                    chunk
                        .iter()
                        .map(|f| analyze_single_fn(f, idx_ref, cfg))
                        .collect::<Vec<_>>()
                }));
            }
            for h in handles {
                results.push(h.join().expect("analysis worker panicked"));
            }
        });
        results.into_iter().flatten().collect()
    } else {
        collected
            .iter()
            .map(|f| analyze_single_fn(f, &index, cfg))
            .collect()
    };

    // Build global purity map via bottom-up fixed-point iteration.
    let mut purity_map: HashMap<String, Purity> = HashMap::with_capacity(locals.len());
    let mut call_graph: HashMap<String, &HashSet<String>> = HashMap::with_capacity(locals.len());
    let mut static_called_methods: HashSet<String> = HashSet::new();
    for l in &locals {
        purity_map.insert(l.key.clone(), l.local_purity);
        call_graph.insert(l.key.clone(), &l.callees);
        static_called_methods.extend(l.static_method_calls.iter().cloned());
    }

    loop {
        let mut changed = false;
        for l in &locals {
            let mut cur = purity_map[&l.key];
            if cur == Purity::Impure {
                continue;
            }
            for callee in &l.callees {
                let cp = purity_map.get(callee).copied().unwrap_or(Purity::Impure);
                let next = cur.meet(cp);
                if next != cur {
                    cur = next;
                }
            }
            if cur != purity_map[&l.key] {
                purity_map.insert(l.key.clone(), cur);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // Detect recursive functions (can reach themselves in the call graph).
    let mut recursive_fns: HashSet<String> = HashSet::new();
    for l in &locals {
        if can_reach(&l.key, &l.key, &call_graph) {
            recursive_fns.insert(l.key.clone());
        }
    }

    // Compute will_return via fixed-point iteration.
    let mut will_return_map: HashMap<String, bool> = HashMap::with_capacity(locals.len());
    for l in &locals {
        let p = purity_map[&l.key];
        // H10: Never trust `total` on `trusted` functions (verifier skips their bodies).
        let base_wr = if l.is_total && !l.has_trusted {
            true
        } else {
            matches!(p, Purity::Pure | Purity::ReadOnly)
                && !recursive_fns.contains(&l.key)
                && !l.has_unbounded_loop
                && !l.has_trusted
                && !l.has_trapping_or_contracts
        };
        will_return_map.insert(l.key.clone(), base_wr);
    }

    loop {
        let mut changed = false;
        for l in &locals {
            if (l.is_total && !l.has_trusted) || !will_return_map[&l.key] {
                continue;
            }
            for callee in &l.callees {
                if !will_return_map.get(callee).copied().unwrap_or(false) {
                    will_return_map.insert(l.key.clone(), false);
                    changed = true;
                    break;
                }
            }
        }
        if !changed {
            break;
        }
    }

    // Compute `nofree` and `nosync` via call-graph fixed-point iteration.
    let mut nofree_map: HashMap<String, bool> = HashMap::with_capacity(locals.len());
    let mut nosync_map: HashMap<String, bool> = HashMap::with_capacity(locals.len());
    for l in &locals {
        // C2: Never override `local_nofree == false` back to `true` (e.g. `Take` droppable params
        // or `impl Drop` values may call `free()` even in otherwise ReadOnly functions!).
        let base_nofree = l.local_nofree;
        let base_nosync = l.local_nosync
            && l.parallel_loops.is_empty()
            && !l.has_trusted;
        nofree_map.insert(l.key.clone(), base_nofree);
        nosync_map.insert(l.key.clone(), base_nosync);
    }
    loop {
        let mut changed = false;
        for l in &locals {
            if nofree_map[&l.key] {
                for callee in &l.callees {
                    if !nofree_map.get(callee).copied().unwrap_or(false) {
                        nofree_map.insert(l.key.clone(), false);
                        changed = true;
                        break;
                    }
                }
            }
            if nosync_map[&l.key] {
                for callee in &l.callees {
                    if !nosync_map.get(callee).copied().unwrap_or(false) {
                        nosync_map.insert(l.key.clone(), false);
                        changed = true;
                        break;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    // Aggregate call-site aliasing violations across the whole program (both `mut` params
    // and `%self`), and propagate aliasing transitively through forwarding calls.
    let mut aliased_entities: HashSet<AliasEntity> = HashSet::new();
    let mut alias_edges: Vec<(AliasEntity, AliasEntity)> = Vec::new();
    for l in &locals {
        for ent in &l.aliased_entities {
            aliased_entities.insert(ent.clone());
        }
        alias_edges.extend(l.alias_edges.iter().cloned());
    }
    loop {
        let mut changed = false;
        for (src, dst) in &alias_edges {
            if aliased_entities.contains(src) && aliased_entities.insert(dst.clone()) {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // Interprocedural fixed-point for `non_capturing_params` & `self_non_capturing`:
    // a param or `%self` passed to a known Demantoid callee stays non-capturing iff
    // the callee's corresponding param or `%self` is also non-capturing.
    let mut non_cap_map: HashMap<String, HashSet<CaptureEntity>> =
        HashMap::with_capacity(locals.len());
    for l in &locals {
        let mut set = HashSet::new();
        for p in &l.all_param_names {
            if !l.captured_params.contains(p) {
                set.insert(CaptureEntity::Param(p.clone()));
            }
        }
        if l.owner.is_some() && !l.self_captured {
            set.insert(CaptureEntity::SelfPtr);
        }
        non_cap_map.insert(l.key.clone(), set);
    }
    loop {
        let mut changed = false;
        for l in &locals {
            for (caller_ent, callee_key, callee_ent) in &l.capture_deps {
                let callee_nc = non_cap_map
                    .get(callee_key)
                    .is_some_and(|s| s.contains(callee_ent));
                if !callee_nc {
                    if let Some(caller_set) = non_cap_map.get_mut(&l.key) {
                        if caller_set.remove(caller_ent) {
                            changed = true;
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    // Interprocedural fixed-point for `readonly_params`: a borrowed parameter passed
    // to a known Demantoid function's `ParamMode::Borrow` parameter stays `readonly`
    // iff the callee's corresponding parameter is also `readonly`.
    let mut readonly_map: HashMap<String, HashSet<String>> = locals
        .iter()
        .map(|l| (l.key.clone(), l.readonly_params.clone()))
        .collect();
    loop {
        let mut changed = false;
        for l in &locals {
            for (caller_p, callee_key, callee_p) in &l.borrow_readonly_deps {
                let callee_is_ro = readonly_map
                    .get(callee_key)
                    .is_some_and(|s| s.contains(callee_p));
                if !callee_is_ro {
                    if let Some(caller_ro) = readonly_map.get_mut(&l.key) {
                        if caller_ro.remove(caller_p) {
                            changed = true;
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    // Extract constant integer bounds on struct fields from refined field types and struct invariants.
    let mut struct_field_bounds: HashMap<(String, String), IntRangeBound> = HashMap::new();
    for prog in checked
        .imported_programs
        .iter()
        .chain(std::iter::once(&checked.program))
    {
        collect_struct_field_bounds(
            &prog.items,
            &checked.type_aliases,
            &index.type_refinements,
            &index.const_vals,
            &mut struct_field_bounds,
        );
    }

    // Finalize ProgramAnalysis & stats.
    let mut analysis = ProgramAnalysis {
        struct_invariants,
        struct_field_types: index.struct_field_types.clone(),
        struct_field_bounds,
        type_refinements: index
            .type_refinements
            .iter()
            .map(|(k, (_, e))| (k.clone(), e.clone()))
            .collect(),
        extern_ensures,
        spec_fns: index.spec_fns.clone(),
        ..Default::default()
    };
    let allow_internalize = cfg.level != OptLevel::O0;

    for l in locals {
        let purity = purity_map[&l.key];
        let will_return = will_return_map[&l.key];
        let is_nofree = nofree_map[&l.key];
        let is_nosync = nosync_map[&l.key];
        let is_rec = recursive_fns.contains(&l.key);

        let inline_hint = if l.is_main || cfg.level == OptLevel::O0 {
            InlineHint::Normal
        } else if cfg.level.is_minsize() {
            if matches!(purity, Purity::Pure | Purity::ReadOnly)
                && !is_rec
                && l.stmt_count <= 2
                && !l.has_loops
                && !l.has_trusted
            {
                InlineHint::AlwaysInline
            } else {
                InlineHint::Normal
            }
        } else if matches!(purity, Purity::Pure | Purity::ReadOnly)
            && !is_rec
            && l.stmt_count <= 4
            && !l.has_loops
            && !l.has_trusted
        {
            InlineHint::AlwaysInline
        } else if l.stmt_count <= 14 && !l.has_nested_loops && !l.has_trusted {
            InlineHint::InlineHint
        } else {
            InlineHint::Normal
        };

        let mut noalias_mut_params = HashSet::new();
        for (p_idx, p_name) in &l.mut_params {
            if !aliased_entities.contains(&AliasEntity::MutParam(l.key.clone(), *p_idx)) {
                noalias_mut_params.insert(p_name.clone());
            }
        }

        let self_nonnull = l.owner.is_some()
            && l.uses_self
            && !static_called_methods.contains(&l.key)
            && !matches!(
                l.fn_name.as_str(),
                "new" | "with_capacity" | "default" | "empty" | "from" | "filled" | "wrap"
            );

        let self_is_aliased = aliased_entities.contains(&AliasEntity::SelfPtr(l.key.clone()));
        let self_noalias = self_nonnull
            && !l.has_trusted
            && !l.has_addr_of_or_raw_ptr
            && !l.has_uses_param
            && (!self_is_aliased
                || (matches!(purity, Purity::Pure | Purity::ReadOnly)
                    && is_nofree
                    && is_nosync));

        let fn_non_cap_set = non_cap_map.get(&l.key);
        let self_non_capturing = self_nonnull
            && fn_non_cap_set.is_some_and(|s| s.contains(&CaptureEntity::SelfPtr));
        let non_capturing_params: HashSet<String> = fn_non_cap_set
            .map(|s| {
                s.iter()
                    .filter_map(|e| match e {
                        CaptureEntity::Param(p) => Some(p.clone()),
                        CaptureEntity::SelfPtr => None,
                    })
                    .collect()
            })
            .unwrap_or_default();

        // Update stats.
        match purity {
            Purity::Pure => stats.pure_fns_detected += 1,
            Purity::ReadOnly => stats.readonly_fns_detected += 1,
            Purity::Impure => {}
        }
        if will_return {
            stats.willreturn_fns_detected += 1;
        }
        if is_nofree {
            stats.nofree_fns_detected += 1;
        }
        if is_nosync {
            stats.nosync_fns_detected += 1;
        }
        if matches!(inline_hint, InlineHint::AlwaysInline | InlineHint::InlineHint) {
            stats.inline_hints_applied += 1;
        }
        stats.noalias_params_verified += noalias_mut_params.len();
        if l.tail_recursive {
            stats.tail_calls_detected += 1;
        }

        for cand in l.vectorizable_loops {
            let callees_ok = cand
                .callees
                .iter()
                .all(|c| purity_map.get(c).copied().unwrap_or(Purity::Impure) != Purity::Impure);
            if callees_ok {
                if analysis.vectorizable_loops.insert(cand.span) {
                    stats.vector_loops_annotated += 1;
                }
                if cand.is_verified_bounded
                    && analysis.verified_bounded_while_loops.insert(cand.span)
                {
                    stats.verified_while_loops += 1;
                }
            }
        }
        for cand in l.parallel_loops {
            let callees_ok = cand
                .callees
                .iter()
                .all(|c| purity_map.get(c).copied().unwrap_or(Purity::Impure) != Purity::Impure);
            if callees_ok && analysis.parallel_loops.insert(cand.span, cand.info).is_none() {
                stats.parallel_loops_detected += 1;
            }
        }
        for sp in l.non_wrapping_inc_spans {
            analysis.non_wrapping_inc_spans.insert(sp);
        }
        if let Some(ce) = l.callee_ensures {
            analysis.callee_ensures.insert(l.key.clone(), ce);
        }

        let copy_mono_opt = if let Some((mut cp, mut cnf, mut cns, ctrap, cm_cap_params, cm_self_cap)) =
            l.copy_mono_local
        {
            for callee in &l.callees {
                cp = cp.meet(purity_map.get(callee).copied().unwrap_or(Purity::Impure));
                if !nofree_map.get(callee).copied().unwrap_or(false) {
                    cnf = false;
                }
                if !nosync_map.get(callee).copied().unwrap_or(false) {
                    cns = false;
                }
            }
            let cwr = if l.is_total && !l.has_trusted {
                true
            } else {
                matches!(cp, Purity::Pure | Purity::ReadOnly)
                    && !is_rec
                    && !l.has_unbounded_loop
                    && !l.has_trusted
                    && !ctrap
                    && l.callees
                        .iter()
                        .all(|c| will_return_map.get(c).copied().unwrap_or(false))
            };
            let cinline = if l.is_main || cfg.level == OptLevel::O0 {
                InlineHint::Normal
            } else if cfg.level.is_minsize() {
                if matches!(cp, Purity::Pure | Purity::ReadOnly)
                    && !is_rec
                    && l.stmt_count <= 2
                    && !l.has_loops
                    && !l.has_trusted
                {
                    InlineHint::AlwaysInline
                } else {
                    InlineHint::Normal
                }
            } else if matches!(cp, Purity::Pure | Purity::ReadOnly)
                && !is_rec
                && l.stmt_count <= 4
                && !l.has_loops
                && !l.has_trusted
            {
                InlineHint::AlwaysInline
            } else if l.stmt_count <= 14 && !l.has_nested_loops && !l.has_trusted {
                InlineHint::InlineHint
            } else {
                InlineHint::Normal
            };
            // Compute non-capturing params for Copy monomorphization:
            // start from locally non-captured params (where `Take` T has no `drop!`)
            // and filter out any whose interprocedural capture dependency is captured.
            let mut cm_non_cap: HashSet<CaptureEntity> = HashSet::new();
            for p in &l.all_param_names {
                if !cm_cap_params.contains(p) {
                    cm_non_cap.insert(CaptureEntity::Param(p.clone()));
                }
            }
            if l.owner.is_some() && !cm_self_cap {
                cm_non_cap.insert(CaptureEntity::SelfPtr);
            }
            for (caller_ent, callee_key, callee_ent) in &l.capture_deps {
                let callee_nc = if callee_key == &l.key {
                    cm_non_cap.contains(callee_ent)
                } else {
                    non_cap_map
                        .get(callee_key)
                        .is_some_and(|s| s.contains(callee_ent))
                };
                if !callee_nc {
                    cm_non_cap.remove(caller_ent);
                }
            }
            let cm_self_nc = self_nonnull && cm_non_cap.contains(&CaptureEntity::SelfPtr);
            let cm_nc_params: HashSet<String> = cm_non_cap
                .into_iter()
                .filter_map(|e| match e {
                    CaptureEntity::Param(p) => Some(p),
                    CaptureEntity::SelfPtr => None,
                })
                .collect();
            let cm_self_noalias = self_nonnull
                && !l.has_trusted
                && !l.has_addr_of_or_raw_ptr
                && !l.has_uses_param
                && (!self_is_aliased
                    || (matches!(cp, Purity::Pure | Purity::ReadOnly) && cnf && cns));
            Some(FnOptInfo {
                purity: cp,
                will_return: cwr,
                is_verified: false,
                is_no_alloc: l.is_no_alloc,
                is_nofree: cnf,
                is_nosync: cns,
                self_nonnull,
                self_noalias: cm_self_noalias,
                self_non_capturing: cm_self_nc,
                inline_hint: cinline,
                tail_recursive: l.tail_recursive,
                readonly_params: readonly_map.get(&l.key).cloned().unwrap_or_default(),
                noalias_mut_params: noalias_mut_params.clone(),
                non_capturing_params: cm_nc_params,
                mutated_params: l.mutated_params.clone(),
                param_bounds: HashMap::new(),
                ret_bound: None,
                param_refinements: Vec::new(),
                can_internalize: allow_internalize && !l.is_main,
                stack_promoted_arrays: HashMap::new(),
            })
        } else {
            None
        };
        if let Some(cm) = copy_mono_opt {
            analysis.copy_mono_fn_info.insert(l.key.clone(), cm);
        }

        let fn_readonly_params = readonly_map.remove(&l.key).unwrap_or_default();
        analysis.fn_info.insert(
            l.key,
            FnOptInfo {
                purity,
                will_return,
                is_verified: l.is_verified,
                is_no_alloc: l.is_no_alloc,
                is_nofree,
                is_nosync,
                self_nonnull,
                self_noalias,
                self_non_capturing,
                inline_hint,
                tail_recursive: l.tail_recursive,
                readonly_params: fn_readonly_params,
                noalias_mut_params,
                non_capturing_params,
                mutated_params: l.mutated_params,
                param_bounds: l.param_bounds,
                ret_bound: l.ret_bound,
                param_refinements: l.param_refinements,
                can_internalize: allow_internalize && !l.is_main,
                stack_promoted_arrays: HashMap::new(),
            },
        );
    }

    if cfg.level != OptLevel::O0 {
        compute_stack_promoted_arrays(&collected, &index, &recursive_fns, &mut analysis);
    }

    analysis
}

fn rewrite_struct_field_to_var(expr: &Expr, field_name: &str, var_name: &str) -> Expr {
    let kind = match &expr.kind {
        ExprKind::FieldRef(f) if f == field_name => ExprKind::Ident(var_name.to_string()),
        ExprKind::FieldAccess { base, field, .. }
            if field == field_name && matches!(&base.kind, ExprKind::Ident(b) if b == "self") =>
        {
            ExprKind::Ident(var_name.to_string())
        }
        ExprKind::Unary { op, expr: inner } => ExprKind::Unary {
            op: *op,
            expr: Box::new(rewrite_struct_field_to_var(inner, field_name, var_name)),
        },
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op: *op,
            left: Box::new(rewrite_struct_field_to_var(left, field_name, var_name)),
            right: Box::new(rewrite_struct_field_to_var(right, field_name, var_name)),
        },
        _ => expr.kind.clone(),
    };
    Expr {
        kind,
        span: expr.span,
    }
}

fn collect_struct_field_bounds(
    items: &[Item],
    checked_aliases: &HashMap<String, Ty>,
    type_refinements: &HashMap<String, (TypeExpr, Expr)>,
    const_vals: &HashMap<String, i128>,
    out: &mut HashMap<(String, String), IntRangeBound>,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => collect_struct_field_bounds(
                &m.items,
                checked_aliases,
                type_refinements,
                const_vals,
                out,
            ),
            ItemKind::Struct(s) if s.generics.is_empty() => {
                for field in &s.fields {
                    let rty = resolve_ty_with_aliases(&field.ty, checked_aliases);
                    let Some(mut bound) = IntRangeBound::from_ty(&rty) else {
                        continue;
                    };
                    let alias_name = type_expr_name(&field.ty);
                    if let Some((_, ref_expr)) = type_refinements.get(&alias_name) {
                        extract_bounds_from_expr(ref_expr, "self", const_vals, &mut bound);
                    }
                    for inv in &s.invariants {
                        let rewritten =
                            rewrite_struct_field_to_var(inv, &field.name, "__dm_field");
                        extract_bounds_from_expr(&rewritten, "__dm_field", const_vals, &mut bound);
                    }
                    if bound.is_tighter_than_full() {
                        out.insert((s.name.clone(), field.name.clone()), bound);
                    }
                }
            }
            _ => {}
        }
    }
}

// ============================================================================
// Wave 7 (Item #9): MVS Stack Promotion Analysis for Small Non-Escaping Arrays
// ============================================================================

fn eval_const_cap(
    expr: &Expr,
    const_vals: &HashMap<String, i128>,
    const_params: Option<&HashMap<String, i64>>,
    local_consts: &HashMap<String, i64>,
) -> Option<usize> {
    let val: i128 = match &expr.kind {
        ExprKind::FieldAccess { base, field, .. }
            if matches!(
                field.as_str(),
                "to_u64" | "to_i64" | "to_size" | "to_int" | "to_u32" | "to_i32"
            ) =>
        {
            return eval_const_cap(base, const_vals, const_params, local_consts);
        }
        ExprKind::Ident(name) => {
            if let Some(&v) = local_consts.get(name) {
                v as i128
            } else if let Some(v) = const_params.and_then(|m| m.get(name).copied()) {
                v as i128
            } else if let Some(&v) = const_vals.get(name) {
                v
            } else {
                return None;
            }
        }
        _ => eval_const_i128(expr, const_vals)?,
    };
    if val > 0 && val <= 4096 {
        Some(val as usize)
    } else {
        None
    }
}

fn is_array_with_capacity_expr(expr: &Expr) -> Option<&Expr> {
    let ExprKind::Call { callee, args, .. } = &expr.kind else {
        return None;
    };
    if args.len() != 1 {
        return None;
    }
    let ExprKind::FieldAccess { base, field, .. } = &callee.kind else {
        return None;
    };
    if field != "with_capacity" {
        return None;
    }
    let is_arr = match &base.kind {
        ExprKind::Ident(n) => n == "Array",
        ExprKind::Call { callee: inner, .. } => {
            matches!(&inner.kind, ExprKind::Ident(n) if n == "Array")
        }
        _ => false,
    };
    if is_arr {
        Some(&args[0].value)
    } else {
        None
    }
}

fn collect_const_param_vals(
    all_fns: &[CollectedFn<'_>],
    index: &SharedIndex<'_>,
    recursive_fns: &HashSet<String>,
    analysis: &ProgramAnalysis,
) -> HashMap<String, HashMap<String, i64>> {
    // Only sound for internal functions in programs with `main`.
    if !index.known_free_fns.contains("main") {
        return HashMap::new();
    }

    // Collect any function name whose address may be taken (used outside call callee position).
    let mut addr_taken: HashSet<String> = HashSet::new();
    fn mark_addr_taken_expr(e: &Expr, in_callee: bool, out: &mut HashSet<String>) {
        match &e.kind {
            ExprKind::Ident(n) => {
                if !in_callee {
                    out.insert(n.clone());
                }
            }
            ExprKind::FieldAccess { base, field, .. } => {
                mark_addr_taken_expr(base, false, out);
                if !in_callee {
                    out.insert(field.clone());
                }
            }
            ExprKind::MethodRef { receiver, method } => {
                mark_addr_taken_expr(receiver, false, out);
                out.insert(method.clone());
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                mark_addr_taken_expr(callee, true, out);
                for a in args {
                    mark_addr_taken_expr(&a.value, false, out);
                }
                if let Some(b) = block {
                    for s in &b.body {
                        mark_addr_taken_stmt(s, out);
                    }
                }
            }
            ExprKind::Binary { left, right, .. } => {
                mark_addr_taken_expr(left, false, out);
                mark_addr_taken_expr(right, false, out);
            }
            ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => {
                mark_addr_taken_expr(expr, false, out);
            }
            ExprKind::Index { base, index } => {
                mark_addr_taken_expr(base, false, out);
                mark_addr_taken_expr(index, false, out);
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                for x in es {
                    mark_addr_taken_expr(x, false, out);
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
                        mark_addr_taken_expr(c, false, out)
                    }
                }
                for s in then_branch {
                    mark_addr_taken_stmt(s, out);
                }
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            mark_addr_taken_expr(e, false, out)
                        }
                    }
                    for s in b {
                        mark_addr_taken_stmt(s, out);
                    }
                }
                if let Some(eb) = else_branch {
                    for s in eb {
                        mark_addr_taken_stmt(s, out);
                    }
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                mark_addr_taken_expr(scrutinee, false, out);
                for arm in arms {
                    for s in &arm.body {
                        mark_addr_taken_stmt(s, out);
                    }
                }
            }
            ExprKind::Lambda {
                body, block_body, ..
            } => {
                mark_addr_taken_expr(body, false, out);
                if let Some(stmts) = block_body {
                    for s in stmts {
                        mark_addr_taken_stmt(s, out);
                    }
                }
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                for s in body {
                    mark_addr_taken_stmt(s, out);
                }
            }
            _ => {}
        }
    }
    fn mark_addr_taken_stmt(s: &Stmt, out: &mut HashSet<String>) {
        match &s.kind {
            StmtKind::Expr(e)
            | StmtKind::TypedLet { value: e, .. }
            | StmtKind::Assign { value: e, .. } => mark_addr_taken_expr(e, false, out),
            StmtKind::Return { value, .. } => {
                if let Some(v) = value {
                    mark_addr_taken_expr(v, false, out);
                }
            }
            StmtKind::While { cond, body, .. } => {
                mark_addr_taken_expr(cond, false, out);
                for st in body {
                    mark_addr_taken_stmt(st, out);
                }
            }
            StmtKind::For { iter, body, .. } => {
                mark_addr_taken_expr(iter, false, out);
                for st in body {
                    mark_addr_taken_stmt(st, out);
                }
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                for st in body {
                    mark_addr_taken_stmt(st, out);
                }
            }
            StmtKind::Break { .. } | StmtKind::Next { .. } => {}
        }
    }

    // Lattice: None = unseen, Some(Some(k)) = unique const k, Some(None) = varying
    let mut lattice: HashMap<(String, usize), Option<i64>> = HashMap::new();
    fn visit_calls_expr(
        e: &Expr,
        const_vals: &HashMap<String, i128>,
        known_free_fns: &HashSet<String>,
        lattice: &mut HashMap<(String, usize), Option<i64>>,
    ) {
        match &e.kind {
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                if let ExprKind::Ident(fname) = &callee.kind {
                    if known_free_fns.contains(fname) {
                        for (idx, a) in args.iter().enumerate() {
                            if a.name.is_some() {
                                lattice.insert((fname.clone(), idx), None);
                            } else if let Some(v) = eval_const_i128(&a.value, const_vals)
                                .and_then(|x| i64::try_from(x).ok())
                            {
                                lattice
                                    .entry((fname.clone(), idx))
                                    .and_modify(|cur| {
                                        if *cur != Some(v) {
                                            *cur = None;
                                        }
                                    })
                                    .or_insert(Some(v));
                            } else {
                                lattice.insert((fname.clone(), idx), None);
                            }
                        }
                    }
                }
                visit_calls_expr(callee, const_vals, known_free_fns, lattice);
                for a in args {
                    visit_calls_expr(&a.value, const_vals, known_free_fns, lattice);
                }
                if let Some(b) = block {
                    for s in &b.body {
                        visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                    }
                }
            }
            ExprKind::Binary { left, right, .. } => {
                visit_calls_expr(left, const_vals, known_free_fns, lattice);
                visit_calls_expr(right, const_vals, known_free_fns, lattice);
            }
            ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => {
                visit_calls_expr(expr, const_vals, known_free_fns, lattice);
            }
            ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                visit_calls_expr(base, const_vals, known_free_fns, lattice);
            }
            ExprKind::Index { base, index } => {
                visit_calls_expr(base, const_vals, known_free_fns, lattice);
                visit_calls_expr(index, const_vals, known_free_fns, lattice);
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                for x in es {
                    visit_calls_expr(x, const_vals, known_free_fns, lattice);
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
                        visit_calls_expr(c, const_vals, known_free_fns, lattice)
                    }
                }
                for s in then_branch {
                    visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                }
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            visit_calls_expr(e, const_vals, known_free_fns, lattice)
                        }
                    }
                    for s in b {
                        visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                    }
                }
                if let Some(eb) = else_branch {
                    for s in eb {
                        visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                    }
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                visit_calls_expr(scrutinee, const_vals, known_free_fns, lattice);
                for arm in arms {
                    for s in &arm.body {
                        visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                    }
                }
            }
            ExprKind::Lambda {
                body, block_body, ..
            } => {
                visit_calls_expr(body, const_vals, known_free_fns, lattice);
                if let Some(stmts) = block_body {
                    for s in stmts {
                        visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                    }
                }
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                for s in body {
                    visit_calls_stmt(s, const_vals, known_free_fns, lattice);
                }
            }
            _ => {}
        }
    }
    fn visit_calls_stmt(
        s: &Stmt,
        const_vals: &HashMap<String, i128>,
        known_free_fns: &HashSet<String>,
        lattice: &mut HashMap<(String, usize), Option<i64>>,
    ) {
        match &s.kind {
            StmtKind::Expr(e)
            | StmtKind::TypedLet { value: e, .. }
            | StmtKind::Assign { value: e, .. } => {
                visit_calls_expr(e, const_vals, known_free_fns, lattice)
            }
            StmtKind::Return { value, .. } => {
                if let Some(v) = value {
                    visit_calls_expr(v, const_vals, known_free_fns, lattice);
                }
            }
            StmtKind::While { cond, body, .. } => {
                visit_calls_expr(cond, const_vals, known_free_fns, lattice);
                for st in body {
                    visit_calls_stmt(st, const_vals, known_free_fns, lattice);
                }
            }
            StmtKind::For { iter, body, .. } => {
                visit_calls_expr(iter, const_vals, known_free_fns, lattice);
                for st in body {
                    visit_calls_stmt(st, const_vals, known_free_fns, lattice);
                }
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                for st in body {
                    visit_calls_stmt(st, const_vals, known_free_fns, lattice);
                }
            }
            StmtKind::Break { .. } | StmtKind::Next { .. } => {}
        }
    }

    for f in all_fns {
        if let Some(body) = &f.decl.body {
            match body {
                FnBody::Expr(e) => {
                    mark_addr_taken_expr(e, false, &mut addr_taken);
                    visit_calls_expr(e, &index.const_vals, &index.known_free_fns, &mut lattice);
                }
                FnBody::Block(stmts) => {
                    for s in stmts {
                        mark_addr_taken_stmt(s, &mut addr_taken);
                        visit_calls_stmt(s, &index.const_vals, &index.known_free_fns, &mut lattice);
                    }
                }
            }
        }
    }

    let mut out: HashMap<String, HashMap<String, i64>> = HashMap::new();
    for f in all_fns {
        if f.owner.is_some()
            || f.is_generic
            || f.decl.name == "main"
            || recursive_fns.contains(&f.key)
            || addr_taken.contains(&f.decl.name)
        {
            continue;
        }
        let Some(info) = analysis.fn_info.get(&f.key) else {
            continue;
        };
        if !info.can_internalize {
            continue;
        }
        let mut f_consts = HashMap::new();
        for (idx, p) in f.decl.params.iter().enumerate() {
            if let Param::Regular {
                mode,
                name,
                default: None,
                ..
            } = p
            {
                if *mode != ParamMode::Mut && !info.mutated_params.contains(name) {
                    if let Some(Some(k)) = lattice.get(&(f.decl.name.clone(), idx)) {
                        f_consts.insert(name.clone(), *k);
                    }
                }
            }
        }
        if !f_consts.is_empty() {
            out.insert(f.key.clone(), f_consts);
        }
    }
    out
}

/// Checks whether a `mut` parameter `pname` of `f` is guaranteed never to grow/reallocate
/// or be reassigned inside `f` (e.g. `advance!(mut bodies, dt)` only indexes `bodies[i]`).
fn is_non_growing_mut_param(f: &FnDecl, pname: &str) -> bool {
    fn check_expr(e: &Expr, pname: &str) -> bool {
        match &e.kind {
            ExprKind::Ident(n) => n != pname,
            ExprKind::Index { base, index } => {
                let base_ok = matches!(&base.kind, ExprKind::Ident(n) if n == pname)
                    || check_expr(base, pname);
                base_ok && check_expr(index, pname)
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if matches!(&base.kind, ExprKind::Ident(n) if n == pname) {
                    matches!(field.as_str(), "len" | "is_empty?" | "empty?")
                } else {
                    check_expr(base, pname)
                }
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                let callee_ok = match &callee.kind {
                    ExprKind::FieldAccess { base, field, .. }
                        if matches!(&base.kind, ExprKind::Ident(n) if n == pname) =>
                    {
                        matches!(field.as_str(), "len" | "is_empty?" | "empty?" | "get")
                    }
                    _ => check_expr(callee, pname),
                };
                callee_ok
                    && args.iter().all(|a| check_expr(&a.value, pname))
                    && block
                        .as_ref()
                        .is_none_or(|b| b.body.iter().all(|s| check_stmt(s, pname)))
            }
            ExprKind::Binary { left, right, .. } => {
                check_expr(left, pname) && check_expr(right, pname)
            }
            ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => check_expr(expr, pname),
            ExprKind::Range { start, end, .. } => {
                start.as_ref().is_none_or(|s| check_expr(s, pname))
                    && end.as_ref().is_none_or(|en| check_expr(en, pname))
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                es.iter().all(|x| check_expr(x, pname))
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let cond_ok = match cond.as_ref() {
                    IfCond::Expr(c) | IfCond::Binding { value: c, .. } => check_expr(c, pname),
                };
                cond_ok
                    && then_branch.iter().all(|s| check_stmt(s, pname))
                    && elsifs.iter().all(|(c, b)| {
                        let ok = match c {
                            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                                check_expr(e, pname)
                            }
                        };
                        ok && b.iter().all(|s| check_stmt(s, pname))
                    })
                    && else_branch
                        .as_ref()
                        .is_none_or(|eb| eb.iter().all(|s| check_stmt(s, pname)))
            }
            ExprKind::Match { scrutinee, arms } => {
                check_expr(scrutinee, pname)
                    && arms
                        .iter()
                        .all(|a| a.body.iter().all(|s| check_stmt(s, pname)))
            }
            ExprKind::StructUpdate { base, updates } => {
                check_expr(base, pname) && updates.iter().all(|(_, v)| check_expr(v, pname))
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => body.iter().all(|s| check_stmt(s, pname)),
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::StringLit(_)
            | ExprKind::Symbol(_)
            | ExprKind::Nil
            | ExprKind::FieldRef(_) => true,
            _ => false,
        }
    }
    fn check_stmt(s: &Stmt, pname: &str) -> bool {
        match &s.kind {
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => check_expr(e, pname),
            StmtKind::Assign { target, value, .. } => {
                let target_ok = match target {
                    AssignTarget::Expr(e) => {
                        // Direct reassignment `pname = ...` is disallowed; `pname[i] = ...` or `pname[i].x = ...` is allowed.
                        if matches!(&e.kind, ExprKind::Ident(n) if n == pname) {
                            false
                        } else {
                            check_expr(e, pname)
                        }
                    }
                    AssignTarget::Multi(es) => es.iter().all(|e| {
                        !matches!(&e.kind, ExprKind::Ident(n) if n == pname)
                            && check_expr(e, pname)
                    }),
                    AssignTarget::Tuple(names) => !names.iter().any(|n| n == pname),
                    AssignTarget::StructFields(fs) => !fs.iter().any(|(_, b)| b == pname),
                };
                target_ok && check_expr(value, pname)
            }
            StmtKind::Return { value, guard } => {
                value.as_ref().is_none_or(|v| check_expr(v, pname))
                    && guard.as_ref().is_none_or(|g| match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => check_expr(e, pname),
                    })
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                guard.as_ref().is_none_or(|g| match g {
                    PostfixGuard::If(e) | PostfixGuard::Unless(e) => check_expr(e, pname),
                })
            }
            StmtKind::While { cond, body, .. } => {
                check_expr(cond, pname) && body.iter().all(|st| check_stmt(st, pname))
            }
            StmtKind::For { iter, body, .. } => {
                check_expr(iter, pname) && body.iter().all(|st| check_stmt(st, pname))
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                body.iter().all(|st| check_stmt(st, pname))
            }
        }
    }
    match &f.body {
        Some(FnBody::Expr(e)) => check_expr(e, pname),
        Some(FnBody::Block(stmts)) => stmts.iter().all(|s| check_stmt(s, pname)),
        None => false,
    }
}

fn compute_stack_promoted_arrays(
    all_fns: &[CollectedFn<'_>],
    index: &SharedIndex<'_>,
    recursive_fns: &HashSet<String>,
    analysis: &mut ProgramAnalysis,
) {
    let const_params = collect_const_param_vals(all_fns, index, recursive_fns, analysis);

    let mut non_growing_mut_params: HashSet<(String, String)> = HashSet::new();
    for f in all_fns {
        if f.is_generic {
            continue;
        }
        for p in &f.decl.params {
            if let Param::Regular {
                mode: ParamMode::Mut,
                name,
                ..
            } = p
            {
                if is_non_growing_mut_param(f.decl, name) {
                    non_growing_mut_params.insert((f.key.clone(), name.clone()));
                }
            }
        }
    }

    for f in all_fns {
        if f.is_generic || recursive_fns.contains(&f.key) {
            continue;
        }
        let Some(FnBody::Block(stmts)) = &f.decl.body else {
            continue;
        };
        let fn_const_params = const_params.get(&f.key);
        let param_names: HashSet<&str> = f
            .decl
            .params
            .iter()
            .filter_map(|p| match p {
                Param::Regular { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();

        // Collect top-level scalar integer initializations (e.g. `i = 0`, `n = 10`)
        let mut local_init_ints: HashMap<String, (usize, i64)> = HashMap::new();
        let mut local_consts: HashMap<String, i64> = HashMap::new();
        let mut mutated_locals: HashSet<String> = HashSet::new();
        let mut candidates: Vec<(String, usize, bool, usize)> = Vec::new();
        let mut seen_vars: HashSet<String> = HashSet::new();

        for (idx, stmt) in stmts.iter().enumerate() {
            match &stmt.kind {
                StmtKind::TypedLet { name, value, .. } => {
                    if !param_names.contains(name.as_str()) && seen_vars.insert(name.clone()) {
                        if let Some(cap_expr) = is_array_with_capacity_expr(value) {
                            if let Some(cap) = eval_const_cap(
                                cap_expr,
                                &index.const_vals,
                                fn_const_params,
                                &local_consts,
                            ) {
                                candidates.push((name.clone(), cap, false, idx));
                            }
                        } else if let ExprKind::ArrayLit(elems) = &value.kind {
                            if !elems.is_empty()
                                && elems.len() <= 4096
                                && !elems.iter().any(|e| matches!(e.kind, ExprKind::Spread(_)))
                            {
                                candidates.push((name.clone(), elems.len(), true, idx));
                            }
                        } else if let Some(v) = eval_const_i128(value, &index.const_vals)
                            .and_then(|x| i64::try_from(x).ok())
                        {
                            local_init_ints.insert(name.clone(), (idx, v));
                            local_consts.insert(name.clone(), v);
                        }
                    } else {
                        mutated_locals.insert(name.clone());
                        local_consts.remove(name);
                    }
                }
                StmtKind::Assign {
                    target: AssignTarget::Expr(lhs),
                    op,
                    value,
                } => {
                    let lhs_ident = match &lhs.kind {
                        ExprKind::Ident(name) => Some(name),
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            expr: inner,
                        } => match &inner.kind {
                            ExprKind::Ident(name) => Some(name),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some(name) = lhs_ident {
                        if *op == AssignOp::Assign
                            && !param_names.contains(name.as_str())
                            && seen_vars.insert(name.clone())
                        {
                            if let Some(cap_expr) = is_array_with_capacity_expr(value) {
                                if let Some(cap) = eval_const_cap(
                                    cap_expr,
                                    &index.const_vals,
                                    fn_const_params,
                                    &local_consts,
                                ) {
                                    candidates.push((name.clone(), cap, false, idx));
                                }
                            } else if let ExprKind::ArrayLit(elems) = &value.kind {
                                if !elems.is_empty()
                                    && elems.len() <= 4096
                                    && !elems.iter().any(|e| matches!(e.kind, ExprKind::Spread(_)))
                                {
                                    candidates.push((name.clone(), elems.len(), true, idx));
                                }
                            } else if let Some(v) = eval_const_i128(value, &index.const_vals)
                                .and_then(|x| i64::try_from(x).ok())
                            {
                                local_init_ints.insert(name.clone(), (idx, v));
                                local_consts.insert(name.clone(), v);
                            }
                        } else {
                            mutated_locals.insert(name.clone());
                            local_consts.remove(name);
                        }
                    }
                }
                _ => {}
            }
        }

        if candidates.is_empty() {
            continue;
        }

        let mut promoted: HashMap<String, usize> = HashMap::new();
        for (var, cap, is_literal, decl_idx) in candidates {
            if check_stack_promotable_array(
                stmts,
                &var,
                cap,
                is_literal,
                decl_idx,
                index,
                fn_const_params,
                &local_consts,
                &local_init_ints,
                &non_growing_mut_params,
                analysis,
            ) {
                promoted.insert(var, cap);
            }
        }
        if !promoted.is_empty() {
            if let Some(info) = analysis.fn_info.get_mut(&f.key) {
                info.stack_promoted_arrays = promoted;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn check_stack_promotable_array(
    stmts: &[Stmt],
    var: &str,
    cap: usize,
    is_literal: bool,
    decl_idx: usize,
    index: &SharedIndex<'_>,
    fn_const_params: Option<&HashMap<String, i64>>,
    local_consts: &HashMap<String, i64>,
    local_init_ints: &HashMap<String, (usize, i64)>,
    non_growing_mut_params: &HashSet<(String, String)>,
    analysis: &ProgramAnalysis,
) -> bool {
    struct ScanCtx<'a> {
        var: &'a str,
        index: &'a SharedIndex<'a>,
        non_growing_mut_params: &'a HashSet<(String, String)>,
        analysis: &'a ProgramAnalysis,
        escaped: bool,
        reassigned: bool,
        push_count: usize,
    }

    fn scan_expr(e: &Expr, ctx: &mut ScanCtx<'_>) {
        if ctx.escaped || ctx.reassigned {
            return;
        }
        match &e.kind {
            ExprKind::Ident(n) => {
                if n == ctx.var {
                    // Bare use of `var` in value position (return, literal, unknown call, etc.) escapes!
                    ctx.escaped = true;
                }
            }
            ExprKind::Index { base, index } => {
                if !matches!(&base.kind, ExprKind::Ident(n) if n == ctx.var) {
                    scan_expr(base, ctx);
                }
                scan_expr(index, ctx);
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if matches!(&base.kind, ExprKind::Ident(n) if n == ctx.var) {
                    if !matches!(field.as_str(), "len" | "is_empty?" | "empty?") {
                        ctx.escaped = true;
                    }
                } else {
                    scan_expr(base, ctx);
                }
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                // Method call on `var`: `var.push!(...)`, `var.len`, `var.get(...)`, etc.
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if matches!(&base.kind, ExprKind::Ident(n) if n == ctx.var) {
                        match field.as_str() {
                            "push!" => {
                                ctx.push_count += 1;
                                for a in args {
                                    scan_expr(&a.value, ctx);
                                }
                                if block.is_some() {
                                    ctx.escaped = true;
                                }
                                return;
                            }
                            "len" | "is_empty?" | "empty?" | "get" | "pop!" | "clear!"
                            | "first" | "last" => {
                                for a in args {
                                    scan_expr(&a.value, ctx);
                                }
                                if block.is_some() {
                                    ctx.escaped = true;
                                }
                                return;
                            }
                            _ => {
                                // `as_ptr`, `extend_bytes!`, `reserve!`, `resize!`, unknown method -> reject!
                                ctx.escaped = true;
                                return;
                            }
                        }
                    }
                }

                // Direct call to a known internal Demantoid free function passing `var` as an argument
                if let ExprKind::Ident(fname) = &callee.kind {
                    if ctx.index.known_free_fns.contains(fname) && block.is_none() {
                        if let (Some(modes), Some(callee_info)) = (
                            ctx.index.fn_param_modes.get(fname),
                            ctx.analysis.fn_info.get(fname),
                        ) {
                            for (i, a) in args.iter().enumerate() {
                                let arg_var = match &a.value.kind {
                                    ExprKind::Ident(n) => Some(n.as_str()),
                                    ExprKind::Unary {
                                        op: UnaryOp::Mut,
                                        expr: inner,
                                    } => match &inner.kind {
                                        ExprKind::Ident(n) => Some(n.as_str()),
                                        _ => None,
                                    },
                                    _ => None,
                                };
                                if a.name.is_none() && arg_var == Some(ctx.var) {
                                    if let Some((mode, pname)) = modes.get(i) {
                                        let safe_borrow = *mode == ParamMode::Borrow
                                            && callee_info.readonly_params.contains(pname)
                                            && callee_info.non_capturing_params.contains(pname);
                                        let safe_mut = *mode == ParamMode::Mut
                                            && callee_info.non_capturing_params.contains(pname)
                                            && ctx
                                                .non_growing_mut_params
                                                .contains(&(fname.clone(), pname.clone()));
                                        if safe_borrow || safe_mut {
                                            continue;
                                        }
                                    }
                                    ctx.escaped = true;
                                    return;
                                }
                                scan_expr(&a.value, ctx);
                            }
                            return;
                        }
                    }
                }

                scan_expr(callee, ctx);
                for a in args {
                    scan_expr(&a.value, ctx);
                }
                if let Some(b) = block {
                    for s in &b.body {
                        scan_stmt(s, ctx);
                    }
                }
            }
            ExprKind::Binary { left, right, .. } => {
                scan_expr(left, ctx);
                scan_expr(right, ctx);
            }
            ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => scan_expr(expr, ctx),
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    scan_expr(s, ctx);
                }
                if let Some(en) = end {
                    scan_expr(en, ctx);
                }
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                for x in es {
                    scan_expr(x, ctx);
                }
            }
            ExprKind::MapLit(pairs) => {
                for (k, v) in pairs {
                    scan_expr(k, ctx);
                    scan_expr(v, ctx);
                }
            }
            ExprKind::StructUpdate { base, updates } => {
                scan_expr(base, ctx);
                for (_, v) in updates {
                    scan_expr(v, ctx);
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                match cond.as_ref() {
                    IfCond::Expr(c) | IfCond::Binding { value: c, .. } => scan_expr(c, ctx),
                }
                for s in then_branch {
                    scan_stmt(s, ctx);
                }
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => scan_expr(e, ctx),
                    }
                    for s in b {
                        scan_stmt(s, ctx);
                    }
                }
                if let Some(eb) = else_branch {
                    for s in eb {
                        scan_stmt(s, ctx);
                    }
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                scan_expr(scrutinee, ctx);
                for arm in arms {
                    for s in &arm.body {
                        scan_stmt(s, ctx);
                    }
                }
            }
            ExprKind::OrControl { expr, fallback } => {
                scan_expr(expr, ctx);
                match fallback {
                    OrFallback::Return(Some(v)) => scan_expr(v, ctx),
                    OrFallback::Block(body) => {
                        for s in body {
                            scan_stmt(s, ctx);
                        }
                    }
                    _ => {}
                }
            }
            ExprKind::Lambda {
                body, block_body, ..
            } => {
                scan_expr(body, ctx);
                if let Some(stmts) = block_body {
                    for s in stmts {
                        scan_stmt(s, ctx);
                    }
                }
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                for s in body {
                    scan_stmt(s, ctx);
                }
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    for s in &arm.body {
                        scan_stmt(s, ctx);
                    }
                }
                for s in fallback {
                    scan_stmt(s, ctx);
                }
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                for arm in arms {
                    for s in &arm.body {
                        scan_stmt(s, ctx);
                    }
                }
                for s in fallback {
                    scan_stmt(s, ctx);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(ex) = p {
                        scan_expr(ex, ctx);
                    }
                }
            }
            ExprKind::Forall { domain, body, .. } => {
                scan_expr(domain, ctx);
                scan_expr(body, ctx);
            }
            ExprKind::Path { base, .. } | ExprKind::MethodRef { receiver: base, .. } => {
                scan_expr(base, ctx);
            }
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::StringLit(_)
            | ExprKind::Symbol(_)
            | ExprKind::Nil
            | ExprKind::FieldRef(_) => {}
        }
    }

    fn scan_stmt(s: &Stmt, ctx: &mut ScanCtx<'_>) {
        if ctx.escaped || ctx.reassigned {
            return;
        }
        match &s.kind {
            StmtKind::Expr(e) => scan_expr(e, ctx),
            StmtKind::TypedLet { name, value, .. } => {
                if name == ctx.var {
                    ctx.reassigned = true;
                }
                scan_expr(value, ctx);
            }
            StmtKind::Assign { target, value, .. } => {
                match target {
                    AssignTarget::Expr(lhs) => {
                        if matches!(&lhs.kind, ExprKind::Ident(n) if n == ctx.var) {
                            ctx.reassigned = true;
                        } else {
                            scan_expr(lhs, ctx);
                        }
                    }
                    AssignTarget::Multi(es) => {
                        for lhs in es {
                            if matches!(&lhs.kind, ExprKind::Ident(n) if n == ctx.var) {
                                ctx.reassigned = true;
                            } else {
                                scan_expr(lhs, ctx);
                            }
                        }
                    }
                    AssignTarget::Tuple(names) => {
                        if names.iter().any(|n| n == ctx.var) {
                            ctx.reassigned = true;
                        }
                    }
                    AssignTarget::StructFields(fs) => {
                        if fs.iter().any(|(_, b)| b == ctx.var) {
                            ctx.reassigned = true;
                        }
                    }
                }
                scan_expr(value, ctx);
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    scan_expr(v, ctx);
                }
                if let Some(g) = guard {
                    match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => scan_expr(e, ctx),
                    }
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(g) = guard {
                    match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => scan_expr(e, ctx),
                    }
                }
            }
            StmtKind::While { cond, body, .. } => {
                scan_expr(cond, ctx);
                for st in body {
                    scan_stmt(st, ctx);
                }
            }
            StmtKind::For { iter, body, .. } => {
                if !matches!(&iter.kind, ExprKind::Ident(n) if n == ctx.var) {
                    scan_expr(iter, ctx);
                }
                for st in body {
                    scan_stmt(st, ctx);
                }
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                for st in body {
                    scan_stmt(st, ctx);
                }
            }
        }
    }

    fn is_direct_push_stmt(s: &Stmt, var: &str) -> bool {
        let StmtKind::Expr(e) = &s.kind else {
            return false;
        };
        let ExprKind::Call { callee, .. } = &e.kind else {
            return false;
        };
        matches!(
            &callee.kind,
            ExprKind::FieldAccess { base, field, .. }
                if field == "push!" && matches!(&base.kind, ExprKind::Ident(n) if n == var)
        )
    }

    fn count_pushes_in_stmt(s: &Stmt, var: &str) -> usize {
        let mut count = 0usize;
        fn walk_expr(e: &Expr, var: &str, count: &mut usize) {
            match &e.kind {
                ExprKind::Call {
                    callee,
                    args,
                    block,
                    ..
                } => {
                    if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                        if field == "push!" && matches!(&base.kind, ExprKind::Ident(n) if n == var)
                        {
                            *count += 1;
                        }
                    }
                    walk_expr(callee, var, count);
                    for a in args {
                        walk_expr(&a.value, var, count);
                    }
                    if let Some(b) = block {
                        for st in &b.body {
                            walk_stmt(st, var, count);
                        }
                    }
                }
                ExprKind::Binary { left, right, .. } => {
                    walk_expr(left, var, count);
                    walk_expr(right, var, count);
                }
                ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => walk_expr(expr, var, count),
                ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                    walk_expr(base, var, count)
                }
                ExprKind::Index { base, index } => {
                    walk_expr(base, var, count);
                    walk_expr(index, var, count);
                }
                ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                } => {
                    match cond.as_ref() {
                        IfCond::Expr(c) | IfCond::Binding { value: c, .. } => {
                            walk_expr(c, var, count)
                        }
                    }
                    for st in then_branch {
                        walk_stmt(st, var, count);
                    }
                    for (c, b) in elsifs {
                        match c {
                            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                                walk_expr(e, var, count)
                            }
                        }
                        for st in b {
                            walk_stmt(st, var, count);
                        }
                    }
                    if let Some(eb) = else_branch {
                        for st in eb {
                            walk_stmt(st, var, count);
                        }
                    }
                }
                ExprKind::Match { scrutinee, arms } => {
                    walk_expr(scrutinee, var, count);
                    for a in arms {
                        for st in &a.body {
                            walk_stmt(st, var, count);
                        }
                    }
                }
                _ => {}
            }
        }
        fn walk_stmt(s: &Stmt, var: &str, count: &mut usize) {
            match &s.kind {
                StmtKind::Expr(e)
                | StmtKind::TypedLet { value: e, .. }
                | StmtKind::Assign { value: e, .. } => walk_expr(e, var, count),
                StmtKind::Return { value, .. } => {
                    if let Some(v) = value {
                        walk_expr(v, var, count);
                    }
                }
                StmtKind::While { cond, body, .. } => {
                    walk_expr(cond, var, count);
                    for st in body {
                        walk_stmt(st, var, count);
                    }
                }
                StmtKind::For { iter, body, .. } => {
                    walk_expr(iter, var, count);
                    for st in body {
                        walk_stmt(st, var, count);
                    }
                }
                StmtKind::Defer(body) | StmtKind::Proof(body) => {
                    for st in body {
                        walk_stmt(st, var, count);
                    }
                }
                StmtKind::Break { .. } | StmtKind::Next { .. } => {}
            }
        }
        walk_stmt(s, var, &mut count);
        count
    }

    // 1. Escape & reassignment scan on all statements after `decl_idx`.
    let mut ctx = ScanCtx {
        var,
        index,
        non_growing_mut_params,
        analysis,
        escaped: false,
        reassigned: false,
        push_count: 0,
    };
    for stmt in &stmts[decl_idx + 1..] {
        scan_stmt(stmt, &mut ctx);
        if ctx.escaped || ctx.reassigned {
            return false;
        }
    }

    // 2. Capacity bound check:
    if is_literal {
        return ctx.push_count == 0;
    }

    // For `with_capacity(cap)`:
    let mut straight_line_pushes = 0usize;
    let mut loop_push_loops = 0usize;
    let mut loop_push_bound_ok = true;

    for (rel_idx, stmt) in stmts[decl_idx + 1..].iter().enumerate() {
        let abs_idx = decl_idx + 1 + rel_idx;
        let stmt_pushes = count_pushes_in_stmt(stmt, var);
        if stmt_pushes == 0 {
            continue;
        }
        if is_direct_push_stmt(stmt, var) && stmt_pushes == 1 {
            straight_line_pushes += 1;
            continue;
        }
        // Check if this is a single counted `while i < N` or `for i in 0...N` loop with 1 push!
        match &stmt.kind {
            StmtKind::While { cond, body, .. } if stmt_pushes == 1 => {
                loop_push_loops += 1;
                let mut ok = false;
                if let ExprKind::Binary {
                    op: BinOp::Lt,
                    left,
                    right,
                } = &cond.kind
                {
                    if let ExprKind::Ident(iv) = &left.kind {
                        if let Some(bound_n) =
                            eval_const_cap(right, &index.const_vals, fn_const_params, local_consts)
                        {
                            // Verify `iv` was initialized to 0 before this loop and not reassigned between init and loop
                            let init_zero = local_init_ints
                                .get(iv)
                                .is_some_and(|&(init_idx, v)| init_idx < abs_idx && v == 0);
                            // Verify top-level body has 1 direct push! and 1 `iv += 1` (and no other mutations to `iv`)
                            let has_direct_push =
                                body.iter().any(|bs| is_direct_push_stmt(bs, var));
                            let mut inc_count = 0usize;
                            let mut bad_iv_mut = false;
                            for bs in body {
                                if let StmtKind::Assign {
                                    target: AssignTarget::Expr(lhs),
                                    op,
                                    value,
                                } = &bs.kind
                                {
                                    if matches!(&lhs.kind, ExprKind::Ident(n) if n == iv) {
                                        if *op == AssignOp::AddAssign
                                            && eval_const_i128(value, &index.const_vals) == Some(1)
                                        {
                                            inc_count += 1;
                                        } else {
                                            bad_iv_mut = true;
                                        }
                                    }
                                }
                            }
                            if init_zero
                                && has_direct_push
                                && inc_count == 1
                                && !bad_iv_mut
                                && bound_n <= cap
                            {
                                ok = true;
                            }
                        }
                    }
                }
                if !ok {
                    loop_push_bound_ok = false;
                }
            }
            StmtKind::For { iter, body, .. } if stmt_pushes == 1 => {
                loop_push_loops += 1;
                let mut ok = false;
                if let ExprKind::Range {
                    start: Some(s),
                    end: Some(e),
                    inclusive,
                } = &iter.kind
                {
                    let start_zero = eval_const_i128(s, &index.const_vals) == Some(0);
                    if let Some(end_n) =
                        eval_const_cap(e, &index.const_vals, fn_const_params, local_consts)
                    {
                        let trips = if *inclusive { end_n + 1 } else { end_n };
                        let has_direct_push = body.iter().any(|bs| is_direct_push_stmt(bs, var));
                        if start_zero && has_direct_push && trips <= cap {
                            ok = true;
                        }
                    }
                }
                if !ok {
                    loop_push_bound_ok = false;
                }
            }
            _ => {
                // Any other push inside an if/match/nested loop -> reject!
                return false;
            }
        }
    }

    if loop_push_loops > 0 {
        loop_push_loops == 1 && straight_line_pushes == 0 && loop_push_bound_ok
    } else {
        straight_line_pushes <= cap
    }
}

fn can_reach(start: &str, target: &str, graph: &HashMap<String, &HashSet<String>>) -> bool {
    let mut visited: HashSet<&str> = HashSet::new();
    let mut stack: Vec<&str> = Vec::new();
    if let Some(callees) = graph.get(start) {
        for c in *callees {
            stack.push(c.as_str());
        }
    }
    while let Some(cur) = stack.pop() {
        if cur == target {
            return true;
        }
        if visited.insert(cur) {
            if let Some(callees) = graph.get(cur) {
                for c in *callees {
                    stack.push(c.as_str());
                }
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn collect_program_items<'a>(
    items: &'a [Item],
    no_alloc: bool,
    out: &mut Vec<CollectedFn<'a>>,
    const_names: &mut HashSet<String>,
    const_vals: &mut HashMap<String, Option<i128>>,
    type_refinements: &mut HashMap<String, (TypeExpr, Expr)>,
    spec_fns: &mut HashSet<String>,
    struct_invs: &mut HashMap<String, Vec<Expr>>,
    extern_specs: &mut Vec<&'a ExternSpecDecl>,
    extern_libs: &mut HashSet<String>,
    extern_methods: &mut HashSet<String>,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                let mod_no_alloc = no_alloc
                    || m.directives
                        .iter()
                        .any(|d| matches!(d, Directive::NoAlloc { .. }));
                collect_program_items(
                    &m.items,
                    mod_no_alloc,
                    out,
                    const_names,
                    const_vals,
                    type_refinements,
                    spec_fns,
                    struct_invs,
                    extern_specs,
                    extern_libs,
                    extern_methods,
                );
            }
            ItemKind::Const(c) => {
                const_names.insert(c.name.clone());
                let flat: HashMap<String, i128> = const_vals
                    .iter()
                    .filter_map(|(k, v)| v.map(|val| (k.clone(), val)))
                    .collect();
                let val = eval_const_i128(&c.value, &flat);
                // C3/C4: Tombstone collisions or non-integer consts so another module's
                // same-named integer const can never leak into this symbol!
                const_vals
                    .entry(c.name.clone())
                    .and_modify(|slot| {
                        if *slot != val {
                            *slot = None;
                        }
                    })
                    .or_insert(val);
            }
            ItemKind::TypeAlias(ta) => {
                if let Some(ref pred) = ta.refinement {
                    type_refinements.insert(ta.name.clone(), (ta.target.clone(), pred.clone()));
                }
            }
            ItemKind::Struct(st) => {
                if st.generics.is_empty() && !st.invariants.is_empty() {
                    struct_invs.insert(st.name.clone(), st.invariants.clone());
                }
            }
            ItemKind::Fn(f) => {
                if f.modifiers.is_spec {
                    spec_fns.insert(f.name.clone());
                }
                let is_generic = !f.generics.is_empty();
                out.push(CollectedFn {
                    key: f.name.clone(),
                    owner: None,
                    no_alloc,
                    is_generic,
                    decl: f,
                });
            }
            ItemKind::Impl(im) => {
                let owner = type_expr_name(&im.target_ty);
                let impl_generic = !im.generics.is_empty();
                for m in &im.methods {
                    let key = format!("{owner}::{}", m.name);
                    if m.modifiers.is_spec {
                        spec_fns.insert(m.name.clone());
                        spec_fns.insert(key.clone());
                    }
                    let is_generic = impl_generic || !m.generics.is_empty();
                    out.push(CollectedFn {
                        key,
                        owner: Some(owner.clone()),
                        no_alloc,
                        is_generic,
                        decl: m,
                    });
                }
            }
            ItemKind::Extend(ex) => {
                let owner = type_expr_name(&ex.target_ty);
                for m in &ex.methods {
                    let key = format!("{owner}::{}", m.name);
                    if m.modifiers.is_spec {
                        spec_fns.insert(m.name.clone());
                        spec_fns.insert(key.clone());
                    }
                    let is_generic = !m.generics.is_empty();
                    out.push(CollectedFn {
                        key,
                        owner: Some(owner.clone()),
                        no_alloc,
                        is_generic,
                        decl: m,
                    });
                }
            }
            ItemKind::ExternSpec(es) => {
                extern_libs.insert(es.lib_name.clone());
                extern_specs.push(es);
                for m in &es.methods {
                    extern_methods.insert(m.name.clone());
                    extern_methods.insert(format!("{}::{}", es.lib_name, m.name));
                }
            }
            _ => {}
        }
    }
}

/// Splits top-level logical conjunctions (`a && b && c`) into individual conjuncts.
pub fn split_conjunctions(expr: &Expr) -> Vec<&Expr> {
    let mut out = Vec::new();
    fn rec<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
        if let ExprKind::Binary {
            op: BinOp::And,
            left,
            right,
        } = &e.kind
        {
            rec(left, out);
            rec(right, out);
        } else {
            out.push(e);
        }
    }
    rec(expr, &mut out);
    out
}

/// Evaluates constant integer expressions (including `Int64::MAX`, `Int64::MIN`, `UInt64::MAX`,
/// negated literals, and `const` identifiers) to `i128` for range bound extraction.
pub fn eval_const_i128(expr: &Expr, const_vals: &HashMap<String, i128>) -> Option<i128> {
    match &expr.kind {
        ExprKind::IntLit(raw) => parse_int_lit_i128(raw),
        ExprKind::Ident(n) => const_vals.get(n).copied(),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            expr: inner,
        } => eval_const_i128(inner, const_vals)?.checked_neg(),
        ExprKind::Path { base, member } => {
            if let ExprKind::Ident(tname) = &base.kind {
                match (tname.as_str(), member.as_str()) {
                    ("Int8" | "I8", "MIN") => Some(i8::MIN as i128),
                    ("Int8" | "I8", "MAX") => Some(i8::MAX as i128),
                    ("Int16" | "I16", "MIN") => Some(i16::MIN as i128),
                    ("Int16" | "I16", "MAX") => Some(i16::MAX as i128),
                    ("Int32" | "I32", "MIN") => Some(i32::MIN as i128),
                    ("Int32" | "I32", "MAX") => Some(i32::MAX as i128),
                    ("Int" | "Int64" | "I64" | "ISize", "MIN") => Some(i64::MIN as i128),
                    ("Int" | "Int64" | "I64" | "ISize", "MAX") => Some(i64::MAX as i128),
                    ("Int128" | "I128", "MIN") => Some(i128::MIN),
                    ("Int128" | "I128", "MAX") => Some(i128::MAX),
                    ("UInt8" | "U8" | "Byte", "MIN") => Some(0),
                    ("UInt8" | "U8" | "Byte", "MAX") => Some(u8::MAX as i128),
                    ("UInt16" | "U16", "MIN") => Some(0),
                    ("UInt16" | "U16", "MAX") => Some(u16::MAX as i128),
                    ("UInt32" | "U32", "MIN") => Some(0),
                    ("UInt32" | "U32", "MAX") => Some(u32::MAX as i128),
                    ("UInt" | "UInt64" | "U64" | "Size" | "USize", "MIN") => Some(0),
                    ("UInt" | "UInt64" | "U64" | "Size" | "USize", "MAX") => Some(u64::MAX as i128),
                    ("UInt128" | "U128", "MIN") => Some(0),
                    _ => None,
                }
            } else {
                None
            }
        }
        ExprKind::Binary { op, left, right } => {
            // H11: Reject constant-folding binary ops involving explicit narrow integer
            // suffixes (`_u8`, `_i8`, `_u16`, `_i16`, `_u32`, `_i32`) where runtime wraps
            // at the narrow bit-width (e.g. `255_u8 << 4` is `240`, not `4080`).
            let narrow_bounds = expr_narrow_int_bounds(left).or_else(|| expr_narrow_int_bounds(right));
            let l = eval_const_i128(left, const_vals)?;
            let r = eval_const_i128(right, const_vals)?;
            let res = match op {
                BinOp::Add => l.checked_add(r)?,
                BinOp::Sub => l.checked_sub(r)?,
                BinOp::Mul => l.checked_mul(r)?,
                BinOp::Div if r != 0 => l.checked_div(r)?,
                BinOp::Rem if r != 0 => l.checked_rem(r)?,
                BinOp::Shl if (0..127).contains(&r) => {
                    if let Some((bits, _, _)) = narrow_bounds {
                        if r >= bits as i128 {
                            return None;
                        }
                    }
                    l.checked_shl(r as u32)?
                }
                BinOp::Shr if (0..127).contains(&r) => {
                    if let Some((bits, _, _)) = narrow_bounds {
                        if r >= bits as i128 {
                            return None;
                        }
                    }
                    l.checked_shr(r as u32)?
                }
                _ => return None,
            };
            if let Some((_, min_v, max_v)) = narrow_bounds {
                if res < min_v || res > max_v {
                    return None;
                }
            }
            Some(res)
        }
        _ => None,
    }
}

fn parse_int_lit_i128(raw: &str) -> Option<i128> {
    let body = raw
        .strip_suffix("_u8")
        .or_else(|| raw.strip_suffix("_u16"))
        .or_else(|| raw.strip_suffix("_u32"))
        .or_else(|| raw.strip_suffix("_u64"))
        .or_else(|| raw.strip_suffix("_u128"))
        .or_else(|| raw.strip_suffix("_i8"))
        .or_else(|| raw.strip_suffix("_i16"))
        .or_else(|| raw.strip_suffix("_i32"))
        .or_else(|| raw.strip_suffix("_i64"))
        .or_else(|| raw.strip_suffix("_i128"))
        .unwrap_or(raw);
    let clean: String = body.chars().filter(|&c| c != '_').collect();
    if clean.is_empty() {
        return None;
    }
    if let Some(hex) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X")) {
        i128::from_str_radix(hex, 16).ok()
    } else if let Some(bin) = clean.strip_prefix("0b").or_else(|| clean.strip_prefix("0B")) {
        i128::from_str_radix(bin, 2).ok()
    } else if let Some(oct) = clean.strip_prefix("0o").or_else(|| clean.strip_prefix("0O")) {
        i128::from_str_radix(oct, 8).ok()
    } else {
        clean.parse::<i128>().ok()
    }
}

fn flip_cmp(op: BinOp) -> BinOp {
    match op {
        BinOp::Lt => BinOp::Gt,
        BinOp::Le => BinOp::Ge,
        BinOp::Gt => BinOp::Lt,
        BinOp::Ge => BinOp::Le,
        other => other,
    }
}

fn negate_cmp(op: BinOp) -> Option<BinOp> {
    match op {
        BinOp::Eq => Some(BinOp::Ne),
        BinOp::Ne => Some(BinOp::Eq),
        BinOp::Lt => Some(BinOp::Ge),
        BinOp::Le => Some(BinOp::Gt),
        BinOp::Gt => Some(BinOp::Le),
        BinOp::Ge => Some(BinOp::Lt),
        _ => None,
    }
}

/// Extracts constant integer bounds on `target_var` from a verified predicate expression
/// (handling conjunctions `&&`, chained comparisons desugared to `&&`, `var op C`, `C op var`,
/// and negated comparisons `!(var op C)`).
pub fn extract_bounds_from_expr(
    expr: &Expr,
    target_var: &str,
    const_vals: &HashMap<String, i128>,
    bound: &mut IntRangeBound,
) {
    for part in split_conjunctions(expr) {
        match &part.kind {
            ExprKind::Binary { op, left, right }
                if matches!(
                    op,
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
                ) =>
            {
                if matches!(&left.kind, ExprKind::Ident(n) if n == target_var) {
                    if let Some(c) = eval_const_i128(right, const_vals) {
                        bound.apply_cmp(*op, c);
                    }
                } else if matches!(&right.kind, ExprKind::Ident(n) if n == target_var) {
                    if let Some(c) = eval_const_i128(left, const_vals) {
                        bound.apply_cmp(flip_cmp(*op), c);
                    }
                }
            }
            ExprKind::Unary {
                op: UnaryOp::Not,
                expr: inner,
            } => {
                if let ExprKind::Binary { op, left, right } = &inner.kind {
                    if let Some(neg_op) = negate_cmp(*op) {
                        if matches!(&left.kind, ExprKind::Ident(n) if n == target_var) {
                            if let Some(c) = eval_const_i128(right, const_vals) {
                                bound.apply_cmp(neg_op, c);
                            }
                        } else if matches!(&right.kind, ExprKind::Ident(n) if n == target_var) {
                            if let Some(c) = eval_const_i128(left, const_vals) {
                                bound.apply_cmp(flip_cmp(neg_op), c);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Substitutes identifier `from` with `to` in a pure refinement/contract expression.
pub fn subst_ident_in_expr(expr: &Expr, from: &str, to: &str) -> Expr {
    let kind = match &expr.kind {
        ExprKind::Ident(n) if n == from => ExprKind::Ident(to.to_string()),
        ExprKind::Unary { op, expr: inner } => ExprKind::Unary {
            op: *op,
            expr: Box::new(subst_ident_in_expr(inner, from, to)),
        },
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op: *op,
            left: Box::new(subst_ident_in_expr(left, from, to)),
            right: Box::new(subst_ident_in_expr(right, from, to)),
        },
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav,
        } => ExprKind::FieldAccess {
            base: Box::new(subst_ident_in_expr(base, from, to)),
            field: field.clone(),
            safe_nav: *safe_nav,
        },
        ExprKind::Path { base, member } => ExprKind::Path {
            base: Box::new(subst_ident_in_expr(base, from, to)),
            member: member.clone(),
        },
        ExprKind::Call {
            callee,
            type_args,
            args,
            block,
        } => ExprKind::Call {
            callee: Box::new(subst_ident_in_expr(callee, from, to)),
            type_args: type_args.clone(),
            args: args
                .iter()
                .map(|a| Arg {
                    name: a.name.clone(),
                    value: subst_ident_in_expr(&a.value, from, to),
                    span: a.span,
                })
                .collect(),
            block: block.clone(),
        },
        _ => expr.kind.clone(),
    };
    Expr {
        kind,
        span: expr.span,
    }
}

/// Rewrites struct invariant expressions (`@field` and `self`) to reference struct parameter `target`.
pub fn rewrite_self_to_ident(expr: &Expr, target: &str) -> Expr {
    let kind = match &expr.kind {
        ExprKind::FieldRef(field) => ExprKind::FieldAccess {
            base: Box::new(Expr {
                kind: ExprKind::Ident(target.to_string()),
                span: expr.span,
            }),
            field: field.clone(),
            safe_nav: false,
        },
        ExprKind::Ident(n) if n == "self" => ExprKind::Ident(target.to_string()),
        ExprKind::Unary { op, expr: inner } => ExprKind::Unary {
            op: *op,
            expr: Box::new(rewrite_self_to_ident(inner, target)),
        },
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op: *op,
            left: Box::new(rewrite_self_to_ident(left, target)),
            right: Box::new(rewrite_self_to_ident(right, target)),
        },
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav,
        } => ExprKind::FieldAccess {
            base: Box::new(rewrite_self_to_ident(base, target)),
            field: field.clone(),
            safe_nav: *safe_nav,
        },
        ExprKind::Path { base, member } => ExprKind::Path {
            base: Box::new(rewrite_self_to_ident(base, target)),
            member: member.clone(),
        },
        _ => expr.kind.clone(),
    };
    Expr {
        kind,
        span: expr.span,
    }
}

fn is_ghost_or_spec_field(name: &str) -> bool {
    matches!(
        name,
        "view"
            | "to_int"
            | "trunc_div"
            | "to_u128"
            | "to_i128"
            | "to_u64_exact"
            | "to_i64_exact"
            | "count"
            | "sum"
    )
}

fn is_safe_assume_field_method(name: &str) -> bool {
    matches!(
        name,
        "len" | "length" | "size" | "empty?" | "is_empty?" | "capacity"
    )
}

fn is_int_type_name(name: &str) -> bool {
    matches!(
        name,
        "Int128"
            | "I128"
            | "Int"
            | "Int64"
            | "I64"
            | "ISize"
            | "Int32"
            | "I32"
            | "Int16"
            | "I16"
            | "Int8"
            | "I8"
            | "UInt128"
            | "U128"
            | "UInt"
            | "UInt64"
            | "U64"
            | "Size"
            | "USize"
            | "UInt32"
            | "U32"
            | "UInt16"
            | "U16"
            | "UInt8"
            | "U8"
            | "Byte"
    )
}

fn infer_assume_base_ty(
    expr: &Expr,
    allowed_types: &HashMap<String, AssumeBaseTy>,
    struct_fields: &HashMap<String, HashMap<String, AssumeBaseTy>>,
) -> AssumeBaseTy {
    match &expr.kind {
        ExprKind::Ident(n) => allowed_types
            .get(n)
            .cloned()
            .unwrap_or(AssumeBaseTy::Other),
        ExprKind::FieldRef(field) => match allowed_types.get("self") {
            Some(AssumeBaseTy::Struct(sname)) => struct_fields
                .get(sname)
                .and_then(|fm| fm.get(field))
                .cloned()
                .unwrap_or(AssumeBaseTy::Other),
            _ => AssumeBaseTy::Other,
        },
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav: false,
        } => match infer_assume_base_ty(base, allowed_types, struct_fields) {
            AssumeBaseTy::Struct(sname) => struct_fields
                .get(&sname)
                .and_then(|fm| fm.get(field))
                .cloned()
                .unwrap_or(AssumeBaseTy::Other),
            _ => AssumeBaseTy::Other,
        },
        _ => AssumeBaseTy::Other,
    }
}

/// Strictly validates that an expression is 100% pure, side-effect-free, non-trapping,
/// non-allocating, free of `forall`/`old(...)`/`spec` calls/ghost methods/paren-free 0-arg
/// method calls, and only references bound identifiers in `allowed_types` or constants.
pub fn is_safe_assume_expr(
    expr: &Expr,
    allowed_types: &HashMap<String, AssumeBaseTy>,
    struct_fields: &HashMap<String, HashMap<String, AssumeBaseTy>>,
    const_names: &HashSet<String>,
    spec_fns: &HashSet<String>,
) -> bool {
    match &expr.kind {
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::BoolLit(_) => true,
        ExprKind::Ident(n) => {
            !spec_fns.contains(n)
                && (allowed_types.contains_key(n) || const_names.contains(n))
        }
        ExprKind::FieldRef(field) => match allowed_types.get("self") {
            Some(AssumeBaseTy::Struct(sname)) => struct_fields
                .get(sname)
                .is_some_and(|fm| fm.contains_key(field)),
            _ => false,
        },
        ExprKind::Path { base, member } => {
            if let ExprKind::Ident(tname) = &base.kind {
                is_int_type_name(tname) && matches!(member.as_str(), "MIN" | "MAX")
            } else {
                false
            }
        }
        ExprKind::Unary { op, expr: inner } => {
            matches!(op, UnaryOp::Not | UnaryOp::Neg)
                && is_safe_assume_expr(inner, allowed_types, struct_fields, const_names, spec_fns)
        }
        ExprKind::Binary { op, left, right } => {
            if matches!(op, BinOp::Coalesce | BinOp::In) {
                return false;
            }
            // M15: Never allow `String + String` (heap allocation) inside `@llvm.assume`!
            if matches!(op, BinOp::Add) {
                let is_non_numeric = |e: &Expr| -> bool {
                    match &e.kind {
                        ExprKind::StringLit(_) | ExprKind::InterpolatedString(_) => true,
                        ExprKind::Ident(n) => {
                            matches!(allowed_types.get(n), Some(AssumeBaseTy::Other))
                        }
                        ExprKind::FieldRef(f) => match allowed_types.get("self") {
                            Some(AssumeBaseTy::Struct(sname)) => matches!(
                                struct_fields.get(sname).and_then(|fm| fm.get(f)),
                                Some(AssumeBaseTy::Other)
                            ),
                            _ => false,
                        },
                        _ => false,
                    }
                };
                if is_non_numeric(left) || is_non_numeric(right) {
                    return false;
                }
            }
            if matches!(op, BinOp::Div | BinOp::Rem) {
                let rhs_safe = match &right.kind {
                    ExprKind::IntLit(raw) => parse_int_lit_i128(raw).is_some_and(|v| v > 0),
                    _ => false,
                };
                if !rhs_safe {
                    return false;
                }
            }
            if matches!(op, BinOp::Shl | BinOp::Shr) {
                let shift_safe = match &right.kind {
                    ExprKind::IntLit(raw) => {
                        parse_int_lit_i128(raw).is_some_and(|v| (0..8).contains(&v))
                    }
                    _ => false,
                };
                if !shift_safe {
                    return false;
                }
            }
            is_safe_assume_expr(left, allowed_types, struct_fields, const_names, spec_fns)
                && is_safe_assume_expr(right, allowed_types, struct_fields, const_names, spec_fns)
        }
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav: false,
        } => {
            if field.ends_with('!') || is_ghost_or_spec_field(field) || spec_fns.contains(field) {
                return false;
            }
            if !is_safe_assume_expr(base, allowed_types, struct_fields, const_names, spec_fns) {
                return false;
            }
            // Strictly allow ONLY actual struct data fields OR safe built-in aggregate length/empty getters!
            // Paren-free 0-arg method calls (e.g. `opt.unwrap`, `s.panic_now`) are ALWAYS rejected!
            match infer_assume_base_ty(base, allowed_types, struct_fields) {
                AssumeBaseTy::Struct(sname) => struct_fields
                    .get(&sname)
                    .is_some_and(|fm| fm.contains_key(field)),
                AssumeBaseTy::AggregateWithLen => is_safe_assume_field_method(field),
                AssumeBaseTy::Other => false,
            }
        }
        ExprKind::Call {
            callee,
            args,
            block: None,
            ..
        } => {
            if !args.is_empty() {
                return false;
            }
            match &callee.kind {
                ExprKind::FieldAccess {
                    base,
                    field,
                    safe_nav: false,
                } => {
                    is_safe_assume_field_method(field)
                        && matches!(
                            infer_assume_base_ty(base, allowed_types, struct_fields),
                            AssumeBaseTy::AggregateWithLen
                        )
                        && is_safe_assume_expr(
                            base,
                            allowed_types,
                            struct_fields,
                            const_names,
                            spec_fns,
                        )
                }
                _ => false,
            }
        }
        _ => false,
    }
}

pub fn collect_type_refinements(items: &[Item], out: &mut HashMap<String, (TypeExpr, Expr)>) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => collect_type_refinements(&m.items, out),
            ItemKind::TypeAlias(ta) => {
                if let Some(ref pred) = ta.refinement {
                    out.insert(ta.name.clone(), (ta.target.clone(), pred.clone()));
                }
            }
            _ => {}
        }
    }
}

pub fn collect_const_i128s(items: &[Item], out: &mut HashMap<String, i128>) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => collect_const_i128s(&m.items, out),
            ItemKind::Const(c) => {
                if let Some(v) = eval_const_i128(&c.value, out) {
                    out.insert(c.name.clone(), v);
                }
            }
            _ => {}
        }
    }
}

/// Extracts integer range bounds for all parameters of a verified function from both
/// named refined type aliases (`type PositiveU64 = UInt64 where self > 0`) and `requires` clauses
/// (including desugared inline `x: T where ...`).
pub fn extract_fn_param_bounds(
    f: &FnDecl,
    type_refinements: &HashMap<String, (TypeExpr, Expr)>,
    checked_aliases: &HashMap<String, Ty>,
    const_vals: &HashMap<String, i128>,
) -> HashMap<String, IntRangeBound> {
    let mut out = HashMap::new();
    for p in &f.params {
        if let Param::Regular { name, ty, .. } = p {
            let rty = resolve_ty_with_aliases(ty, checked_aliases);
            let Some(mut bound) = IntRangeBound::from_ty(&rty) else {
                continue;
            };
            let alias_name = type_expr_name(ty);
            if let Some((_, ref_expr)) = type_refinements.get(&alias_name) {
                extract_bounds_from_expr(ref_expr, "self", const_vals, &mut bound);
            }
            for c in &f.contracts {
                if matches!(c.kind, ContractKind::Requires) {
                    extract_bounds_from_expr(&c.expr, name, const_vals, &mut bound);
                }
            }
            if bound.is_tighter_than_full() {
                out.insert(name.clone(), bound);
            }
        }
    }
    out
}

fn resolve_ty_with_aliases(ty: &TypeExpr, aliases: &HashMap<String, Ty>) -> Ty {
    match &ty.kind {
        TypeKind::Named { path, .. } => {
            let name = path.last().map(String::as_str).unwrap_or("");
            match name {
                "Int" | "Int64" | "I64" => Ty::Int64,
                "Int32" | "I32" => Ty::Int32,
                "Int16" | "I16" => Ty::Int16,
                "Int8" | "I8" => Ty::Int8,
                "UInt" | "UInt64" | "U64" | "Size" | "USize" => Ty::UInt64,
                "UInt32" | "U32" => Ty::UInt32,
                "UInt16" | "U16" => Ty::UInt16,
                "UInt8" | "U8" | "Byte" => Ty::UInt8,
                _ => aliases.get(name).cloned().unwrap_or(Ty::Unknown),
            }
        }
        TypeKind::Mut(inner) => resolve_ty_with_aliases(inner, aliases),
        _ => Ty::Unknown,
    }
}

#[allow(clippy::too_many_arguments)]
fn extract_callee_ensures_fact(
    f: &FnDecl,
    is_extern_spec: bool,
    checked: &CheckedProgram,
    type_refinements: &HashMap<String, (TypeExpr, Expr)>,
    struct_field_types: &HashMap<String, HashMap<String, AssumeBaseTy>>,
    const_names: &HashSet<String>,
    const_vals: &HashMap<String, i128>,
    spec_fns: &HashSet<String>,
) -> Option<CalleeEnsuresFact> {
    if !is_extern_spec && (!f.modifiers.is_verified || f.modifiers.trusted_reason.is_some()) {
        return None;
    }
    let ret_binding = f
        .ret
        .as_ref()
        .and_then(|r| r.binding.clone())
        .unwrap_or_else(|| "result".to_string());

    let ret_assume_ty = f
        .ret
        .as_ref()
        .map(|r| AssumeBaseTy::from_ty(&resolve_simple_ty(&r.ty, checked)))
        .unwrap_or(AssumeBaseTy::Other);

    let mut allowed_types = HashMap::new();
    allowed_types.insert(ret_binding.clone(), ret_assume_ty.clone());
    allowed_types.insert("result".to_string(), ret_assume_ty);
    let mut param_names = Vec::new();
    for p in &f.params {
        if let Param::Regular { mode, name, ty, .. } = p {
            param_names.push((*mode, name.clone()));
            if *mode != ParamMode::Mut {
                let pty = resolve_simple_ty(ty, checked);
                allowed_types.insert(name.clone(), AssumeBaseTy::from_ty(&pty));
            }
        }
    }

    let mut ensures_exprs = Vec::new();
    let mut ret_bound = f.ret.as_ref().and_then(|r| {
        let rty = resolve_simple_ty(&r.ty, checked);
        let mut b = IntRangeBound::from_ty(&rty)?;
        let alias_name = type_expr_name(&r.ty);
        if let Some((_, ref_expr)) = type_refinements.get(&alias_name) {
            extract_bounds_from_expr(ref_expr, "self", const_vals, &mut b);
            let rewritten = subst_ident_in_expr(ref_expr, "self", &ret_binding);
            for part in split_conjunctions(&rewritten) {
                if is_safe_assume_expr(
                    part,
                    &allowed_types,
                    struct_field_types,
                    const_names,
                    spec_fns,
                ) {
                    ensures_exprs.push(part.clone());
                }
            }
        }
        Some(b)
    });

    for c in &f.contracts {
        if matches!(c.kind, ContractKind::Ensures) {
            for part in split_conjunctions(&c.expr) {
                if let Some(ref mut b) = ret_bound {
                    extract_bounds_from_expr(part, &ret_binding, const_vals, b);
                    if ret_binding != "result" {
                        extract_bounds_from_expr(part, "result", const_vals, b);
                    }
                }
                if is_safe_assume_expr(
                    part,
                    &allowed_types,
                    struct_field_types,
                    const_names,
                    spec_fns,
                ) {
                    ensures_exprs.push(part.clone());
                }
            }
        }
    }

    let ret_bound = ret_bound.filter(|b| b.is_tighter_than_full());
    if ensures_exprs.is_empty() && ret_bound.is_none() {
        return None;
    }
    Some(CalleeEnsuresFact {
        ret_binding,
        param_names,
        ensures_exprs,
        ret_bound,
        is_extern_spec,
    })
}

pub(crate) fn type_expr_name(ty: &TypeExpr) -> String {
    match &ty.kind {
        TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
        TypeKind::Any(inner) | TypeKind::Mut(inner) | TypeKind::Optional(inner) => {
            type_expr_name(inner)
        }
        _ => String::new(),
    }
}

fn resolve_simple_ty(ty: &TypeExpr, checked: &CheckedProgram) -> Ty {
    match &ty.kind {
        TypeKind::Named { path, args } => {
            let name = path.last().map(|s| s.as_str()).unwrap_or("");
            match name {
                "Int" | "Int64" | "I64" => Ty::Int64,
                "Int32" | "I32" => Ty::Int32,
                "Int16" | "I16" => Ty::Int16,
                "Int8" | "I8" => Ty::Int8,
                "UInt" | "UInt64" | "U64" | "Size" | "USize" => Ty::UInt64,
                "UInt32" | "U32" => Ty::UInt32,
                "UInt16" | "U16" => Ty::UInt16,
                "UInt8" | "U8" | "Byte" => Ty::UInt8,
                "Float" | "Float64" | "F64" => Ty::Float64,
                "Float32" | "F32" => Ty::Float32,
                "Bool" => Ty::Bool,
                "Char" => Ty::Char,
                "Unit" | "Void" => Ty::Unit,
                "String" => Ty::String,
                "StrView" => Ty::Str,
                "Bytes" | "Slice" => Ty::Bytes,
                "Path" => Ty::Path,
                "CStr" => Ty::CStr,
                "RawPtr" | "Ptr" => Ty::RawPtr,
                "Region" | "Arena" => Ty::Region,
                "Array" => {
                    let inner = args
                        .first()
                        .and_then(|a| match a {
                            TypeArg::Type(t) => Some(resolve_simple_ty(t, checked)),
                            _ => None,
                        })
                        .unwrap_or(Ty::Unknown);
                    Ty::Array(Box::new(inner))
                }
                "FixedArray" => {
                    let inner = args
                        .first()
                        .and_then(|a| match a {
                            TypeArg::Type(t) => Some(resolve_simple_ty(t, checked)),
                            _ => None,
                        })
                        .unwrap_or(Ty::Unknown);
                    Ty::FixedArray(Box::new(inner), None)
                }
                "Map" => {
                    let k = args
                        .first()
                        .and_then(|a| match a {
                            TypeArg::Type(t) => Some(resolve_simple_ty(t, checked)),
                            _ => None,
                        })
                        .unwrap_or(Ty::Unknown);
                    let v = args
                        .get(1)
                        .and_then(|a| match a {
                            TypeArg::Type(t) => Some(resolve_simple_ty(t, checked)),
                            _ => None,
                        })
                        .unwrap_or(Ty::Unknown);
                    Ty::Map(Box::new(k), Box::new(v))
                }
                "Pool" => Ty::Pool(Box::new(Ty::Unknown)),
                "Handle" => Ty::Handle(Box::new(Ty::Unknown)),
                "Option" => {
                    let inner = args
                        .first()
                        .and_then(|a| match a {
                            TypeArg::Type(t) => Some(resolve_simple_ty(t, checked)),
                            _ => None,
                        })
                        .unwrap_or(Ty::Unknown);
                    Ty::Option(Box::new(inner))
                }
                "Result" => Ty::Result(Box::new(Ty::Unknown), Box::new(Ty::Unknown)),
                _ => {
                    if let Some(alias) = checked.type_aliases.get(name) {
                        alias.clone()
                    } else if let Some(st) = checked.structs.get(name) {
                        Ty::Struct {
                            name: st.name.clone(),
                            is_view: st.is_view,
                        }
                    } else if checked.enums.contains_key(name) {
                        Ty::Enum(name.to_string())
                    } else {
                        Ty::Unknown
                    }
                }
            }
        }
        TypeKind::Optional(inner) => Ty::Option(Box::new(resolve_simple_ty(inner, checked))),
        TypeKind::Mut(inner) => resolve_simple_ty(inner, checked),
        TypeKind::Tuple(elems) => {
            Ty::Tuple(elems.iter().map(|t| resolve_simple_ty(t, checked)).collect())
        }
        TypeKind::Fn { params, ret } => Ty::Fn {
            params: params
                .iter()
                .map(|t| resolve_simple_ty(t, checked))
                .collect(),
            ret: Box::new(resolve_simple_ty(ret, checked)),
        },
        _ => Ty::Unknown,
    }
}

fn is_scalar_ty(ty: &Ty) -> bool {
    matches!(
        ty.base_ty(),
        Ty::Int64
            | Ty::Int32
            | Ty::Int16
            | Ty::Int8
            | Ty::UInt64
            | Ty::UInt32
            | Ty::UInt16
            | Ty::UInt8
            | Ty::Float64
            | Ty::Float32
            | Ty::Bool
            | Ty::Char
            | Ty::Unit
    )
}

fn is_int_ty(ty: &Ty) -> bool {
    matches!(
        ty.base_ty(),
        Ty::Int64
            | Ty::Int32
            | Ty::Int16
            | Ty::Int8
            | Ty::UInt64
            | Ty::UInt32
            | Ty::UInt16
            | Ty::UInt8
    )
}

fn is_impure_capability_ty(ty: &Ty) -> bool {
    match ty.base_ty() {
        Ty::Region | Ty::Pool(_) | Ty::RawPtr | Ty::CStr | Ty::Fn { .. } => true,
        Ty::Struct { name, .. } => matches!(
            name.as_str(),
            "Clock" | "Env" | "File" | "Ffi" | "Region" | "Arena" | "TaskScope" | "Rng" | "Rand"
                | "Mem" | "Atomic"
        ),
        _ => false,
    }
}

fn is_droppable_ty(ty: &Ty, index: &SharedIndex<'_>) -> bool {
    match ty.base_ty() {
        Ty::String | Ty::Array(_) | Ty::Map(_, _) | Ty::Pool(_) | Ty::Region | Ty::Path => true,
        Ty::Struct { name, is_view } => !*is_view && index.droppable_types.contains(name),
        Ty::Option(inner) => is_droppable_ty(inner, index),
        Ty::Result(ok, err) => is_droppable_ty(ok, index) || is_droppable_ty(err, index),
        Ty::Tuple(elems) => elems.iter().any(|t| is_droppable_ty(t, index)),
        _ => false,
    }
}

fn is_pure_math_method(name: &str) -> bool {
    matches!(
        name,
        "sqrt"
            | "cbrt"
            | "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "atan2"
            | "sinh"
            | "cosh"
            | "tanh"
            | "exp"
            | "ln"
            | "log"
            | "log2"
            | "log10"
            | "pow"
            | "fmod"
            | "hypot"
            | "floor"
            | "ceil"
            | "round"
            | "trunc"
            | "abs"
            | "min"
            | "max"
            | "clamp"
            | "nan?"
            | "is_nan?"
            | "finite?"
            | "is_finite?"
            | "inf?"
            | "is_inf?"
            | "to_u8"
            | "to_u16"
            | "to_u32"
            | "to_u64"
            | "to_size"
            | "to_i8"
            | "to_i16"
            | "to_i32"
            | "to_i64"
            | "to_int"
            | "to_f32"
            | "to_f64"
            | "to_float"
            | "to_bits"
            | "from_bits"
            | "count_ones"
            | "leading_zeros"
            | "trailing_zeros"
            | "rotate_left"
            | "rotate_right"
            | "swap_bytes"
            | "reverse_bits"
            | "even?"
            | "odd?"
            | "zero?"
            | "positive?"
            | "negative?"
    )
}

fn is_readonly_aggregate_method(name: &str) -> bool {
    matches!(
        name,
        "len"
            | "length"
            | "size"
            | "empty?"
            | "is_empty?"
            | "get"
            | "first"
            | "last"
            | "byte_at"
            | "char_at"
            | "contains?"
            | "starts_with?"
            | "ends_with?"
            | "as_str"
            | "as_bytes"
            | "capacity"
            | "is_some?"
            | "is_none?"
            | "some?"
            | "none?"
            | "ok?"
            | "err?"
            | "is_ok?"
            | "is_err?"
            | "unwrap_or"
    )
}

fn is_impure_builtin_name(name: &str) -> bool {
    name.ends_with('!')
        || matches!(
            name,
            "puts"
                | "print"
                | "eputs"
                | "eprint"
                | "dbg"
                | "assert"
                | "panic"
                | "abort"
                | "exit"
                | "task_scope"
                | "spawn"
                | "join"
                | "sleep"
                | "freeze"
                | "new"
                | "with_capacity"
                | "alloc"
                | "free"
                | "realloc"
                | "dealloc"
                | "read"
                | "write"
                | "open"
                | "close"
                | "to_string"
                | "to_owned"
                | "clone"
                | "concat"
                | "format"
        )
}

fn is_impure_module_or_type(name: &str) -> bool {
    matches!(
        name,
        "Clock"
            | "Env"
            | "File"
            | "Ffi"
            | "Mem"
            | "Atomic"
            | "Io"
            | "Process"
            | "Net"
            | "Tcp"
            | "Udp"
            | "Http"
            | "Fs"
            | "Dir"
            | "Os"
            | "Rand"
            | "Rng"
            | "System"
            | "Console"
            | "Region"
            | "Arena"
            | "Pool"
    )
}

struct FnWalker<'a> {
    f: &'a CollectedFn<'a>,
    index: &'a SharedIndex<'a>,
    cfg: &'a OptConfig,
    purity: Purity,
    callees: HashSet<String>,
    stmt_count: usize,
    loop_depth: usize,
    has_loops: bool,
    has_unbounded_loop: bool,
    has_nested_loops: bool,
    has_trusted: bool,
    has_defer: bool,
    has_task_scope: bool,
    has_trapping: bool,
    has_droppable_local: bool,
    has_free_or_unknown_call: bool,
    has_sync_or_io_call: bool,
    has_addr_of_or_raw_ptr: bool,
    has_uses_param: bool,
    uses_self: bool,
    static_method_calls: HashSet<String>,
    local_types: HashMap<String, Ty>,
    fn_param_bounds: HashMap<String, IntRangeBound>,
    param_names: HashSet<String>,
    mut_param_idx_by_name: HashMap<String, usize>,
    borrow_params: HashSet<String>,
    mutated_params: HashSet<String>,
    borrow_readonly_deps: Vec<(String, String, String)>,
    all_mutated_params: HashSet<String>,
    captured_params: HashSet<String>,
    self_captured: bool,
    capture_deps: Vec<(CaptureEntity, String, CaptureEntity)>,
    aliased_entities: Vec<AliasEntity>,
    alias_edges: Vec<(AliasEntity, AliasEntity)>,
    vectorizable_loops: Vec<CandidateVecLoop>,
    parallel_loops: Vec<CandidateParLoop>,
    non_wrapping_inc_spans: Vec<Span>,
    // Track simple local scalar initializations for loop analysis: var -> (init_expr, inferred_ty)
    var_inits: HashMap<String, (Expr, Ty)>,
}

impl<'a> FnWalker<'a> {
    fn new(f: &'a CollectedFn<'a>, index: &'a SharedIndex<'a>, cfg: &'a OptConfig) -> Self {
        Self::new_with_mode(f, index, cfg, false)
    }

    fn new_with_mode(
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

    fn walk_body(&mut self) {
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
                    // Possible 0-arg function or method call!
                    if self.index.extern_methods.contains(name) || is_impure_builtin_name(name) {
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
                        if self.param_names.contains(root) {
                            self.all_mutated_params.insert(root.to_string());
                        }
                        if self.borrow_params.contains(root) {
                            self.mutated_params.insert(root.to_string());
                        }
                    }
                    if matches!(op, UnaryOp::Mut) {
                        if let ExprKind::FieldRef(_) = &expr.kind {
                            self.uses_self = true;
                            self.purity = Purity::Impure;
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
                if matches!(field.as_str(), "unwrap" | "unwrap_err") {
                    self.has_trapping = true;
                    self.purity = Purity::Impure;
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

    fn analyze_call(&mut self, callee: &Expr, args: &[Arg]) {
        match &callee.kind {
            ExprKind::Ident(name) => {
                if name == "task_scope" {
                    self.has_task_scope = true;
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    self.mark_all_captured();
                }
                if matches!(name.as_str(), "assert" | "panic" | "abort") {
                    self.has_trapping = true;
                }
                if is_impure_builtin_name(name) || self.index.extern_methods.contains(name) {
                    self.mark_args_borrow_mutated(args);
                    self.mark_args_captured(args);
                    self.purity = Purity::Impure;
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    return;
                }
                if let Some(owner) = &self.f.owner {
                    let mkey = format!("{owner}::{name}");
                    if self.index.known_fns.contains(&mkey) {
                        let is_static_ctor = matches!(
                            name.as_str(),
                            "new" | "with_capacity" | "default" | "empty" | "from" | "filled" | "wrap"
                        );
                        if !is_static_ctor {
                            self.uses_self = true;
                        }
                        self.callees.insert(mkey.clone());
                        let implicit_recv = (!is_static_ctor).then_some("self");
                        self.check_call_mut_aliasing_with_root(&mkey, implicit_recv, args);
                        self.record_known_call_borrow_args(&mkey, args);
                        self.record_known_call_capture_deps_with_root(&mkey, implicit_recv, args);
                        return;
                    }
                }
                if self.index.known_free_fns.contains(name) {
                    self.callees.insert(name.clone());
                    self.check_call_mut_aliasing(name, None, args);
                    self.record_known_call_borrow_args(name, args);
                    self.record_known_call_capture_deps(name, None, args);
                    return;
                }
                if is_pure_math_method(name) {
                    return;
                }
                // Unknown call -> conservatively Impure & may mutate/capture any passed param.
                self.mark_args_borrow_mutated(args);
                self.mark_args_captured(args);
                self.purity = Purity::Impure;
                self.has_free_or_unknown_call = true;
                self.has_sync_or_io_call = true;
            }
            ExprKind::FieldAccess { base, field, .. } => {
                self.walk_expr(base);

                // C1 / M14: `Mem.addr_of(x)` takes a raw pointer to `x` (may mutate/capture `x` & breaks TCO!).
                if matches!(&base.kind, ExprKind::Ident(b) if b == "Mem") && field == "addr_of" {
                    self.has_addr_of_or_raw_ptr = true;
                    self.mark_args_borrow_mutated(args);
                    self.mark_args_captured(args);
                    self.purity = Purity::Impure;
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    return;
                }

                // Raw pointer extraction methods capture the base address.
                if matches!(
                    field.as_str(),
                    "as_ptr" | "as_mut_ptr" | "as_cstr" | "as_raw_ptr" | "to_raw_ptr"
                ) {
                    self.has_addr_of_or_raw_ptr = true;
                    self.mark_expr_captured(base);
                    self.mark_args_captured(args);
                    self.purity = Purity::Impure;
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    return;
                }

                // Check for mutating method call on borrow param (e.g. `arr.push!(x)`).
                if field.ends_with('!') {
                    if let Some(root) = expr_root_ident(base) {
                        if self.param_names.contains(root) {
                            self.all_mutated_params.insert(root.to_string());
                        }
                        if self.borrow_params.contains(root) {
                            self.mutated_params.insert(root.to_string());
                        }
                    }
                    self.mark_args_borrow_mutated(args);
                    self.purity = Purity::Impure;
                    // If calling a known struct method `S::m!`, let fixed-point propagate nofree/nosync/capture!
                    let bty = self.infer_expr_ty(base);
                    if let Ty::Struct { name, .. } = &bty {
                        let mkey = format!("{name}::{field}");
                        if self.index.known_fns.contains(&mkey) {
                            self.callees.insert(mkey.clone());
                            self.check_call_mut_aliasing(&mkey, Some(base), args);
                            self.record_known_call_capture_deps(&mkey, Some(base), args);
                            return;
                        }
                    }
                    if !is_safe_non_capturing_container_mut_method(&bty, field) {
                        self.mark_expr_captured(base);
                        self.mark_args_captured(args);
                        if let Some(candidates) = self.index.methods_by_name.get(field) {
                            for c in candidates {
                                self.callees.insert(c.clone());
                                self.check_call_mut_aliasing(c, Some(base), args);
                            }
                        }
                    }
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    return;
                }

                // Static module/type call (e.g. `Math.sqrt(x)`, `File.open(...)`, `Point.new(...)`).
                if let ExprKind::Ident(bname) = &base.kind {
                    if bname == "Math" && is_pure_math_method(field) {
                        return;
                    }
                    if self.index.extern_libs.contains(bname) || is_impure_module_or_type(bname) {
                        self.mark_args_borrow_mutated(args);
                        self.mark_args_captured(args);
                        self.purity = Purity::Impure;
                        self.has_free_or_unknown_call = true;
                        self.has_sync_or_io_call = true;
                        return;
                    }
                    if matches!(field.as_str(), "new" | "with_capacity") {
                        // Value struct constructor vs heap container constructor.
                        if matches!(
                            bname.as_str(),
                            "Array" | "String" | "Pool" | "Region" | "Bytes"
                        ) {
                            self.purity = Purity::Impure;
                            self.has_free_or_unknown_call = true;
                            return;
                        }
                        if field == "new" {
                            if let Some(st) = self.index.checked.structs.get(bname) {
                                let has_drop = self
                                    .index
                                    .known_fns
                                    .contains(&format!("{bname}::drop!"));
                                if !has_drop && st.fields.iter().all(|(_, ty, _)| is_scalar_ty(ty)) {
                                    // Pure value struct construction (all scalar fields, no Drop) -> at most ReadOnly.
                                    self.purity = self.purity.meet(Purity::ReadOnly);
                                } else {
                                    self.purity = Purity::Impure;
                                    self.has_free_or_unknown_call = true;
                                    if has_drop {
                                        self.has_sync_or_io_call = true;
                                    }
                                }
                                return;
                            }
                        }
                    }
                    let mkey = format!("{bname}::{field}");
                    if self.index.known_fns.contains(&mkey) {
                        self.static_method_calls.insert(mkey.clone());
                        self.callees.insert(mkey.clone());
                        self.check_call_mut_aliasing(&mkey, None, args);
                        self.record_known_call_borrow_args(&mkey, args);
                        self.record_known_call_capture_deps(&mkey, None, args);
                        return;
                    }
                    // C7: Module-qualified free function call `mod.fn(...)`!
                    if self.index.known_free_fns.contains(field)
                        && !self.local_types.contains_key(bname)
                    {
                        self.callees.insert(field.clone());
                        self.check_call_mut_aliasing(field, None, args);
                        self.record_known_call_borrow_args(field, args);
                        self.record_known_call_capture_deps(field, None, args);
                        return;
                    }
                }

                let bty = self.infer_expr_ty(base);
                if is_impure_builtin_name(field) {
                    self.mark_args_borrow_mutated(args);
                    self.mark_expr_captured(base);
                    self.mark_args_captured(args);
                    self.purity = Purity::Impure;
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    return;
                }
                if matches!(field.as_str(), "unwrap" | "unwrap_err") {
                    self.has_trapping = true;
                    self.purity = Purity::Impure;
                    return;
                }
                if matches!(field.as_str(), "times" | "each" | "map" | "filter" | "fold") {
                    self.has_loops = true;
                }
                if let Ty::Struct { name, .. } = &bty {
                    let mkey = format!("{name}::{field}");
                    if self.index.known_fns.contains(&mkey) {
                        self.callees.insert(mkey.clone());
                        self.check_call_mut_aliasing(&mkey, Some(base), args);
                        self.record_known_call_borrow_args(&mkey, args);
                        self.record_known_call_capture_deps(&mkey, Some(base), args);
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
                        self.check_call_mut_aliasing(c, Some(base), args);
                    }
                    self.mark_args_borrow_mutated(args);
                    self.mark_expr_captured(base);
                    self.mark_args_captured(args);
                    return;
                }
                self.mark_args_borrow_mutated(args);
                self.mark_expr_captured(base);
                self.mark_args_captured(args);
                self.purity = Purity::Impure;
                self.has_free_or_unknown_call = true;
                self.has_sync_or_io_call = true;
            }
            ExprKind::Path { base, member } => {
                self.walk_expr(base);
                if let ExprKind::Ident(bname) = &base.kind {
                    if self.index.extern_libs.contains(bname) || is_impure_module_or_type(bname) {
                        self.mark_args_borrow_mutated(args);
                        self.mark_args_captured(args);
                        self.purity = Purity::Impure;
                        self.has_free_or_unknown_call = true;
                        self.has_sync_or_io_call = true;
                        return;
                    }
                    let mkey = format!("{bname}::{member}");
                    if self.index.known_fns.contains(&mkey) {
                        self.static_method_calls.insert(mkey.clone());
                        self.callees.insert(mkey.clone());
                        self.check_call_mut_aliasing(&mkey, None, args);
                        self.record_known_call_borrow_args(&mkey, args);
                        self.record_known_call_capture_deps(&mkey, None, args);
                        return;
                    }
                    if self.index.known_free_fns.contains(member) {
                        self.callees.insert(member.clone());
                        self.check_call_mut_aliasing(member, None, args);
                        self.record_known_call_borrow_args(member, args);
                        self.record_known_call_capture_deps(member, None, args);
                        return;
                    }
                    if self.index.checked.enums.contains_key(bname) {
                        // Enum variant constructor copies payload by value (MVS).
                        return;
                    }
                }
                self.mark_args_borrow_mutated(args);
                self.mark_args_captured(args);
                self.purity = Purity::Impure;
                self.has_free_or_unknown_call = true;
                self.has_sync_or_io_call = true;
            }
            _ => {
                self.walk_expr(callee);
                self.mark_args_borrow_mutated(args);
                self.mark_args_captured(args);
                self.purity = Purity::Impure;
                self.has_free_or_unknown_call = true;
                self.has_sync_or_io_call = true;
            }
        }
    }

    fn mark_all_captured(&mut self) {
        self.self_captured = true;
        for p in &self.param_names {
            self.captured_params.insert(p.clone());
        }
    }

    fn mark_expr_captured(&mut self, expr: &Expr) {
        if let Some(root) = expr_root_ident(expr) {
            if root == "self" {
                self.self_captured = true;
            } else if self.param_names.contains(root) {
                self.captured_params.insert(root.to_string());
            }
        } else {
            let pnames: Vec<String> = self.param_names.iter().cloned().collect();
            for p in &pnames {
                if expr_mentions_ident(expr, p) {
                    self.captured_params.insert(p.clone());
                }
            }
            if self.f.owner.is_some() && expr_mentions_self(expr) {
                self.self_captured = true;
            }
        }
    }

    fn mark_args_captured(&mut self, args: &[Arg]) {
        for a in args {
            self.mark_expr_captured(&a.value);
        }
    }

    fn record_known_call_capture_deps(
        &mut self,
        callee_key: &str,
        receiver: Option<&Expr>,
        args: &[Arg],
    ) {
        let recv_root = receiver.and_then(expr_root_ident);
        self.record_known_call_capture_deps_with_root(callee_key, recv_root, args);
    }

    fn record_known_call_capture_deps_with_root(
        &mut self,
        callee_key: &str,
        recv_root: Option<&str>,
        args: &[Arg],
    ) {
        if let Some(rr) = recv_root {
            if rr == "self" && self.f.owner.is_some() {
                self.capture_deps.push((
                    CaptureEntity::SelfPtr,
                    callee_key.to_string(),
                    CaptureEntity::SelfPtr,
                ));
            } else if self.param_names.contains(rr) {
                self.capture_deps.push((
                    CaptureEntity::Param(rr.to_string()),
                    callee_key.to_string(),
                    CaptureEntity::SelfPtr,
                ));
            }
        }
        let Some(callee_params) = self.index.fn_param_modes.get(callee_key) else {
            self.mark_args_captured(args);
            return;
        };
        for (arg_idx, a) in args.iter().enumerate() {
            let Some(root) = expr_root_ident(&a.value) else {
                continue;
            };
            let caller_ent = if root == "self" && self.f.owner.is_some() {
                CaptureEntity::SelfPtr
            } else if self.param_names.contains(root) {
                CaptureEntity::Param(root.to_string())
            } else {
                continue;
            };
            let target = if let Some(lbl) = &a.name {
                callee_params.iter().find(|(_, pn)| pn == lbl)
            } else {
                callee_params.get(arg_idx)
            };
            match target {
                Some((_, callee_p)) => {
                    self.capture_deps.push((
                        caller_ent,
                        callee_key.to_string(),
                        CaptureEntity::Param(callee_p.clone()),
                    ));
                }
                None => match caller_ent {
                    CaptureEntity::SelfPtr => self.self_captured = true,
                    CaptureEntity::Param(p) => {
                        self.captured_params.insert(p);
                    }
                },
            }
        }
    }

    fn mark_args_borrow_mutated(&mut self, args: &[Arg]) {
        for a in args {
            if let Some(root) = expr_root_ident(&a.value) {
                if self.borrow_params.contains(root) {
                    self.mutated_params.insert(root.to_string());
                }
            }
        }
    }

    fn record_known_call_borrow_args(&mut self, callee_key: &str, args: &[Arg]) {
        let Some(callee_params) = self.index.fn_param_modes.get(callee_key) else {
            self.mark_args_borrow_mutated(args);
            return;
        };
        for (arg_idx, a) in args.iter().enumerate() {
            let Some(root) = expr_root_ident(&a.value) else {
                continue;
            };
            if !self.borrow_params.contains(root) {
                continue;
            }
            let target = if let Some(lbl) = &a.name {
                callee_params.iter().find(|(_, pn)| pn == lbl)
            } else {
                callee_params.get(arg_idx)
            };
            match target {
                Some((ParamMode::Borrow, callee_p)) => {
                    self.borrow_readonly_deps.push((
                        root.to_string(),
                        callee_key.to_string(),
                        callee_p.clone(),
                    ));
                }
                _ => {
                    self.mutated_params.insert(root.to_string());
                }
            }
        }
    }

    fn check_call_mut_aliasing(&mut self, callee_key: &str, receiver: Option<&Expr>, args: &[Arg]) {
        let recv_root = receiver.and_then(expr_root_ident);
        self.check_call_mut_aliasing_with_root(callee_key, recv_root, args);
    }

    fn check_call_mut_aliasing_with_root(
        &mut self,
        callee_key: &str,
        recv_root: Option<&str>,
        args: &[Arg],
    ) {
        // 1. Check `%self` aliasing against every argument (for all method calls, even without `mut` params).
        if let Some(rr) = recv_root {
            let mut self_aliases = false;
            for a in args {
                match expr_root_ident(&a.value) {
                    Some(oroot) if oroot == rr => {
                        self_aliases = true;
                        break;
                    }
                    None if expr_mentions_ident(&a.value, rr) => {
                        self_aliases = true;
                        break;
                    }
                    _ => {}
                }
            }
            if self_aliases {
                self.aliased_entities
                    .push(AliasEntity::SelfPtr(callee_key.to_string()));
            }
            // Transitive propagation into callee's `%self`.
            if rr == "self" && self.f.owner.is_some() {
                self.alias_edges.push((
                    AliasEntity::SelfPtr(self.f.key.clone()),
                    AliasEntity::SelfPtr(callee_key.to_string()),
                ));
            } else if let Some(&caller_p_idx) = self.mut_param_idx_by_name.get(rr) {
                self.alias_edges.push((
                    AliasEntity::MutParam(self.f.key.clone(), caller_p_idx),
                    AliasEntity::SelfPtr(callee_key.to_string()),
                ));
            }
        }

        // 2. Check `mut` parameter aliasing.
        let Some(mut_params) = self.index.fn_mut_param_indices.get(callee_key) else {
            return;
        };
        // Resolve positional + named arguments into formal parameter order.
        let pnames = self.index.fn_param_names.get(callee_key);
        let formal_len = pnames.map_or(args.len(), |v| v.len().max(args.len()));
        let mut ordered: Vec<Option<&Arg>> = vec![None; formal_len];
        let mut pos_idx = 0usize;
        for a in args {
            if let Some(ref aname) = a.name {
                if let Some(idx) = pnames.and_then(|v| v.iter().position(|n| n == aname)) {
                    ordered[idx] = Some(a);
                    continue;
                }
            }
            while pos_idx < ordered.len() && ordered[pos_idx].is_some() {
                pos_idx += 1;
            }
            if pos_idx < ordered.len() {
                ordered[pos_idx] = Some(a);
                pos_idx += 1;
            }
        }

        for &(p_idx, _) in mut_params {
            let Some(arg) = ordered.get(p_idx).copied().flatten() else {
                continue;
            };
            let Some(arg_root) = expr_root_ident(&arg.value) else {
                // Unknown root expression passed to mut param -> conservatively mark aliased.
                self.aliased_entities
                    .push(AliasEntity::MutParam(callee_key.to_string(), p_idx));
                continue;
            };
            if self.borrow_params.contains(arg_root) {
                self.mutated_params.insert(arg_root.to_string());
            }
            // If this mut argument forwards one of the caller's own `mut` params or `self`,
            // propagate aliasing from caller -> callee!
            if arg_root == "self" && self.f.owner.is_some() {
                self.alias_edges.push((
                    AliasEntity::SelfPtr(self.f.key.clone()),
                    AliasEntity::MutParam(callee_key.to_string(), p_idx),
                ));
            } else if let Some(&caller_p_idx) = self.mut_param_idx_by_name.get(arg_root) {
                self.alias_edges.push((
                    AliasEntity::MutParam(self.f.key.clone(), caller_p_idx),
                    AliasEntity::MutParam(callee_key.to_string(), p_idx),
                ));
            }
            let mut aliases = false;
            if let Some(rr) = recv_root {
                if rr == arg_root {
                    aliases = true;
                }
            }
            for (other_idx, other_arg_opt) in ordered.iter().enumerate() {
                if other_idx == p_idx {
                    continue;
                }
                let Some(other_arg) = other_arg_opt else {
                    continue;
                };
                match expr_root_ident(&other_arg.value) {
                    Some(oroot) if oroot == arg_root => {
                        aliases = true;
                        break;
                    }
                    None if expr_mentions_ident(&other_arg.value, arg_root) => {
                        aliases = true;
                        break;
                    }
                    _ => {}
                }
            }
            if aliases {
                self.aliased_entities
                    .push(AliasEntity::MutParam(callee_key.to_string(), p_idx));
            }
        }
    }

    /// Generalizes `non_wrapping_inc_spans` beyond canonical `while idx < end; idx += 1`:
    /// - Supports `<`, `<=`, and `idx + c <= end` / `idx + c < end` (including conjunctions `&&`).
    /// - Supports constant positive non-unit strides (`i += 8`, `i += 3`, `o += 4`, `i += 2`, etc.).
    /// - Supports multi-latch / conditional increments inside `if`/`elsif`/`else`/`match` branches.
    /// - Uses proven upper bounds (constants, unmutated local inits, verified/contracted `param_bounds`,
    ///   `expr - k`, `expr / d`, `expr & mask`, and unconditional `arr[i]` / `arr[i + k]` bounds checks).
    /// - 100% sound: NEVER marks an increment `nsw`/`nuw` if overflow is possible.
    fn analyze_while_non_wrapping_incs(
        &mut self,
        cond: &Expr,
        body: &[Stmt],
        block_inits: &HashMap<String, (Expr, Ty)>,
    ) {
        if body.is_empty() {
            return;
        }
        let mut modified_in_loop = HashSet::new();
        collect_modified_vars(body, &mut modified_in_loop);

        let mut cand_vars = Vec::new();
        collect_const_pos_inc_vars(body, &self.index.const_vals, &mut cand_vars);
        if cand_vars.is_empty() {
            return;
        }
        cand_vars.sort();
        cand_vars.dedup();

        for var in cand_vars {
            let var_ty = block_inits
                .get(&var)
                .map(|(_, t)| t.clone())
                .or_else(|| self.local_types.get(&var).cloned())
                .unwrap_or(Ty::Unknown);
            let Some(var_bound) = IntRangeBound::from_ty(&var_ty) else {
                continue;
            };

            let header_max = self.compute_cond_upper_bound(
                cond,
                &var,
                &var_ty,
                &var_bound,
                body,
                block_inits,
                &modified_in_loop,
            );
            let mut cur_upper = Some(header_max);
            let mut seen_zero_idx = false;
            self.collect_safe_incs_in_stmts(
                body,
                &var,
                &var_ty,
                &var_bound,
                block_inits,
                &modified_in_loop,
                &mut cur_upper,
                &mut seen_zero_idx,
            );
        }
    }

    fn end_ty_matches_var(
        &self,
        end: &Expr,
        var_ty: &Ty,
        var_bound: &IntRangeBound,
    ) -> bool {
        let end_ty = self.infer_expr_ty(end);
        let same_exact_int_ty =
            !matches!(end_ty.base_ty(), Ty::Unknown) && end_ty.base_ty() == var_ty.base_ty();
        let const_fits = eval_const_i128(end, &self.index.const_vals)
            .is_some_and(|c| c >= var_bound.type_min() && c <= var_bound.type_max());
        same_exact_int_ty || const_fits
    }

    fn expr_is_non_negative(
        &self,
        expr: &Expr,
        block_inits: &HashMap<String, (Expr, Ty)>,
        modified_in_loop: &HashSet<String>,
        depth: u8,
    ) -> bool {
        if depth == 0 {
            return false;
        }
        if let Some(c) = eval_const_i128(expr, &self.index.const_vals) {
            return c >= 0;
        }
        let ty = self.infer_expr_ty(expr);
        if matches!(
            ty.base_ty(),
            Ty::UInt8 | Ty::UInt16 | Ty::UInt32 | Ty::UInt64
        ) {
            return true;
        }
        match &expr.kind {
            ExprKind::FieldAccess { base, field, .. }
                if matches!(field.as_str(), "len" | "length" | "size" | "byte_len" | "capacity") =>
            {
                let bty = self.infer_expr_ty(base);
                matches!(
                    bty.base_ty(),
                    Ty::Array(_) | Ty::FixedArray(_, _) | Ty::Str | Ty::String | Ty::Bytes
                )
            }
            ExprKind::Ident(name) => {
                if modified_in_loop.contains(name) {
                    return false;
                }
                if let Some((init, _)) = block_inits.get(name) {
                    if self.expr_is_non_negative(init, block_inits, modified_in_loop, depth - 1) {
                        return true;
                    }
                }
                if !self.all_mutated_params.contains(name) {
                    if let Some(b) = self.fn_param_bounds.get(name) {
                        if !b.is_empty() && b.min >= 0 {
                            return true;
                        }
                    }
                }
                false
            }
            _ => false,
        }
    }

    fn expr_upper_bound(
        &self,
        expr: &Expr,
        var_bound: &IntRangeBound,
        block_inits: &HashMap<String, (Expr, Ty)>,
        modified_in_loop: &HashSet<String>,
        depth: u8,
    ) -> i128 {
        let tmax = var_bound.type_max();
        if depth == 0 {
            return tmax;
        }
        if let Some(c) = eval_const_i128(expr, &self.index.const_vals) {
            if c >= var_bound.type_min() && c <= tmax {
                return c;
            }
            return tmax;
        }
        match &expr.kind {
            ExprKind::Ident(name) => {
                if modified_in_loop.contains(name) {
                    return tmax;
                }
                let mut best = tmax;
                if let Some((init, _)) = block_inits.get(name) {
                    best = best.min(self.expr_upper_bound(
                        init,
                        var_bound,
                        block_inits,
                        modified_in_loop,
                        depth - 1,
                    ));
                }
                if !self.all_mutated_params.contains(name) {
                    if let Some(b) = self.fn_param_bounds.get(name) {
                        if !b.is_empty()
                            && b.bits == var_bound.bits
                            && b.is_unsigned == var_bound.is_unsigned
                        {
                            best = best.min(b.max);
                        }
                    }
                }
                best
            }
            ExprKind::Binary {
                op: BinOp::Sub,
                left,
                right,
            } => {
                if let Some(k) = eval_const_i128(right, &self.index.const_vals) {
                    if !var_bound.is_unsigned
                        && (1..=1024).contains(&k)
                        && self.expr_is_non_negative(
                            left,
                            block_inits,
                            modified_in_loop,
                            depth - 1,
                        )
                    {
                        let lmax = self.expr_upper_bound(
                            left,
                            var_bound,
                            block_inits,
                            modified_in_loop,
                            depth - 1,
                        );
                        return lmax.saturating_sub(k).min(tmax);
                    }
                }
                tmax
            }
            ExprKind::Binary {
                op: BinOp::Div,
                left: _,
                right,
            } => {
                if let Some(d) = eval_const_i128(right, &self.index.const_vals) {
                    if d >= 2 {
                        return (tmax / d).min(tmax);
                    }
                }
                tmax
            }
            ExprKind::Binary {
                op: BinOp::BitAnd,
                left,
                right,
            } => {
                if let Some(m) = eval_const_i128(right, &self.index.const_vals) {
                    if m >= 0 && m <= tmax {
                        return m;
                    }
                }
                if let Some(m) = eval_const_i128(left, &self.index.const_vals) {
                    if m >= 0 && m <= tmax {
                        return m;
                    }
                }
                tmax
            }
            ExprKind::Binary {
                op: BinOp::Shr,
                left,
                right,
            } => {
                if let Some(s) = eval_const_i128(right, &self.index.const_vals) {
                    if (1..var_bound.bits as i128).contains(&s)
                        && (var_bound.is_unsigned
                            || self.expr_is_non_negative(
                                left,
                                block_inits,
                                modified_in_loop,
                                depth - 1,
                            ))
                    {
                        return (tmax >> (s as u32)).min(tmax);
                    }
                }
                tmax
            }
            _ => tmax,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_cond_upper_bound(
        &self,
        cond: &Expr,
        var: &str,
        var_ty: &Ty,
        var_bound: &IntRangeBound,
        body: &[Stmt],
        block_inits: &HashMap<String, (Expr, Ty)>,
        modified_in_loop: &HashSet<String>,
    ) -> i128 {
        let mut best = var_bound.type_max();
        for part in split_conjunctions(cond) {
            let ExprKind::Binary { op, left, right } = &part.kind else {
                continue;
            };
            // Normalize into `(lhs, is_strict_lt, rhs)` where `lhs < rhs` or `lhs <= rhs`.
            let (lhs, strict, rhs) = match op {
                BinOp::Lt => (left.as_ref(), true, right.as_ref()),
                BinOp::Le => (left.as_ref(), false, right.as_ref()),
                BinOp::Gt => (right.as_ref(), true, left.as_ref()),
                BinOp::Ge => (right.as_ref(), false, left.as_ref()),
                _ => continue,
            };
            if matches!(&lhs.kind, ExprKind::Ident(n) if n == var) {
                if self.end_ty_matches_var(rhs, var_ty, var_bound) {
                    let end_max =
                        self.expr_upper_bound(rhs, var_bound, block_inits, modified_in_loop, 4);
                    let bound = if strict {
                        end_max.saturating_sub(1)
                    } else {
                        end_max
                    };
                    best = best.min(bound);
                }
            } else if let Some(c) = extract_var_plus_const(lhs, var, &self.index.const_vals) {
                if (1..=1024).contains(&c) && self.end_ty_matches_var(rhs, var_ty, var_bound) {
                    let end_max =
                        self.expr_upper_bound(rhs, var_bound, block_inits, modified_in_loop, 4);
                    let eff_end = if strict {
                        end_max.saturating_sub(1)
                    } else {
                        end_max
                    };
                    // Soundness guard for `var + c <= end`: prove `var + c` itself cannot wrap!
                    // Requires `eff_end <= type_max - c`, `var` starts in `[0, type_max - c]`,
                    // and every path through `body` advances `var` by at most `c`.
                    let safe_ceiling = var_bound.type_max().saturating_sub(c);
                    let init_ok = block_inits
                        .get(var)
                        .and_then(|(e, _)| eval_const_i128(e, &self.index.const_vals))
                        .is_some_and(|start| start >= 0 && start <= safe_ceiling);
                    if eff_end <= safe_ceiling
                        && init_ok
                        && max_var_inc_delta_in_stmts(body, var, &self.index.const_vals)
                            .is_some_and(|d| d <= c)
                    {
                        best = best.min(eff_end.saturating_sub(c));
                    }
                }
            }
        }
        best
    }

    #[allow(clippy::too_many_arguments)]
    fn tighten_upper_from_if_cond(
        &self,
        cond: &IfCond,
        var: &str,
        var_ty: &Ty,
        var_bound: &IntRangeBound,
        block_inits: &HashMap<String, (Expr, Ty)>,
        modified_in_loop: &HashSet<String>,
        incoming: Option<i128>,
    ) -> Option<i128> {
        let IfCond::Expr(e) = cond else {
            return incoming;
        };
        let mut best = incoming;
        for part in split_conjunctions(e) {
            let ExprKind::Binary { op, left, right } = &part.kind else {
                continue;
            };
            let (lhs, strict, rhs) = match op {
                BinOp::Lt => (left.as_ref(), true, right.as_ref()),
                BinOp::Le => (left.as_ref(), false, right.as_ref()),
                BinOp::Gt => (right.as_ref(), true, left.as_ref()),
                BinOp::Ge => (right.as_ref(), false, left.as_ref()),
                _ => continue,
            };
            if matches!(&lhs.kind, ExprKind::Ident(n) if n == var)
                && self.end_ty_matches_var(rhs, var_ty, var_bound)
            {
                let end_max =
                    self.expr_upper_bound(rhs, var_bound, block_inits, modified_in_loop, 4);
                let bound = if strict {
                    end_max.saturating_sub(1)
                } else {
                    end_max
                };
                best = Some(best.map_or(bound, |cur| cur.min(bound)));
            }
        }
        best
    }

    fn apply_unconditional_index_bounds_expr(
        &self,
        expr: &Expr,
        var: &str,
        var_ty: &Ty,
        cur_upper: &mut Option<i128>,
        seen_zero_idx: &mut bool,
    ) {
        if !matches!(var_ty.base_ty(), Ty::Int64) {
            return;
        }
        let mut offsets = Vec::new();
        self.collect_unconditional_index_offsets(expr, var, &mut offsets);
        if offsets.contains(&0) {
            *seen_zero_idx = true;
            let bound = i64::MAX as i128 - 1;
            *cur_upper = Some(cur_upper.map_or(bound, |u| u.min(bound)));
        }
        if *seen_zero_idx {
            for k in offsets {
                if (0..=1024).contains(&k) {
                    let bound = i64::MAX as i128 - 1 - k;
                    *cur_upper = Some(cur_upper.map_or(bound, |u| u.min(bound)));
                }
            }
        }
    }

    fn collect_unconditional_index_offsets(
        &self,
        expr: &Expr,
        var: &str,
        out: &mut Vec<i128>,
    ) {
        match &expr.kind {
            ExprKind::Index { base, index } => {
                self.collect_unconditional_index_offsets(base, var, out);
                self.collect_unconditional_index_offsets(index, var, out);
                let bty = self.infer_expr_ty(base);
                if matches!(
                    bty.base_ty(),
                    Ty::Array(_) | Ty::FixedArray(_, _) | Ty::Str | Ty::String | Ty::Bytes
                ) {
                    if matches!(&index.kind, ExprKind::Ident(n) if n == var) {
                        out.push(0);
                    } else if let Some(k) =
                        extract_var_plus_const(index, var, &self.index.const_vals)
                    {
                        if (0..=1024).contains(&k) {
                            out.push(k);
                        }
                    }
                }
            }
            ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
                self.collect_unconditional_index_offsets(inner, var, out);
            }
            ExprKind::Binary { op, left, right } => {
                self.collect_unconditional_index_offsets(left, var, out);
                // Only descend into RHS for non-short-circuiting operators!
                if !matches!(op, BinOp::And | BinOp::Or | BinOp::Coalesce | BinOp::Implies) {
                    self.collect_unconditional_index_offsets(right, var, out);
                }
            }
            ExprKind::FieldAccess {
                base,
                safe_nav: false,
                ..
            } => {
                self.collect_unconditional_index_offsets(base, var, out);
            }
            ExprKind::Tuple(es) | ExprKind::ArrayLit(es) => {
                for e in es {
                    self.collect_unconditional_index_offsets(e, var, out);
                }
            }
            ExprKind::Call { callee, args, .. } => {
                self.collect_unconditional_index_offsets(callee, var, out);
                for a in args {
                    self.collect_unconditional_index_offsets(&a.value, var, out);
                }
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_safe_incs_in_stmts(
        &mut self,
        stmts: &[Stmt],
        var: &str,
        var_ty: &Ty,
        var_bound: &IntRangeBound,
        block_inits: &HashMap<String, (Expr, Ty)>,
        modified_in_loop: &HashSet<String>,
        cur_upper: &mut Option<i128>,
        seen_zero_idx: &mut bool,
    ) {
        for stmt in stmts {
            // Direct constant positive increment of `var`: `var += s` or `var = var + s`.
            if let Some((inc_var, step)) = extract_const_pos_inc(stmt, &self.index.const_vals) {
                if inc_var == var {
                    if let Some(u) = *cur_upper {
                        if u.checked_add(step)
                            .is_some_and(|after| after <= var_bound.type_max())
                        {
                            self.non_wrapping_inc_spans.push(stmt.span);
                            *cur_upper = Some(u + step);
                        } else {
                            *cur_upper = None;
                        }
                    }
                    *seen_zero_idx = false;
                    continue;
                }
            }

            // Control-flow `if / elsif / else` expression statement.
            if let StmtKind::Expr(Expr {
                kind:
                    ExprKind::If {
                        cond,
                        then_branch,
                        elsifs,
                        else_branch,
                    },
                ..
            }) = &stmt.kind
            {
                let mut cond_mods = HashSet::new();
                match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        collect_modified_vars_expr(e, &mut cond_mods);
                    }
                }
                if cond_mods.contains(var) {
                    *cur_upper = None;
                    *seen_zero_idx = false;
                    continue;
                }
                if let IfCond::Expr(e) = cond.as_ref() {
                    self.apply_unconditional_index_bounds_expr(
                        e,
                        var,
                        var_ty,
                        cur_upper,
                        seen_zero_idx,
                    );
                }

                let incoming_upper = *cur_upper;
                let incoming_zero = *seen_zero_idx;
                let mut branch_uppers: Vec<Option<i128>> = Vec::new();

                let mut then_u = self.tighten_upper_from_if_cond(
                    cond,
                    var,
                    var_ty,
                    var_bound,
                    block_inits,
                    modified_in_loop,
                    incoming_upper,
                );
                let mut then_z = incoming_zero;
                self.collect_safe_incs_in_stmts(
                    then_branch,
                    var,
                    var_ty,
                    var_bound,
                    block_inits,
                    modified_in_loop,
                    &mut then_u,
                    &mut then_z,
                );
                if !stmt_block_always_diverges(then_branch) {
                    branch_uppers.push(then_u);
                }

                let mut elsif_mod = false;
                for (c, b) in elsifs {
                    let mut cmods = HashSet::new();
                    match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            collect_modified_vars_expr(e, &mut cmods);
                        }
                    }
                    if cmods.contains(var) {
                        elsif_mod = true;
                        break;
                    }
                    let mut bu = self.tighten_upper_from_if_cond(
                        c,
                        var,
                        var_ty,
                        var_bound,
                        block_inits,
                        modified_in_loop,
                        incoming_upper,
                    );
                    let mut bz = incoming_zero;
                    self.collect_safe_incs_in_stmts(
                        b,
                        var,
                        var_ty,
                        var_bound,
                        block_inits,
                        modified_in_loop,
                        &mut bu,
                        &mut bz,
                    );
                    if !stmt_block_always_diverges(b) {
                        branch_uppers.push(bu);
                    }
                }

                if elsif_mod {
                    *cur_upper = None;
                    *seen_zero_idx = false;
                    continue;
                }

                if let Some(eb) = else_branch {
                    let mut eu = incoming_upper;
                    let mut ez = incoming_zero;
                    self.collect_safe_incs_in_stmts(
                        eb,
                        var,
                        var_ty,
                        var_bound,
                        block_inits,
                        modified_in_loop,
                        &mut eu,
                        &mut ez,
                    );
                    if !stmt_block_always_diverges(eb) {
                        branch_uppers.push(eu);
                    }
                } else {
                    branch_uppers.push(incoming_upper);
                }

                if !branch_uppers.is_empty() && branch_uppers.iter().all(Option::is_some) {
                    *cur_upper = branch_uppers.into_iter().flatten().max();
                } else {
                    *cur_upper = None;
                }
                *seen_zero_idx = false;
                continue;
            }

            // Control-flow `match` expression statement.
            if let StmtKind::Expr(Expr {
                kind: ExprKind::Match { scrutinee, arms },
                ..
            }) = &stmt.kind
            {
                let mut smods = HashSet::new();
                collect_modified_vars_expr(scrutinee, &mut smods);
                if smods.contains(var) {
                    *cur_upper = None;
                    *seen_zero_idx = false;
                    continue;
                }
                self.apply_unconditional_index_bounds_expr(
                    scrutinee,
                    var,
                    var_ty,
                    cur_upper,
                    seen_zero_idx,
                );
                let incoming_upper = *cur_upper;
                let incoming_zero = *seen_zero_idx;
                let mut arm_uppers = Vec::with_capacity(arms.len());
                for arm in arms {
                    if pattern_binds_ident(&arm.pattern, var) {
                        arm_uppers.push(None);
                        continue;
                    }
                    let mut au = incoming_upper;
                    let mut az = incoming_zero;
                    self.collect_safe_incs_in_stmts(
                        &arm.body,
                        var,
                        var_ty,
                        var_bound,
                        block_inits,
                        modified_in_loop,
                        &mut au,
                        &mut az,
                    );
                    arm_uppers.push(au);
                }
                if !arm_uppers.is_empty() && arm_uppers.iter().all(Option::is_some) {
                    *cur_upper = arm_uppers.into_iter().flatten().max();
                } else {
                    *cur_upper = None;
                }
                *seen_zero_idx = false;
                continue;
            }

            // General statement: first harvest unconditional array/str/bytes index bounds,
            // then check if this statement modifies `var`.
            match &stmt.kind {
                StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
                    self.apply_unconditional_index_bounds_expr(
                        e,
                        var,
                        var_ty,
                        cur_upper,
                        seen_zero_idx,
                    );
                }
                StmtKind::Assign { target, value, .. } => {
                    self.apply_unconditional_index_bounds_expr(
                        value,
                        var,
                        var_ty,
                        cur_upper,
                        seen_zero_idx,
                    );
                    match target {
                        AssignTarget::Expr(lhs) => {
                            self.apply_unconditional_index_bounds_expr(
                                lhs,
                                var,
                                var_ty,
                                cur_upper,
                                seen_zero_idx,
                            );
                        }
                        AssignTarget::Multi(ts) => {
                            for t in ts {
                                self.apply_unconditional_index_bounds_expr(
                                    t,
                                    var,
                                    var_ty,
                                    cur_upper,
                                    seen_zero_idx,
                                );
                            }
                        }
                        AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                    }
                }
                _ => {}
            }

            let mut stmt_mods = HashSet::new();
            collect_modified_vars(std::slice::from_ref(stmt), &mut stmt_mods);
            if stmt_mods.contains(var) {
                *cur_upper = None;
                *seen_zero_idx = false;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn analyze_while_loop(
        &mut self,
        loop_span: Span,
        cond: &Expr,
        contracts: &[ContractClause],
        body: &[Stmt],
        prior_stmts: &[Stmt],
        block_inits: &HashMap<String, (Expr, Ty)>,
        prior_locals: &HashSet<String>,
    ) {
        let is_verified_bounded = self.f.decl.modifiers.is_verified
            && self.f.decl.modifiers.trusted_reason.is_none()
            && !self.cfg.runtime_contracts
            && contracts
                .iter()
                .any(|c| matches!(c.kind, ContractKind::Invariant | ContractKind::Decreases));

        // 1. Canonical `while idx < end` with trailing `idx += 1` / `idx = idx + 1`.
        let canonical = if body.len() >= 2 {
            match &cond.kind {
                ExprKind::Binary {
                    op: BinOp::Lt,
                    left,
                    right,
                } => match &left.kind {
                    ExprKind::Ident(n) => {
                        let step_stmt = body.last().unwrap();
                        if is_unit_increment(step_stmt, n) {
                            Some((n.clone(), right.as_ref().clone(), step_stmt.span, &body[..body.len() - 1]))
                        } else {
                            None
                        }
                    }
                    _ => None,
                },
                _ => None,
            }
        } else {
            None
        };

        if let Some((idx_var, end_expr, _step_span, inner_body)) = canonical {
            // Ensure `idx_var` is not modified in `inner_body` and `end_expr` is loop-invariant.
            let mut modified_vars = HashSet::new();
            collect_modified_vars(inner_body, &mut modified_vars);
            let idx_clean = !modified_vars.contains(&idx_var);
            let end_inv = modified_vars
                .iter()
                .all(|mv| !expr_mentions_ident(&end_expr, mv));

            if idx_clean && end_inv && !inner_body.is_empty() {
                // Vectorizability check: pure/numeric body with no control jumps/defer/trusted/impure calls.
                let mut loop_callees = Vec::new();
                let is_vec_safe = self.is_expr_loop_pure(&end_expr, &mut loop_callees)
                    && self.is_body_vectorizable(inner_body, &mut loop_callees);
                if is_vec_safe {
                    self.vectorizable_loops.push(CandidateVecLoop {
                        span: loop_span,
                        callees: loop_callees.clone(),
                        is_verified_bounded,
                    });
                }

                // Parallel reduction loop check (when cfg.auto_parallel).
                if self.cfg.auto_parallel && is_vec_safe {
                    let idx_ty = block_inits
                        .get(&idx_var)
                        .map(|(_, t)| t.clone())
                        .or_else(|| self.local_types.get(&idx_var).cloned())
                        .unwrap_or(Ty::Unknown);
                    if matches!(idx_ty.base_ty(), Ty::Int64) {
                        let start_expr = match block_inits.get(&idx_var) {
                            Some((e, _)) => Some(e.clone()),
                            None => find_last_assign_expr(prior_stmts, &idx_var),
                        };
                        if let Some(start_expr) = start_expr {
                            if let Some((par_info, mut par_callees)) = self.match_parallel_reduction(
                                loop_span,
                                &idx_var,
                                start_expr,
                                end_expr,
                                inner_body,
                                block_inits,
                                prior_locals,
                            ) {
                                par_callees.extend(loop_callees);
                                self.parallel_loops.push(CandidateParLoop {
                                    span: loop_span,
                                    info: par_info,
                                    callees: par_callees,
                                });
                            }
                        }
                    }
                }
                return;
            }
        }

        // 2. General verified bounded `while` loop with `invariant`/`decreases`
        //    (e.g., `while i <= n`, decrementing `while i > 0`, or non-trailing step)
        //    when the condition & body are vectorizable!
        if is_verified_bounded && !body.is_empty() {
            let mut loop_callees = Vec::new();
            if self.is_expr_loop_pure(cond, &mut loop_callees)
                && self.is_body_vectorizable(body, &mut loop_callees)
            {
                self.vectorizable_loops.push(CandidateVecLoop {
                    span: loop_span,
                    callees: loop_callees,
                    is_verified_bounded: true,
                });
            }
        }
    }

    fn is_body_vectorizable(&self, stmts: &[Stmt], callees: &mut Vec<String>) -> bool {
        for s in stmts {
            match &s.kind {
                StmtKind::Return { .. }
                | StmtKind::Break { .. }
                | StmtKind::Next { .. }
                | StmtKind::While { .. }
                | StmtKind::Defer(_) => return false,
                StmtKind::Proof(_) => {}
                StmtKind::Expr(e) => {
                    if !self.is_expr_loop_pure(e, callees) {
                        return false;
                    }
                }
                StmtKind::TypedLet { value, .. } => {
                    if !self.is_expr_loop_pure(value, callees) {
                        return false;
                    }
                }
                StmtKind::Assign { target, op, value } => {
                    if *op == AssignOp::CoalesceAssign || !self.is_expr_loop_pure(value, callees) {
                        return false;
                    }
                    match target {
                        AssignTarget::Expr(lhs) => match &lhs.kind {
                            ExprKind::Ident(_) => {}
                            ExprKind::Index { base, index } => {
                                if !self.is_expr_loop_pure(base, callees)
                                    || !self.is_expr_loop_pure(index, callees)
                                {
                                    return false;
                                }
                            }
                            _ => return false,
                        },
                        _ => return false,
                    }
                }
                StmtKind::For { .. } => return false,
            }
        }
        true
    }

    fn is_expr_loop_pure(&self, expr: &Expr, callees: &mut Vec<String>) -> bool {
        match &expr.kind {
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::Nil
            | ExprKind::Symbol(_)
            | ExprKind::FieldRef(_) => true,
            ExprKind::Ident(n) => {
                if is_impure_builtin_name(n) || self.index.extern_methods.contains(n) {
                    return false;
                }
                if !self.local_types.contains_key(n)
                    && !self.index.const_names.contains(n)
                    && self.index.known_free_fns.contains(n)
                {
                    callees.push(n.clone());
                }
                true
            }
            ExprKind::StringLit(_) | ExprKind::InterpolatedString(_) | ExprKind::ArrayLit(_) => {
                false
            }
            ExprKind::Tuple(es) => es.iter().all(|e| self.is_expr_loop_pure(e, callees)),
            ExprKind::Unary { op, expr } => {
                !matches!(op, UnaryOp::Mut | UnaryOp::Take | UnaryOp::Try)
                    && self.is_expr_loop_pure(expr, callees)
            }
            ExprKind::Binary { op, left, right } => {
                if *op == BinOp::In {
                    return false;
                }
                if *op == BinOp::Shl && !is_int_ty(&self.infer_expr_ty(left)) {
                    return false;
                }
                if *op == BinOp::Add {
                    let lt = self.infer_expr_ty(left);
                    let rt = self.infer_expr_ty(right);
                    if matches!(lt.base_ty(), Ty::String | Ty::Str)
                        || matches!(rt.base_ty(), Ty::String | Ty::Str)
                    {
                        return false;
                    }
                }
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    let safe_div = eval_const_i128(right, &self.index.const_vals)
                        .is_some_and(|v| v > 0)
                        || matches!(self.infer_expr_ty(left).base_ty(), Ty::Float64 | Ty::Float32);
                    if !safe_div {
                        return false;
                    }
                }
                self.is_expr_loop_pure(left, callees) && self.is_expr_loop_pure(right, callees)
            }
            ExprKind::Index { base, index } => {
                self.is_expr_loop_pure(base, callees) && self.is_expr_loop_pure(index, callees)
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if field.ends_with('!')
                    || is_impure_builtin_name(field)
                    || matches!(field.as_str(), "unwrap" | "unwrap_err")
                {
                    return false;
                }
                if !self.is_expr_loop_pure(base, callees) {
                    return false;
                }
                let bty = self.infer_expr_ty(base);
                if let Ty::Struct { name, .. } = &bty {
                    if self
                        .index
                        .checked
                        .structs
                        .get(name)
                        .is_some_and(|st| st.field_map.contains_key(field))
                    {
                        return true;
                    }
                    let mkey = format!("{name}::{field}");
                    if self.index.known_fns.contains(&mkey) {
                        callees.push(mkey);
                        return true;
                    }
                    return false;
                }
                (is_scalar_ty(&bty) && is_pure_math_method(field))
                    || (is_builtin_readonly_aggregate_ty(&bty)
                        && is_readonly_aggregate_method(field))
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                if block.is_some() {
                    return false;
                }
                if !args.iter().all(|a| self.is_expr_loop_pure(&a.value, callees)) {
                    return false;
                }
                match &callee.kind {
                    ExprKind::Ident(n) => {
                        if n.ends_with('!')
                            || is_impure_builtin_name(n)
                            || self.index.extern_methods.contains(n)
                        {
                            return false;
                        }
                        if is_pure_math_method(n) {
                            return true;
                        }
                        if self.index.known_free_fns.contains(n) {
                            callees.push(n.clone());
                            return true;
                        }
                        false
                    }
                    ExprKind::FieldAccess { base, field, .. } => {
                        if field.ends_with('!')
                            || is_impure_builtin_name(field)
                            || matches!(field.as_str(), "unwrap" | "unwrap_err")
                        {
                            return false;
                        }
                        if let ExprKind::Ident(bname) = &base.kind {
                            if bname == "Math" && is_pure_math_method(field) {
                                return true;
                            }
                            if is_impure_module_or_type(bname)
                                || self.index.extern_libs.contains(bname)
                            {
                                return false;
                            }
                        }
                        if !self.is_expr_loop_pure(base, callees) {
                            return false;
                        }
                        let bty = self.infer_expr_ty(base);
                        (is_scalar_ty(&bty) && is_pure_math_method(field))
                            || (is_builtin_readonly_aggregate_ty(&bty)
                                && is_readonly_aggregate_method(field))
                    }
                    _ => false,
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let cond_ok = match cond.as_ref() {
                    IfCond::Expr(e) => self.is_expr_loop_pure(e, callees),
                    IfCond::Binding { .. } => false,
                };
                cond_ok
                    && self.is_pure_expr_branch(then_branch, callees)
                    && elsifs.iter().all(|(c, b)| {
                        matches!(c, IfCond::Expr(e) if self.is_expr_loop_pure(e, callees))
                            && self.is_pure_expr_branch(b, callees)
                    })
                    && else_branch
                        .as_deref()
                        .is_none_or(|b| self.is_pure_expr_branch(b, callees))
            }
            ExprKind::TrustedBlock { .. }
            | ExprKind::SaturatingBlock { .. }
            | ExprKind::FastMathBlock { .. }
            | ExprKind::DispatchCpu { .. }
            | ExprKind::DispatchGpu { .. }
            | ExprKind::Match { .. }
            | ExprKind::OrControl { .. }
            | ExprKind::Lambda { .. }
            | ExprKind::Range { .. }
            | ExprKind::Path { .. }
            | ExprKind::Forall { .. }
            | ExprKind::StructUpdate { .. }
            | ExprKind::MapLit(_)
            | ExprKind::Yield(_)
            | ExprKind::Spread(_)
            | ExprKind::MethodRef { .. } => false,
        }
    }

    fn is_pure_expr_branch(&self, stmts: &[Stmt], callees: &mut Vec<String>) -> bool {
        stmts.iter().all(|s| match &s.kind {
            StmtKind::Expr(e) => self.is_expr_loop_pure(e, callees),
            StmtKind::Proof(_) => true,
            _ => false,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn match_parallel_reduction(
        &self,
        loop_span: Span,
        idx_var: &str,
        start_expr: Expr,
        end_expr: Expr,
        inner_body: &[Stmt],
        block_inits: &HashMap<String, (Expr, Ty)>,
        prior_locals: &HashSet<String>,
    ) -> Option<(ParallelLoopInfo, Vec<String>)> {
        // Must be zero or more pure local bindings followed by one reduction assignment.
        let (prefix_stmts, red_stmt) = inner_body.split_at(inner_body.len() - 1);
        let red_stmt = &red_stmt[0];

        let mut local_subs: Vec<(String, Expr)> = Vec::new();
        let mut loop_locals: HashSet<String> = HashSet::new();
        let mut callees: Vec<String> = Vec::new();

        for s in prefix_stmts {
            match &s.kind {
                StmtKind::TypedLet { name, value, .. } => {
                    if name == idx_var
                        || block_inits.contains_key(name)
                        || prior_locals.contains(name)
                        || self.param_names.contains(name)
                    {
                        return None;
                    }
                    if !self.is_expr_loop_pure(value, &mut callees) {
                        return None;
                    }
                    let expanded = substitute_locals_bounded(value, &local_subs)?;
                    loop_locals.insert(name.clone());
                    local_subs.push((name.clone(), expanded));
                }
                StmtKind::Assign {
                    target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(name), .. }),
                    op: AssignOp::Assign,
                    value,
                } => {
                    if name == idx_var
                        || block_inits.contains_key(name)
                        || prior_locals.contains(name)
                        || self.param_names.contains(name)
                    {
                        return None;
                    }
                    if !self.is_expr_loop_pure(value, &mut callees) {
                        return None;
                    }
                    let expanded = substitute_locals_bounded(value, &local_subs)?;
                    loop_locals.insert(name.clone());
                    local_subs.push((name.clone(), expanded));
                }
                _ => return None,
            }
        }

        // Extract reduction variable, operation kind (Add vs Mul), and RHS expression.
        let (red_var, is_mul, raw_rhs) = match &red_stmt.kind {
            StmtKind::Assign {
                target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(acc), .. }),
                op,
                value,
            } => {
                if acc == idx_var || loop_locals.contains(acc) {
                    return None;
                }
                match op {
                    AssignOp::AddAssign => (acc.clone(), false, value.clone()),
                    AssignOp::MulAssign => (acc.clone(), true, value.clone()),
                    AssignOp::Assign => match &value.kind {
                        ExprKind::Binary {
                            op: BinOp::Add,
                            left,
                            right,
                        } => {
                            if matches!(&left.kind, ExprKind::Ident(n) if n == acc) {
                                (acc.clone(), false, right.as_ref().clone())
                            } else if matches!(&right.kind, ExprKind::Ident(n) if n == acc) {
                                (acc.clone(), false, left.as_ref().clone())
                            } else {
                                return None;
                            }
                        }
                        ExprKind::Binary {
                            op: BinOp::Mul,
                            left,
                            right,
                        } => {
                            if matches!(&left.kind, ExprKind::Ident(n) if n == acc) {
                                (acc.clone(), true, right.as_ref().clone())
                            } else if matches!(&right.kind, ExprKind::Ident(n) if n == acc) {
                                (acc.clone(), true, left.as_ref().clone())
                            } else {
                                return None;
                            }
                        }
                        _ => return None,
                    },
                    _ => return None,
                }
            }
            _ => return None,
        };

        let rhs_expr = substitute_locals_bounded(&raw_rhs, &local_subs)?;

        // RHS must be pure and must NOT read `red_var` (no loop-carried dep outside reduction).
        if !self.is_expr_loop_pure(&rhs_expr, &mut callees) || expr_mentions_ident(&rhs_expr, &red_var) {
            return None;
        }
        // `red_var` must have been initialized before the loop.
        let acc_ty = block_inits
            .get(&red_var)
            .map(|(_, t)| t.clone())
            .or_else(|| self.local_types.get(&red_var).cloned())
            .unwrap_or(Ty::Unknown);
        let rhs_ty = self.infer_expr_ty(&rhs_expr);

        let is_f64 = matches!(acc_ty.base_ty(), Ty::Float64)
            || (matches!(acc_ty, Ty::Unknown) && matches!(rhs_ty.base_ty(), Ty::Float64));
        let is_i64 = matches!(acc_ty.base_ty(), Ty::Int64)
            || (matches!(acc_ty, Ty::Unknown) && matches!(rhs_ty.base_ty(), Ty::Int64));

        let reduction_op = if is_f64 {
            if is_mul {
                ReductionOp::MulF64
            } else {
                ReductionOp::AddF64
            }
        } else if is_i64 {
            if is_mul {
                ReductionOp::MulI64
            } else {
                ReductionOp::AddI64
            }
        } else {
            return None;
        };

        Some((
            ParallelLoopInfo {
                loop_span,
                induction_var: idx_var.to_string(),
                start_expr,
                end_expr,
                reduction_var: red_var,
                reduction_op,
                rhs_expr,
            },
            callees,
        ))
    }
}

fn analyze_single_fn(
    f: &CollectedFn<'_>,
    index: &SharedIndex<'_>,
    cfg: &OptConfig,
) -> LocalFnAnalysis {
    let mut walker = FnWalker::new(f, index, cfg);
    walker.walk_body();

    let mut mut_params = Vec::new();
    let mut all_param_names = Vec::new();
    let mut reg_idx = 0usize;
    let mut has_any_mut_param = false;
    for p in &f.decl.params {
        match p {
            Param::Regular { mode, name, .. } => {
                all_param_names.push(name.clone());
                if *mode == ParamMode::Mut {
                    mut_params.push((reg_idx, name.clone()));
                    has_any_mut_param = true;
                } else if *mode == ParamMode::Using {
                    has_any_mut_param = true;
                }
                reg_idx += 1;
            }
            Param::Uses { items, .. } => {
                if items.iter().any(|i| i.is_mut) {
                    has_any_mut_param = true;
                }
            }
        }
    }

    let readonly_params: HashSet<String> = walker
        .borrow_params
        .difference(&walker.mutated_params)
        .cloned()
        .collect();

    let has_ensures = cfg.runtime_contracts
        && f.decl
            .contracts
            .iter()
            .any(|c| matches!(c.kind, ContractKind::Ensures));

    let tail_recursive = f.decl.name != "main"
        && !walker.has_defer
        && !walker.has_task_scope
        && !walker.has_addr_of_or_raw_ptr
        && !has_ensures
        && !walker.has_droppable_local
        && !has_any_mut_param
        && check_strict_tail_recursion(f);

    let is_verified = f.decl.modifiers.is_verified && f.decl.modifiers.trusted_reason.is_none();

    let (param_bounds, ret_bound, param_refinements, callee_ensures) = if is_verified && !f.is_generic {
        let pbounds = extract_fn_param_bounds(
            f.decl,
            &index.type_refinements,
            &index.checked.type_aliases,
            &index.const_vals,
        );
        let mut prefs = Vec::new();
        for p in &f.decl.params {
            if let Param::Regular { name, ty, .. } = p {
                let alias_name = type_expr_name(ty);
                if let Some((_, ref_expr)) = index.type_refinements.get(&alias_name) {
                    let rewritten = subst_ident_in_expr(ref_expr, "self", name);
                    let rty = resolve_simple_ty(ty, index.checked);
                    let mut single_allowed = HashMap::new();
                    single_allowed.insert(name.clone(), AssumeBaseTy::from_ty(&rty));
                    for part in split_conjunctions(&rewritten) {
                        if is_safe_assume_expr(
                            part,
                            &single_allowed,
                            &index.struct_field_types,
                            &index.const_names,
                            &index.spec_fns,
                        ) {
                            prefs.push((name.clone(), part.clone()));
                        }
                    }
                }
            }
        }
        let ce = extract_callee_ensures_fact(
            f.decl,
            false,
            index.checked,
            &index.type_refinements,
            &index.struct_field_types,
            &index.const_names,
            &index.const_vals,
            &index.spec_fns,
        );
        let rbound = ce.as_ref().and_then(|c| c.ret_bound.clone());
        (pbounds, rbound, prefs, ce)
    } else {
        (HashMap::new(), None, Vec::new(), None)
    };

    let local_nofree = !walker.has_free_or_unknown_call
        && !walker.has_trusted
        && !walker.has_defer
        && !walker.has_task_scope
        && !walker.has_droppable_local;
    let local_nosync = !walker.has_sync_or_io_call
        && !walker.has_trusted
        && !walker.has_task_scope
        && !walker.has_defer;

    let has_trait_param = f.decl.params.iter().any(|p| match p {
        Param::Regular { ty, .. } => type_expr_mentions_trait(ty, &index.checked.traits),
        _ => false,
    });
    let copy_mono_local = if f.is_generic && !has_trait_param {
        let mut cw = FnWalker::new_with_mode(f, index, cfg, true);
        cw.walk_body();
        let c_nofree = !cw.has_free_or_unknown_call
            && !cw.has_trusted
            && !cw.has_defer
            && !cw.has_task_scope
            && !cw.has_droppable_local;
        let c_nosync = !cw.has_sync_or_io_call
            && !cw.has_trusted
            && !cw.has_task_scope
            && !cw.has_defer
            && cw.parallel_loops.is_empty();
        Some((
            cw.purity,
            c_nofree,
            c_nosync,
            cw.has_trapping,
            cw.captured_params,
            cw.self_captured,
        ))
    } else {
        None
    };

    LocalFnAnalysis {
        key: f.key.clone(),
        owner: f.owner.clone(),
        fn_name: f.decl.name.clone(),
        is_main: f.owner.is_none() && f.decl.name == "main",
        is_total: f.decl.modifiers.is_total,
        is_verified,
        is_no_alloc: f.no_alloc,
        local_purity: walker.purity,
        local_nofree,
        local_nosync,
        copy_mono_local,
        uses_self: walker.uses_self,
        static_method_calls: walker.static_method_calls,
        callees: walker.callees,
        stmt_count: walker.stmt_count,
        has_loops: walker.has_loops,
        has_unbounded_loop: walker.has_unbounded_loop,
        has_nested_loops: walker.has_nested_loops,
        has_trusted: walker.has_trusted,
        has_addr_of_or_raw_ptr: walker.has_addr_of_or_raw_ptr,
        has_uses_param: walker.has_uses_param,
        has_trapping_or_contracts: walker.has_trapping,
        tail_recursive,
        all_param_names,
        readonly_params,
        borrow_readonly_deps: walker.borrow_readonly_deps,
        captured_params: walker.captured_params,
        self_captured: walker.self_captured,
        capture_deps: walker.capture_deps,
        mut_params,
        mutated_params: walker.all_mutated_params,
        param_bounds,
        ret_bound,
        param_refinements,
        callee_ensures,
        aliased_entities: walker.aliased_entities,
        alias_edges: walker.alias_edges,
        vectorizable_loops: walker.vectorizable_loops,
        parallel_loops: walker.parallel_loops,
        non_wrapping_inc_spans: walker.non_wrapping_inc_spans,
    }
}

fn check_strict_tail_recursion(f: &CollectedFn<'_>) -> bool {
    let mut tail_calls = 0usize;
    let mut non_tail_calls = 0usize;
    match &f.decl.body {
        Some(FnBody::Expr(e)) => {
            count_self_calls_expr(
                e,
                &f.decl.name,
                f.owner.is_some(),
                true,
                &mut tail_calls,
                &mut non_tail_calls,
            );
        }
        Some(FnBody::Block(stmts)) => {
            count_self_calls_stmts(
                stmts,
                &f.decl.name,
                f.owner.is_some(),
                true,
                &mut tail_calls,
                &mut non_tail_calls,
            );
        }
        None => return false,
    }
    tail_calls > 0 && non_tail_calls == 0
}

fn is_self_call_callee(callee: &Expr, fn_name: &str, is_method: bool) -> bool {
    match &callee.kind {
        ExprKind::Ident(n) => n == fn_name,
        ExprKind::FieldAccess { base, field, .. } if is_method => {
            field == fn_name && matches!(&base.kind, ExprKind::Ident(b) if b == "self")
        }
        _ => false,
    }
}

fn count_self_calls_stmts(
    stmts: &[Stmt],
    fn_name: &str,
    is_method: bool,
    in_tail: bool,
    tail_calls: &mut usize,
    non_tail_calls: &mut usize,
) {
    let last_idx = stmts.len().saturating_sub(1);
    for (idx, stmt) in stmts.iter().enumerate() {
        let stmt_tail = in_tail && idx == last_idx;
        match &stmt.kind {
            StmtKind::Expr(e) => {
                count_self_calls_expr(e, fn_name, is_method, stmt_tail, tail_calls, non_tail_calls);
            }
            StmtKind::Return { value, guard } => {
                if let Some(g) = guard {
                    let ge = match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => e,
                    };
                    count_self_calls_expr(ge, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
                if let Some(v) = value {
                    count_self_calls_expr(v, fn_name, is_method, true, tail_calls, non_tail_calls);
                }
            }
            StmtKind::TypedLet { value, .. } => {
                count_self_calls_expr(value, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::Assign { target, value, .. } => {
                match target {
                    AssignTarget::Expr(lhs) => {
                        count_self_calls_expr(
                            lhs,
                            fn_name,
                            is_method,
                            false,
                            tail_calls,
                            non_tail_calls,
                        );
                    }
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            count_self_calls_expr(
                                t,
                                fn_name,
                                is_method,
                                false,
                                tail_calls,
                                non_tail_calls,
                            );
                        }
                    }
                    AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                }
                count_self_calls_expr(value, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::While { cond, body, .. } => {
                count_self_calls_expr(cond, fn_name, is_method, false, tail_calls, non_tail_calls);
                count_self_calls_stmts(body, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(g) = guard {
                    let ge = match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => e,
                    };
                    count_self_calls_expr(ge, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
            }
            StmtKind::Defer(body) => {
                count_self_calls_stmts(body, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::For { iter, body, .. } => {
                count_self_calls_expr(iter, fn_name, is_method, false, tail_calls, non_tail_calls);
                count_self_calls_stmts(body, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::Proof(_) => {}
        }
    }
}

fn count_self_calls_expr(
    expr: &Expr,
    fn_name: &str,
    is_method: bool,
    in_tail: bool,
    tail_calls: &mut usize,
    non_tail_calls: &mut usize,
) {
    match &expr.kind {
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            if is_self_call_callee(callee, fn_name, is_method) && block.is_none() {
                if in_tail {
                    *tail_calls += 1;
                } else {
                    *non_tail_calls += 1;
                }
            } else {
                count_self_calls_expr(callee, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            for a in args {
                count_self_calls_expr(&a.value, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            if let Some(blk) = block {
                count_self_calls_stmts(&blk.body, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                    count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
            }
            count_self_calls_stmts(then_branch, fn_name, is_method, in_tail, tail_calls, non_tail_calls);
            for (c, b) in elsifs {
                match c {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
                    }
                }
                count_self_calls_stmts(b, fn_name, is_method, in_tail, tail_calls, non_tail_calls);
            }
            if let Some(eb) = else_branch {
                count_self_calls_stmts(eb, fn_name, is_method, in_tail, tail_calls, non_tail_calls);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            count_self_calls_expr(scrutinee, fn_name, is_method, false, tail_calls, non_tail_calls);
            for arm in arms {
                count_self_calls_pattern(
                    &arm.pattern,
                    fn_name,
                    is_method,
                    tail_calls,
                    non_tail_calls,
                );
                count_self_calls_stmts(&arm.body, fn_name, is_method, in_tail, tail_calls, non_tail_calls);
            }
        }
        ExprKind::Unary { expr, .. } => {
            count_self_calls_expr(expr, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::Binary { left, right, .. } => {
            count_self_calls_expr(left, fn_name, is_method, false, tail_calls, non_tail_calls);
            count_self_calls_expr(right, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::Index { base, index } => {
            count_self_calls_expr(base, fn_name, is_method, false, tail_calls, non_tail_calls);
            count_self_calls_expr(index, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            count_self_calls_expr(base, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
            for e in es {
                count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                count_self_calls_expr(s, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            if let Some(e) = end {
                count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::OrControl { expr, fallback } => {
            count_self_calls_expr(expr, fn_name, is_method, false, tail_calls, non_tail_calls);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
                OrFallback::Block(stmts) => {
                    count_self_calls_stmts(
                        stmts,
                        fn_name,
                        is_method,
                        false,
                        tail_calls,
                        non_tail_calls,
                    );
                }
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
            }
        }
        ExprKind::Lambda {
            body, block_body, ..
        } => {
            count_self_calls_expr(body, fn_name, is_method, false, tail_calls, non_tail_calls);
            if let Some(stmts) = block_body {
                count_self_calls_stmts(stmts, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::TrustedBlock { body, .. }
        | ExprKind::SaturatingBlock { body }
        | ExprKind::FastMathBlock { body } => {
            count_self_calls_stmts(body, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                count_self_calls_stmts(
                    &arm.body,
                    fn_name,
                    is_method,
                    false,
                    tail_calls,
                    non_tail_calls,
                );
            }
            count_self_calls_stmts(
                fallback,
                fn_name,
                is_method,
                false,
                tail_calls,
                non_tail_calls,
            );
        }
        ExprKind::DispatchGpu { arms, fallback } => {
            for arm in arms {
                count_self_calls_stmts(
                    &arm.body,
                    fn_name,
                    is_method,
                    false,
                    tail_calls,
                    non_tail_calls,
                );
            }
            count_self_calls_stmts(
                fallback,
                fn_name,
                is_method,
                false,
                tail_calls,
                non_tail_calls,
            );
        }
        ExprKind::Forall { domain, body, .. } => {
            count_self_calls_expr(domain, fn_name, is_method, false, tail_calls, non_tail_calls);
            count_self_calls_expr(body, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::BoolLit(_)
        | ExprKind::Nil
        | ExprKind::StringLit(_)
        | ExprKind::Symbol(_)
        | ExprKind::Ident(_)
        | ExprKind::FieldRef(_) => {}
        ExprKind::StructUpdate { base, updates } => {
            count_self_calls_expr(base, fn_name, is_method, false, tail_calls, non_tail_calls);
            for (_, v) in updates {
                count_self_calls_expr(v, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                count_self_calls_expr(k, fn_name, is_method, false, tail_calls, non_tail_calls);
                count_self_calls_expr(v, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::Yield(args) => {
            for a in args {
                count_self_calls_expr(a, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::Spread(inner) => {
            count_self_calls_expr(inner, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::MethodRef { receiver, .. } => {
            count_self_calls_expr(receiver, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
    }
}

fn count_self_calls_pattern(
    pat: &Pattern,
    fn_name: &str,
    is_method: bool,
    tail_calls: &mut usize,
    non_tail_calls: &mut usize,
) {
    match pat {
        Pattern::Literal(e) => {
            count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        Pattern::Range { start, end, .. } => {
            count_self_calls_expr(start, fn_name, is_method, false, tail_calls, non_tail_calls);
            count_self_calls_expr(end, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        Pattern::Or(ps) | Pattern::Tuple(ps) => {
            for p in ps {
                count_self_calls_pattern(p, fn_name, is_method, tail_calls, non_tail_calls);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                count_self_calls_pattern(a, fn_name, is_method, tail_calls, non_tail_calls);
            }
        }
        Pattern::Wildcard | Pattern::Ident(_) => {}
    }
}

fn expr_root_ident(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Ident(n) => Some(n.as_str()),
        // C7: `@field` aliases `self` (NOT a separate variable named `field`)!
        ExprKind::FieldRef(_) => Some("self"),
        ExprKind::Unary {
            op: UnaryOp::Mut | UnaryOp::Take,
            expr,
        } => expr_root_ident(expr),
        ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => expr_root_ident(base),
        _ => None,
    }
}

fn expr_mentions_ident(expr: &Expr, name: &str) -> bool {
    match &expr.kind {
        ExprKind::Ident(n) => n == name,
        ExprKind::Unary { expr, .. } => expr_mentions_ident(expr, name),
        ExprKind::Binary { left, right, .. } => {
            expr_mentions_ident(left, name) || expr_mentions_ident(right, name)
        }
        ExprKind::Index { base, index } => {
            expr_mentions_ident(base, name) || expr_mentions_ident(index, name)
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            expr_mentions_ident(base, name)
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            expr_mentions_ident(callee, name)
                || args.iter().any(|a| expr_mentions_ident(&a.value, name))
                || block
                    .as_ref()
                    .is_some_and(|b| b.body.iter().any(|s| stmt_mentions_ident(s, name)))
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
            es.iter().any(|e| expr_mentions_ident(e, name))
        }
        ExprKind::InterpolatedString(parts) => parts.iter().any(|p| match p {
            StringPart::Expr(e) => expr_mentions_ident(e, name),
            StringPart::Literal(_) => false,
        }),
        ExprKind::Range { start, end, .. } => {
            start.as_deref().is_some_and(|e| expr_mentions_ident(e, name))
                || end.as_deref().is_some_and(|e| expr_mentions_ident(e, name))
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let c_hit = match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => expr_mentions_ident(e, name),
            };
            c_hit
                || then_branch.iter().any(|s| stmt_mentions_ident(s, name))
                || elsifs.iter().any(|(c, b)| {
                    (match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            expr_mentions_ident(e, name)
                        }
                    }) || b.iter().any(|s| stmt_mentions_ident(s, name))
                })
                || else_branch
                    .as_deref()
                    .is_some_and(|b| b.iter().any(|s| stmt_mentions_ident(s, name)))
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_mentions_ident(scrutinee, name)
                || arms.iter().any(|a| {
                    pattern_mentions_ident(&a.pattern, name)
                        || (!pattern_binds_ident(&a.pattern, name)
                            && a.body.iter().any(|s| stmt_mentions_ident(s, name)))
                })
        }
        ExprKind::OrControl { expr, fallback } => {
            expr_mentions_ident(expr, name)
                || match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                        expr_mentions_ident(e, name)
                    }
                    OrFallback::Block(stmts) => stmts.iter().any(|s| stmt_mentions_ident(s, name)),
                    _ => false,
                }
        }
        ExprKind::Lambda {
            params,
            body,
            block_body,
            ..
        } => {
            !params.iter().any(|p| p == name)
                && (expr_mentions_ident(body, name)
                    || block_body
                        .as_ref()
                        .is_some_and(|stmts| stmts.iter().any(|s| stmt_mentions_ident(s, name))))
        }
        ExprKind::TrustedBlock { body, .. }
        | ExprKind::SaturatingBlock { body }
        | ExprKind::FastMathBlock { body } => {
            body.iter().any(|s| stmt_mentions_ident(s, name))
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            arms.iter()
                .any(|a| a.body.iter().any(|s| stmt_mentions_ident(s, name)))
                || fallback.iter().any(|s| stmt_mentions_ident(s, name))
        }
        ExprKind::DispatchGpu { arms, fallback } => {
            arms.iter()
                .any(|a| a.body.iter().any(|s| stmt_mentions_ident(s, name)))
                || fallback.iter().any(|s| stmt_mentions_ident(s, name))
        }
        ExprKind::Forall { var, domain, body } => {
            expr_mentions_ident(domain, name) || (var != name && expr_mentions_ident(body, name))
        }
        ExprKind::StructUpdate { base, updates } => {
            expr_mentions_ident(base, name)
                || updates.iter().any(|(_, v)| expr_mentions_ident(v, name))
        }
        ExprKind::MapLit(entries) => entries
            .iter()
            .any(|(k, v)| expr_mentions_ident(k, name) || expr_mentions_ident(v, name)),
        ExprKind::Yield(args) => args.iter().any(|a| expr_mentions_ident(a, name)),
        ExprKind::Spread(inner) => expr_mentions_ident(inner, name),
        _ => false,
    }
}

fn pattern_binds_ident(pat: &Pattern, name: &str) -> bool {
    match pat {
        Pattern::Ident(n) => n == name,
        Pattern::Tuple(ps) | Pattern::Or(ps) => ps.iter().any(|p| pattern_binds_ident(p, name)),
        Pattern::Variant { args, .. } => args.iter().any(|a| pattern_binds_ident(a, name)),
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => false,
    }
}

fn pattern_mentions_ident(pat: &Pattern, name: &str) -> bool {
    match pat {
        Pattern::Literal(e) => expr_mentions_ident(e, name),
        Pattern::Range { start, end, .. } => {
            expr_mentions_ident(start, name) || expr_mentions_ident(end, name)
        }
        Pattern::Or(ps) | Pattern::Tuple(ps) => ps.iter().any(|p| pattern_mentions_ident(p, name)),
        Pattern::Variant { args, .. } => args.iter().any(|a| pattern_mentions_ident(a, name)),
        Pattern::Wildcard | Pattern::Ident(_) => false,
    }
}

fn collect_pattern_bound_vars(pat: &Pattern, out: &mut HashSet<String>) {
    match pat {
        Pattern::Ident(n) if n != "_" => {
            out.insert(n.clone());
        }
        Pattern::Tuple(ps) | Pattern::Or(ps) => {
            for p in ps {
                collect_pattern_bound_vars(p, out);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                collect_pattern_bound_vars(a, out);
            }
        }
        _ => {}
    }
}

fn stmt_mentions_ident(stmt: &Stmt, name: &str) -> bool {
    match &stmt.kind {
        StmtKind::Expr(e) => expr_mentions_ident(e, name),
        StmtKind::TypedLet { value, .. } => expr_mentions_ident(value, name),
        StmtKind::Assign { target, value, .. } => {
            expr_mentions_ident(value, name)
                || match target {
                    AssignTarget::Expr(lhs) => expr_mentions_ident(lhs, name),
                    AssignTarget::Multi(targets) => {
                        targets.iter().any(|t| expr_mentions_ident(t, name))
                    }
                    AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => false,
                }
        }
        StmtKind::Return { value, guard } => {
            value.as_ref().is_some_and(|v| expr_mentions_ident(v, name))
                || guard.as_ref().is_some_and(|g| match g {
                    PostfixGuard::If(e) | PostfixGuard::Unless(e) => expr_mentions_ident(e, name),
                })
        }
        StmtKind::Break { guard } | StmtKind::Next { guard } => {
            guard.as_ref().is_some_and(|g| match g {
                PostfixGuard::If(e) | PostfixGuard::Unless(e) => expr_mentions_ident(e, name),
            })
        }
        StmtKind::While { cond, body, .. } => {
            expr_mentions_ident(cond, name) || body.iter().any(|s| stmt_mentions_ident(s, name))
        }
        StmtKind::For {
            pattern,
            iter,
            body,
        } => {
            expr_mentions_ident(iter, name)
                || pattern_mentions_ident(pattern, name)
                || (!pattern_binds_ident(pattern, name)
                    && body.iter().any(|s| stmt_mentions_ident(s, name)))
        }
        StmtKind::Defer(body) | StmtKind::Proof(body) => {
            body.iter().any(|s| stmt_mentions_ident(s, name))
        }
    }
}

fn is_int_lit_one(expr: &Expr) -> bool {
    if let ExprKind::IntLit(raw) = &expr.kind {
        let num_part = raw.split('_').next().unwrap_or("");
        num_part == "1" || num_part == "0x1" || num_part == "0b1"
    } else {
        false
    }
}

fn is_unit_increment(stmt: &Stmt, idx_var: &str) -> bool {
    match &stmt.kind {
        StmtKind::Assign {
            target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
            op: AssignOp::AddAssign,
            value,
        } => n == idx_var && is_int_lit_one(value),
        StmtKind::Assign {
            target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
            op: AssignOp::Assign,
            value:
                Expr {
                    kind:
                        ExprKind::Binary {
                            op: BinOp::Add,
                            left,
                            right,
                        },
                    ..
                },
        } => {
            n == idx_var
                && ((matches!(&left.kind, ExprKind::Ident(l) if l == idx_var) && is_int_lit_one(right))
                    || (matches!(&right.kind, ExprKind::Ident(r) if r == idx_var)
                        && is_int_lit_one(left)))
        }
        _ => false,
    }
}

fn extract_const_pos_inc(
    stmt: &Stmt,
    const_vals: &HashMap<String, i128>,
) -> Option<(String, i128)> {
    match &stmt.kind {
        StmtKind::Assign {
            target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
            op: AssignOp::AddAssign,
            value,
        } => {
            let k = eval_const_i128(value, const_vals)?;
            (1..=1024).contains(&k).then(|| (n.clone(), k))
        }
        StmtKind::Assign {
            target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
            op: AssignOp::Assign,
            value:
                Expr {
                    kind:
                        ExprKind::Binary {
                            op: BinOp::Add,
                            left,
                            right,
                        },
                    ..
                },
        } => {
            if matches!(&left.kind, ExprKind::Ident(l) if l == n) {
                let k = eval_const_i128(right, const_vals)?;
                (1..=1024).contains(&k).then(|| (n.clone(), k))
            } else if matches!(&right.kind, ExprKind::Ident(r) if r == n) {
                let k = eval_const_i128(left, const_vals)?;
                (1..=1024).contains(&k).then(|| (n.clone(), k))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn extract_var_plus_const(
    expr: &Expr,
    var: &str,
    const_vals: &HashMap<String, i128>,
) -> Option<i128> {
    if let ExprKind::Binary {
        op: BinOp::Add,
        left,
        right,
    } = &expr.kind
    {
        if matches!(&left.kind, ExprKind::Ident(n) if n == var) {
            return eval_const_i128(right, const_vals);
        }
        if matches!(&right.kind, ExprKind::Ident(n) if n == var) {
            return eval_const_i128(left, const_vals);
        }
    }
    None
}

fn collect_const_pos_inc_vars(
    stmts: &[Stmt],
    const_vals: &HashMap<String, i128>,
    out: &mut Vec<String>,
) {
    for stmt in stmts {
        if let Some((var, _)) = extract_const_pos_inc(stmt, const_vals) {
            out.push(var);
            continue;
        }
        if let StmtKind::Expr(e) = &stmt.kind {
            match &e.kind {
                ExprKind::If {
                    then_branch,
                    elsifs,
                    else_branch,
                    ..
                } => {
                    collect_const_pos_inc_vars(then_branch, const_vals, out);
                    for (_, b) in elsifs {
                        collect_const_pos_inc_vars(b, const_vals, out);
                    }
                    if let Some(eb) = else_branch {
                        collect_const_pos_inc_vars(eb, const_vals, out);
                    }
                }
                ExprKind::Match { arms, .. } => {
                    for a in arms {
                        collect_const_pos_inc_vars(&a.body, const_vals, out);
                    }
                }
                _ => {}
            }
        }
    }
}

fn max_var_inc_delta_in_stmts(
    stmts: &[Stmt],
    var: &str,
    const_vals: &HashMap<String, i128>,
) -> Option<i128> {
    let mut total: i128 = 0;
    for stmt in stmts {
        if let Some((v, k)) = extract_const_pos_inc(stmt, const_vals) {
            if v == var {
                total = total.checked_add(k)?;
                continue;
            }
        }
        if let StmtKind::Expr(Expr {
            kind:
                ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                },
            ..
        }) = &stmt.kind
        {
            let mut cmods = HashSet::new();
            match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                    collect_modified_vars_expr(e, &mut cmods);
                }
            }
            if cmods.contains(var) {
                return None;
            }
            let mut max_b = max_var_inc_delta_in_stmts(then_branch, var, const_vals)?;
            for (c, b) in elsifs {
                let mut emods = HashSet::new();
                match c {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        collect_modified_vars_expr(e, &mut emods);
                    }
                }
                if emods.contains(var) {
                    return None;
                }
                max_b = max_b.max(max_var_inc_delta_in_stmts(b, var, const_vals)?);
            }
            if let Some(eb) = else_branch {
                max_b = max_b.max(max_var_inc_delta_in_stmts(eb, var, const_vals)?);
            }
            total = total.checked_add(max_b)?;
            continue;
        }
        let mut smods = HashSet::new();
        collect_modified_vars(std::slice::from_ref(stmt), &mut smods);
        if smods.contains(var) {
            return None;
        }
    }
    Some(total)
}

fn stmt_block_always_diverges(stmts: &[Stmt]) -> bool {
    stmts.last().is_some_and(|s| {
        matches!(
            s.kind,
            StmtKind::Return { guard: None, .. }
                | StmtKind::Break { guard: None }
                | StmtKind::Next { guard: None }
        )
    })
}

fn is_safe_non_capturing_container_mut_method(bty: &Ty, field: &str) -> bool {
    matches!(bty.base_ty(), Ty::Array(_) | Ty::String | Ty::Bytes)
        && matches!(
            field,
            "push!"
                | "pop!"
                | "clear!"
                | "reserve!"
                | "shrink_to_fit!"
                | "truncate!"
                | "swap!"
                | "reverse!"
                | "sort!"
                | "extend_bytes!"
                | "push_byte!"
                | "push_str!"
                | "push_char!"
        )
}

fn expr_mentions_self(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::FieldRef(_) => true,
        ExprKind::Ident(n) => n == "self",
        ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => expr_mentions_self(expr),
        ExprKind::Binary { left, right, .. } => {
            expr_mentions_self(left) || expr_mentions_self(right)
        }
        ExprKind::Index { base, index } => expr_mentions_self(base) || expr_mentions_self(index),
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            expr_mentions_self(base)
        }
        ExprKind::Tuple(es) | ExprKind::ArrayLit(es) | ExprKind::Yield(es) => {
            es.iter().any(expr_mentions_self)
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            expr_mentions_self(callee)
                || args.iter().any(|a| expr_mentions_self(&a.value))
                || block
                    .as_ref()
                    .is_some_and(|b| b.body.iter().any(stmt_mentions_self))
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let cond_has = match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => expr_mentions_self(e),
            };
            cond_has
                || then_branch.iter().any(stmt_mentions_self)
                || elsifs.iter().any(|(c, b)| {
                    let ch = match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            expr_mentions_self(e)
                        }
                    };
                    ch || b.iter().any(stmt_mentions_self)
                })
                || else_branch
                    .as_deref()
                    .is_some_and(|b| b.iter().any(stmt_mentions_self))
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_mentions_self(scrutinee)
                || arms.iter().any(|a| a.body.iter().any(stmt_mentions_self))
        }
        ExprKind::Lambda {
            body, block_body, ..
        } => {
            expr_mentions_self(body)
                || block_body
                    .as_deref()
                    .is_some_and(|ss| ss.iter().any(stmt_mentions_self))
        }
        ExprKind::MethodRef { receiver, .. } => expr_mentions_self(receiver),
        ExprKind::StructUpdate { base, updates } => {
            expr_mentions_self(base) || updates.iter().any(|(_, v)| expr_mentions_self(v))
        }
        ExprKind::MapLit(entries) => entries
            .iter()
            .any(|(k, v)| expr_mentions_self(k) || expr_mentions_self(v)),
        ExprKind::InterpolatedString(parts) => parts.iter().any(|p| match p {
            StringPart::Expr(e) => expr_mentions_self(e),
            _ => false,
        }),
        ExprKind::TrustedBlock { body, .. }
        | ExprKind::SaturatingBlock { body }
        | ExprKind::FastMathBlock { body } => body.iter().any(stmt_mentions_self),
        ExprKind::OrControl { expr, fallback } => {
            expr_mentions_self(expr)
                || match fallback {
                    OrFallback::Expr(e) | OrFallback::Return(Some(e)) => expr_mentions_self(e),
                    OrFallback::Block(ss) => ss.iter().any(stmt_mentions_self),
                    _ => false,
                }
        }
        _ => false,
    }
}

fn stmt_mentions_self(stmt: &Stmt) -> bool {
    match &stmt.kind {
        StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => expr_mentions_self(e),
        StmtKind::Assign { target, value, .. } => {
            expr_mentions_self(value)
                || match target {
                    AssignTarget::Expr(lhs) => expr_mentions_self(lhs),
                    AssignTarget::Multi(ts) => ts.iter().any(expr_mentions_self),
                    AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => false,
                }
        }
        StmtKind::Return { value, guard } => {
            value.as_ref().is_some_and(expr_mentions_self)
                || guard.as_ref().is_some_and(|g| match g {
                    PostfixGuard::If(e) | PostfixGuard::Unless(e) => expr_mentions_self(e),
                })
        }
        StmtKind::Break { guard } | StmtKind::Next { guard } => {
            guard.as_ref().is_some_and(|g| match g {
                PostfixGuard::If(e) | PostfixGuard::Unless(e) => expr_mentions_self(e),
            })
        }
        StmtKind::While { cond, body, .. } => {
            expr_mentions_self(cond) || body.iter().any(stmt_mentions_self)
        }
        StmtKind::For { iter, body, .. } => {
            expr_mentions_self(iter) || body.iter().any(stmt_mentions_self)
        }
        StmtKind::Defer(body) | StmtKind::Proof(body) => body.iter().any(stmt_mentions_self),
    }
}

fn collect_modified_vars(stmts: &[Stmt], out: &mut HashSet<String>) {
    for s in stmts {
        match &s.kind {
            StmtKind::TypedLet { name, value, .. } => {
                out.insert(name.clone());
                collect_modified_vars_expr(value, out);
            }
            StmtKind::Assign { target, value, .. } => {
                collect_modified_vars_expr(value, out);
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let Some(root) = expr_root_ident(lhs) {
                            out.insert(root.to_string());
                        }
                        collect_modified_vars_expr(lhs, out);
                    }
                    AssignTarget::Tuple(names) => {
                        for n in names {
                            out.insert(n.clone());
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            if let Some(root) = expr_root_ident(t) {
                                if root != "_" {
                                    out.insert(root.to_string());
                                }
                            }
                            collect_modified_vars_expr(t, out);
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        for (_, binding) in fields {
                            if binding != "_" {
                                out.insert(binding.clone());
                            }
                        }
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    collect_modified_vars_expr(v, out);
                }
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    collect_modified_vars_expr(e, out);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    collect_modified_vars_expr(e, out);
                }
            }
            StmtKind::While { cond, body, .. } => {
                collect_modified_vars_expr(cond, out);
                collect_modified_vars(body, out);
            }
            StmtKind::Defer(body) => {
                collect_modified_vars(body, out);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                collect_modified_vars_expr(iter, out);
                collect_pattern_bound_vars(pattern, out);
                collect_modified_vars(body, out);
            }
            StmtKind::Expr(e) => collect_modified_vars_expr(e, out),
            StmtKind::Proof(_) => {}
        }
    }
}

fn collect_modified_vars_expr(expr: &Expr, out: &mut HashSet<String>) {
    match &expr.kind {
        ExprKind::Unary { op, expr: inner } => {
            if matches!(op, UnaryOp::Mut) {
                if let Some(root) = expr_root_ident(inner) {
                    out.insert(root.to_string());
                }
            }
            collect_modified_vars_expr(inner, out);
        }
        ExprKind::Binary { op, left, right } => {
            if *op == BinOp::Shl {
                if let Some(root) = expr_root_ident(left) {
                    out.insert(root.to_string());
                }
            }
            collect_modified_vars_expr(left, out);
            collect_modified_vars_expr(right, out);
        }
        ExprKind::Index { base, index } => {
            collect_modified_vars_expr(base, out);
            collect_modified_vars_expr(index, out);
        }
        ExprKind::FieldAccess { base, field, .. } => {
            if field.ends_with('!') {
                if let Some(root) = expr_root_ident(base) {
                    out.insert(root.to_string());
                }
            }
            collect_modified_vars_expr(base, out);
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                    collect_modified_vars_expr(e, out);
                }
            }
            collect_modified_vars(then_branch, out);
            for (c, b) in elsifs {
                match c {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        collect_modified_vars_expr(e, out);
                    }
                }
                collect_modified_vars(b, out);
            }
            if let Some(eb) = else_branch {
                collect_modified_vars(eb, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_modified_vars_expr(scrutinee, out);
            for a in arms {
                collect_modified_vars(&a.body, out);
            }
        }
        ExprKind::OrControl { expr, fallback } => {
            collect_modified_vars_expr(expr, out);
            match fallback {
                OrFallback::Block(stmts) => collect_modified_vars(stmts, out),
                OrFallback::Expr(e) | OrFallback::Return(Some(e)) => {
                    collect_modified_vars_expr(e, out);
                }
                _ => {}
            }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                if matches!(&base.kind, ExprKind::Ident(b) if b == "Mem") && field == "addr_of" {
                    for a in args {
                        if let Some(root) = expr_root_ident(&a.value) {
                            out.insert(root.to_string());
                        }
                    }
                }
            }
            collect_modified_vars_expr(callee, out);
            for a in args {
                collect_modified_vars_expr(&a.value, out);
            }
            if let Some(blk) = block {
                collect_modified_vars(&blk.body, out);
            }
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_modified_vars_expr(base, out);
            for (_, v) in updates {
                collect_modified_vars_expr(v, out);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                collect_modified_vars_expr(k, out);
                collect_modified_vars_expr(v, out);
            }
        }
        ExprKind::Spread(inner) => collect_modified_vars_expr(inner, out),
        ExprKind::Tuple(es) | ExprKind::ArrayLit(es) | ExprKind::Yield(es) => {
            for e in es {
                collect_modified_vars_expr(e, out);
            }
        }
        ExprKind::TrustedBlock { body, .. }
        | ExprKind::SaturatingBlock { body }
        | ExprKind::FastMathBlock { body } => collect_modified_vars(body, out),
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                collect_modified_vars(&arm.body, out);
            }
            collect_modified_vars(fallback, out);
        }
        ExprKind::DispatchGpu { arms, fallback } => {
            for arm in arms {
                collect_modified_vars(&arm.body, out);
            }
            collect_modified_vars(fallback, out);
        }
        _ => {}
    }
}

fn find_last_assign_expr(stmts: &[Stmt], var: &str) -> Option<Expr> {
    for s in stmts.iter().rev() {
        match &s.kind {
            StmtKind::TypedLet { name, value, .. } if name == var => return Some(value.clone()),
            StmtKind::Assign {
                target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
                op: AssignOp::Assign,
                value,
            } if n == var => return Some(value.clone()),
            _ => {}
        }
    }
    None
}

fn expr_narrow_int_bounds(expr: &Expr) -> Option<(u32, i128, i128)> {
    match &expr.kind {
        ExprKind::IntLit(raw) => {
            if raw.ends_with("_u8") {
                Some((8, 0, u8::MAX as i128))
            } else if raw.ends_with("_i8") {
                Some((8, i8::MIN as i128, i8::MAX as i128))
            } else if raw.ends_with("_u16") {
                Some((16, 0, u16::MAX as i128))
            } else if raw.ends_with("_i16") {
                Some((16, i16::MIN as i128, i16::MAX as i128))
            } else if raw.ends_with("_u32") {
                Some((32, 0, u32::MAX as i128))
            } else if raw.ends_with("_i32") {
                Some((32, i32::MIN as i128, i32::MAX as i128))
            } else {
                None
            }
        }
        ExprKind::Unary { expr: inner, .. } => expr_narrow_int_bounds(inner),
        ExprKind::Binary { left, right, .. } => {
            expr_narrow_int_bounds(left).or_else(|| expr_narrow_int_bounds(right))
        }
        _ => None,
    }
}

fn type_expr_mentions_trait(
    ty: &TypeExpr,
    traits: &HashMap<String, demantoid_typeck::TraitInfo>,
) -> bool {
    match &ty.kind {
        TypeKind::Named { path, args } => {
            path.last().is_some_and(|n| traits.contains_key(n))
                || args.iter().any(|a| match a {
                    TypeArg::Type(t) => type_expr_mentions_trait(t, traits),
                    TypeArg::ConstExpr(_) => false,
                })
        }
        TypeKind::Optional(inner) | TypeKind::Mut(inner) => {
            type_expr_mentions_trait(inner, traits)
        }
        TypeKind::Tuple(ts) | TypeKind::Sum(ts) => {
            ts.iter().any(|t| type_expr_mentions_trait(t, traits))
        }
        TypeKind::Fn { params, ret } => {
            params.iter().any(|t| type_expr_mentions_trait(t, traits))
                || type_expr_mentions_trait(ret, traits)
        }
        TypeKind::Any(_) => true,
    }
}

fn is_builtin_readonly_aggregate_ty(ty: &Ty) -> bool {
    matches!(
        ty.base_ty(),
        Ty::Array(_)
            | Ty::FixedArray(_, _)
            | Ty::Bytes
            | Ty::Str
            | Ty::String
            | Ty::Option(_)
            | Ty::Result(_, _)
    )
}

fn substitute_locals_bounded(expr: &Expr, subs: &[(String, Expr)]) -> Option<Expr> {
    let mut budget = 512usize;
    substitute_locals_rec(expr, subs, &mut budget)
}

fn substitute_locals_rec(expr: &Expr, subs: &[(String, Expr)], budget: &mut usize) -> Option<Expr> {
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    if subs.is_empty() {
        return Some(expr.clone());
    }
    let kind = match &expr.kind {
        ExprKind::Ident(n) => {
            for (k, v) in subs.iter().rev() {
                if k == n {
                    return Some(v.clone());
                }
            }
            expr.kind.clone()
        }
        ExprKind::Unary { op, expr: inner } => ExprKind::Unary {
            op: *op,
            expr: Box::new(substitute_locals_rec(inner, subs, budget)?),
        },
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op: *op,
            left: Box::new(substitute_locals_rec(left, subs, budget)?),
            right: Box::new(substitute_locals_rec(right, subs, budget)?),
        },
        ExprKind::Index { base, index } => ExprKind::Index {
            base: Box::new(substitute_locals_rec(base, subs, budget)?),
            index: Box::new(substitute_locals_rec(index, subs, budget)?),
        },
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav,
        } => ExprKind::FieldAccess {
            base: Box::new(substitute_locals_rec(base, subs, budget)?),
            field: field.clone(),
            safe_nav: *safe_nav,
        },
        ExprKind::Call {
            callee,
            type_args,
            args,
            block,
        } => {
            let new_callee = Box::new(substitute_locals_rec(callee, subs, budget)?);
            let mut new_args = Vec::with_capacity(args.len());
            for a in args {
                new_args.push(Arg {
                    name: a.name.clone(),
                    value: substitute_locals_rec(&a.value, subs, budget)?,
                    span: a.span,
                });
            }
            ExprKind::Call {
                callee: new_callee,
                type_args: type_args.clone(),
                args: new_args,
                block: block.clone(),
            }
        }
        ExprKind::Tuple(es) => {
            let mut out = Vec::with_capacity(es.len());
            for e in es {
                out.push(substitute_locals_rec(e, subs, budget)?);
            }
            ExprKind::Tuple(out)
        }
        ExprKind::StructUpdate { base, updates } => {
            let new_base = Box::new(substitute_locals_rec(base, subs, budget)?);
            let mut new_upd = Vec::with_capacity(updates.len());
            for (k, v) in updates {
                new_upd.push((k.clone(), substitute_locals_rec(v, subs, budget)?));
            }
            ExprKind::StructUpdate {
                base: new_base,
                updates: new_upd,
            }
        }
        ExprKind::MapLit(entries) => {
            let mut out = Vec::with_capacity(entries.len());
            for (k, v) in entries {
                out.push((
                    substitute_locals_rec(k, subs, budget)?,
                    substitute_locals_rec(v, subs, budget)?,
                ));
            }
            ExprKind::MapLit(out)
        }
        ExprKind::Yield(args) => {
            let mut out = Vec::with_capacity(args.len());
            for a in args {
                out.push(substitute_locals_rec(a, subs, budget)?);
            }
            ExprKind::Yield(out)
        }
        ExprKind::Spread(inner) => {
            ExprKind::Spread(Box::new(substitute_locals_rec(inner, subs, budget)?))
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let sub_cond = |c: &IfCond, b: &mut usize| -> Option<IfCond> {
                match c {
                    IfCond::Expr(e) => Some(IfCond::Expr(substitute_locals_rec(e, subs, b)?)),
                    IfCond::Binding { pattern, value } => Some(IfCond::Binding {
                        pattern: pattern.clone(),
                        value: substitute_locals_rec(value, subs, b)?,
                    }),
                }
            };
            let sub_stmts = |stmts: &[Stmt], b: &mut usize| -> Option<Vec<Stmt>> {
                let mut out = Vec::with_capacity(stmts.len());
                for s in stmts {
                    let kind = match &s.kind {
                        StmtKind::Expr(e) => {
                            StmtKind::Expr(substitute_locals_rec(e, subs, b)?)
                        }
                        _ => s.kind.clone(),
                    };
                    out.push(Stmt {
                        attrs: s.attrs.clone(),
                        kind,
                        span: s.span,
                    });
                }
                Some(out)
            };
            let new_cond = Box::new(sub_cond(cond, budget)?);
            let new_then = sub_stmts(then_branch, budget)?;
            let mut new_elsifs = Vec::with_capacity(elsifs.len());
            for (c, b) in elsifs {
                new_elsifs.push((sub_cond(c, budget)?, sub_stmts(b, budget)?));
            }
            let new_else = match else_branch {
                Some(b) => Some(sub_stmts(b, budget)?),
                None => None,
            };
            ExprKind::If {
                cond: new_cond,
                then_branch: new_then,
                elsifs: new_elsifs,
                else_branch: new_else,
            }
        }
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => ExprKind::Range {
            start: match start {
                Some(e) => Some(Box::new(substitute_locals_rec(e, subs, budget)?)),
                None => None,
            },
            end: match end {
                Some(e) => Some(Box::new(substitute_locals_rec(e, subs, budget)?)),
                None => None,
            },
            inclusive: *inclusive,
        },
        _ => expr.kind.clone(),
    };
    Some(Expr {
        kind,
        span: expr.span,
    })
}
