use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::{CheckedProgram, Ty};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Purity {
    Pure,
    ReadOnly,
    #[default]
    Impure,
}

impl Purity {
    pub(super) fn meet(self, other: Self) -> Self {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerAllocHint {
    /// Pre-reserve an `Array` grown inside a loop with an inferred initial element capacity.
    ArrayPreReserve(usize),
    /// Pre-reserve a `String` grown inside a loop with an inferred initial byte capacity.
    StringPreReserve(usize),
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
    pub container_alloc_hints: HashMap<String, ContainerAllocHint>,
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

pub(super) struct CollectedFn<'a> {
    pub(super) key: String,
    pub(super) owner: Option<String>,
    pub(super) no_alloc: bool,
    pub(super) is_generic: bool,
    pub(super) decl: &'a FnDecl,
}

pub(super) struct SharedIndex<'a> {
    pub(super) checked: &'a CheckedProgram,
    pub(super) known_fns: HashSet<String>,
    pub(super) known_free_fns: HashSet<String>,
    pub(super) methods_by_name: HashMap<String, Vec<String>>,
    pub(super) struct_fields: HashSet<String>,
    pub(super) struct_field_types: HashMap<String, HashMap<String, AssumeBaseTy>>,
    pub(super) const_names: HashSet<String>,
    pub(super) static_names: HashSet<String>,
    pub(super) const_vals: HashMap<String, i128>,
    pub(super) type_refinements: HashMap<String, (TypeExpr, Expr)>,
    pub(super) spec_fns: HashSet<String>,
    pub(super) extern_libs: HashSet<String>,
    pub(super) extern_methods: HashSet<String>,
    pub(super) droppable_types: HashSet<String>,
    pub(super) fn_param_names: HashMap<String, Vec<String>>,
    pub(super) fn_param_modes: HashMap<String, Vec<(ParamMode, String)>>,
    pub(super) fn_mut_param_indices: HashMap<String, Vec<(usize, String)>>,
}

pub(super) struct CandidateVecLoop {
    pub(super) span: Span,
    pub(super) callees: Vec<String>,
    pub(super) is_verified_bounded: bool,
}

pub(super) struct CandidateParLoop {
    pub(super) span: Span,
    pub(super) info: ParallelLoopInfo,
    pub(super) callees: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum CaptureEntity {
    SelfPtr,
    Param(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum AliasEntity {
    SelfPtr(String),
    MutParam(String, usize),
}

pub(super) struct LocalFnAnalysis {
    pub(super) key: String,
    pub(super) owner: Option<String>,
    pub(super) fn_name: String,
    pub(super) is_main: bool,
    pub(super) is_total: bool,
    pub(super) is_verified: bool,
    pub(super) is_no_alloc: bool,
    pub(super) local_purity: Purity,
    pub(super) local_nofree: bool,
    pub(super) local_nosync: bool,
    pub(super) copy_mono_local: Option<(Purity, bool, bool, bool, HashSet<String>, bool)>,
    pub(super) uses_self: bool,
    pub(super) static_method_calls: HashSet<String>,
    pub(super) callees: HashSet<String>,
    pub(super) stmt_count: usize,
    pub(super) has_loops: bool,
    pub(super) has_unbounded_loop: bool,
    pub(super) has_nested_loops: bool,
    pub(super) has_trusted: bool,
    pub(super) has_addr_of_or_raw_ptr: bool,
    pub(super) has_uses_param: bool,
    pub(super) has_trapping_or_contracts: bool,
    pub(super) tail_recursive: bool,
    pub(super) all_param_names: Vec<String>,
    pub(super) readonly_params: HashSet<String>,
    pub(super) borrow_readonly_deps: Vec<(String, String, String)>,
    pub(super) captured_params: HashSet<String>,
    pub(super) self_captured: bool,
    pub(super) capture_deps: Vec<(CaptureEntity, String, CaptureEntity)>,
    pub(super) mut_params: Vec<(usize, String)>,
    pub(super) mutated_params: HashSet<String>,
    pub(super) param_bounds: HashMap<String, IntRangeBound>,
    pub(super) ret_bound: Option<IntRangeBound>,
    pub(super) param_refinements: Vec<(String, Expr)>,
    pub(super) callee_ensures: Option<CalleeEnsuresFact>,
    pub(super) aliased_entities: Vec<AliasEntity>,
    pub(super) alias_edges: Vec<(AliasEntity, AliasEntity)>,
    pub(super) vectorizable_loops: Vec<CandidateVecLoop>,
    pub(super) parallel_loops: Vec<CandidateParLoop>,
    pub(super) non_wrapping_inc_spans: Vec<Span>,
}
