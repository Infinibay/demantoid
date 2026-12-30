use std::collections::{HashMap, HashSet};

use demantoid_ast::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    Int128,
    Int64,
    Int32,
    Int16,
    Int8,
    UInt128,
    UInt64,
    UInt32,
    UInt16,
    UInt8,
    Float64,
    Float32,
    Float16,
    BFloat16,
    Float8E4M3,
    Float8E5M2,
    Float4E2M1,
    Float4x2,
    GpuSlice(Box<Ty>),
    SimdVec(Box<Ty>, usize),
    BitOnesIter,
    Bool,
    Char,
    Unit,
    Never,
    String,
    Str,
    Bytes,
    Path,
    CStr,
    RawPtr,
    Region,
    Array(Box<Ty>),
    FixedArray(Box<Ty>, Option<usize>),
    Map(Box<Ty>, Box<Ty>),
    Pool(Box<Ty>),
    PoolCursor(Box<Ty>),
    Shared(Box<Ty>),
    Box(Box<Ty>),
    Handle(Box<Ty>),
    Option(Box<Ty>),
    Result(Box<Ty>, Box<Ty>),
    Task(Box<Ty>),
    Tuple(Vec<Ty>),
    Struct {
        name: String,
        is_view: bool,
    },
    Enum(String),
    Trait(String),
    AnyTrait(String),
    Refined {
        name: String,
        base: Box<Ty>,
    },
    Fn {
        params: Vec<Ty>,
        ret: Box<Ty>,
    },
    MockHandle {
        target_key: String,
        self_ty: Option<Box<Ty>>,
        param_tys: Vec<Ty>,
        ret_ty: Box<Ty>,
        is_expectation: bool,
    },
    TraitMockBuilder(String),
    Expectation(Box<Ty>),
    TypeParam(String),
    Unknown,
}

impl Ty {
    pub fn display_name(&self) -> String {
        match self {
            Ty::Int128 => "Int128".to_string(),
            Ty::Int64 => "Int64".to_string(),
            Ty::Int32 => "Int32".to_string(),
            Ty::Int16 => "Int16".to_string(),
            Ty::Int8 => "Int8".to_string(),
            Ty::UInt128 => "UInt128".to_string(),
            Ty::UInt64 => "UInt64".to_string(),
            Ty::UInt32 => "UInt32".to_string(),
            Ty::UInt16 => "UInt16".to_string(),
            Ty::UInt8 => "UInt8".to_string(),
            Ty::Float64 => "Float64".to_string(),
            Ty::Float32 => "Float32".to_string(),
            Ty::Float16 => "Float16".to_string(),
            Ty::BFloat16 => "BFloat16".to_string(),
            Ty::Float8E4M3 => "Float8E4M3".to_string(),
            Ty::Float8E5M2 => "Float8E5M2".to_string(),
            Ty::Float4E2M1 => "Float4E2M1".to_string(),
            Ty::Float4x2 => "Float4x2".to_string(),
            Ty::GpuSlice(inner) => format!("GpuSlice[{}]", inner.display_name()),
            Ty::SimdVec(inner, n) => format!("Vec[{}, {n}]", inner.display_name()),
            Ty::BitOnesIter => "BitOnesIter".to_string(),
            Ty::Bool => "Bool".to_string(),
            Ty::Char => "Char".to_string(),
            Ty::Unit => "Unit".to_string(),
            Ty::Never => "Never".to_string(),
            Ty::String => "String".to_string(),
            Ty::Str => "StrView".to_string(),
            Ty::Bytes => "Bytes".to_string(),
            Ty::Path => "Path".to_string(),
            Ty::CStr => "CStr".to_string(),
            Ty::RawPtr => "RawPtr".to_string(),
            Ty::Region => "Region".to_string(),
            Ty::Array(inner) => format!("Array[{}]", inner.display_name()),
            Ty::FixedArray(inner, Some(n)) => format!("FixedArray[{}, {n}]", inner.display_name()),
            Ty::FixedArray(inner, None) => format!("FixedArray[{}]", inner.display_name()),
            Ty::Map(k, v) => format!("Map[{}, {}]", k.display_name(), v.display_name()),
            Ty::Pool(inner) => format!("Pool[{}]", inner.display_name()),
            Ty::PoolCursor(inner) => format!("PoolCursor[{}]", inner.display_name()),
            Ty::Shared(inner) => format!("Shared[{}]", inner.display_name()),
            Ty::Box(inner) => format!("Box[{}]", inner.display_name()),
            Ty::Handle(inner) => format!("Handle[{}]", inner.display_name()),
            Ty::Option(inner) => format!("Option[{}]", inner.display_name()),
            Ty::Result(ok, err) => format!("Result[{}, {}]", ok.display_name(), err.display_name()),
            Ty::Task(t) => format!("Task[{}]", t.display_name()),
            Ty::Tuple(elems) => {
                let parts: Vec<String> = elems.iter().map(Ty::display_name).collect();
                format!("({})", parts.join(", "))
            }
            Ty::Struct { name, .. } | Ty::Enum(name) | Ty::Trait(name) | Ty::TypeParam(name) => {
                name.clone()
            }
            Ty::AnyTrait(name) => format!("any {name}"),
            Ty::Refined { name, .. } => name.clone(),
            Ty::Fn { params, ret } => {
                let parts: Vec<String> = params.iter().map(Ty::display_name).collect();
                format!("Fn({}) -> {}", parts.join(", "), ret.display_name())
            }
            Ty::Unknown => "_".to_string(),
            other => format!("{other:?}"),
        }
    }

    pub fn is_view(&self) -> bool {
        match self {
            Ty::Str | Ty::Bytes | Ty::GpuSlice(_) | Ty::PoolCursor(_) => true,
            Ty::Struct { is_view, .. } => *is_view,
            Ty::Option(inner) => inner.is_view(),
            Ty::Result(ok, err) => ok.is_view() || err.is_view(),
            Ty::Task(t) => t.is_view(),
            Ty::Tuple(elems) => elems.iter().any(|t| t.is_view()),
            Ty::Refined { base, .. } => base.is_view(),
            _ => false,
        }
    }

    pub fn contains_view(&self) -> bool {
        match self {
            Ty::Str | Ty::Bytes | Ty::GpuSlice(_) | Ty::PoolCursor(_) => true,
            Ty::Struct { is_view, .. } => *is_view,
            Ty::Array(inner)
            | Ty::FixedArray(inner, _)
            | Ty::Pool(inner)
            | Ty::Shared(inner)
            | Ty::Box(inner)
            | Ty::Option(inner) => inner.contains_view(),
            Ty::Map(k, v) => k.contains_view() || v.contains_view(),
            Ty::Result(ok, err) => ok.contains_view() || err.contains_view(),
            Ty::Task(t) => t.contains_view(),
            Ty::Tuple(elems) => elems.iter().any(|t| t.contains_view()),
            Ty::Refined { base, .. } => base.contains_view(),
            _ => false,
        }
    }

    pub fn is_copy(&self) -> bool {
        match self {
            Ty::Int128
            | Ty::Int64
            | Ty::Int32
            | Ty::Int16
            | Ty::Int8
            | Ty::UInt128
            | Ty::UInt64
            | Ty::UInt32
            | Ty::UInt16
            | Ty::UInt8
            | Ty::Float64
            | Ty::Float32
            | Ty::Float16
            | Ty::BFloat16
            | Ty::Float8E4M3
            | Ty::Float8E5M2
            | Ty::Float4E2M1
            | Ty::Float4x2
            | Ty::GpuSlice(_)
            | Ty::SimdVec(_, _)
            | Ty::BitOnesIter
            | Ty::Bool
            | Ty::Char
            | Ty::Unit
            | Ty::Never
            | Ty::Str
            | Ty::Bytes
            | Ty::CStr
            | Ty::RawPtr
            | Ty::Handle(_)
            | Ty::PoolCursor(_)
            | Ty::Enum(_)
            | Ty::Fn { .. } => true,
            Ty::Refined { base, .. } => base.is_copy(),
            Ty::Option(inner) => inner.is_copy(),
            Ty::Tuple(elems) => elems.iter().all(|t| t.is_copy()),
            _ => false,
        }
    }

    pub fn base_ty(&self) -> &Ty {
        match self {
            Ty::Refined { base, .. } => base.base_ty(),
            other => other,
        }
    }

    pub fn is_int(&self) -> bool {
        matches!(
            self.base_ty(),
            Ty::Int128
                | Ty::Int64
                | Ty::Int32
                | Ty::Int16
                | Ty::Int8
                | Ty::UInt128
                | Ty::UInt64
                | Ty::UInt32
                | Ty::UInt16
                | Ty::UInt8
        )
    }

    pub fn is_float(&self) -> bool {
        matches!(
            self.base_ty(),
            Ty::Float64
                | Ty::Float32
                | Ty::Float16
                | Ty::BFloat16
                | Ty::Float8E4M3
                | Ty::Float8E5M2
                | Ty::Float4E2M1
        )
    }

    pub fn is_str_like(&self) -> bool {
        matches!(self.base_ty(), Ty::String | Ty::Str | Ty::Bytes)
    }

    pub fn is_unresolved(&self) -> bool {
        matches!(self.base_ty(), Ty::Unknown | Ty::TypeParam(_))
    }

    pub fn is_numeric(&self) -> bool {
        matches!(
            self.base_ty(),
            Ty::Int128
                | Ty::Int64
                | Ty::Int32
                | Ty::Int16
                | Ty::Int8
                | Ty::UInt128
                | Ty::UInt64
                | Ty::UInt32
                | Ty::UInt16
                | Ty::UInt8
                | Ty::Float64
                | Ty::Float32
                | Ty::Float16
                | Ty::BFloat16
                | Ty::Float8E4M3
                | Ty::Float8E5M2
                | Ty::Float4E2M1
                | Ty::SimdVec(_, _)
        )
    }

    pub fn can_coerce_to(&self, target: &Ty) -> bool {
        if self == target
            || matches!(self, Ty::Unknown | Ty::Never)
            || matches!(target, Ty::Unknown)
        {
            return true;
        }
        if matches!(target, Ty::TypeParam(_) | Ty::Trait(_) | Ty::AnyTrait(_)) {
            return true;
        }
        if matches!(self, Ty::TypeParam(_)) {
            return true;
        }
        // Refined type coerces to/from its base type (refinement predicates are checked
        // by `demantoid-verify` or via the auto-generated `Type.try_new` constructor).
        if let Ty::Refined { base, .. } = self {
            if base.can_coerce_to(target) {
                return true;
            }
        }
        if let Ty::Refined { base, .. } = target {
            if self.can_coerce_to(base) {
                return true;
            }
        }
        // Automatic String -> StrView coercion (ergonomics!)
        if matches!(self, Ty::String) && matches!(target, Ty::Str) {
            return true;
        }
        // C FFI pointer coercions: CStr <-> RawPtr, Bytes -> RawPtr
        if matches!(self, Ty::CStr | Ty::RawPtr) && matches!(target, Ty::CStr | Ty::RawPtr) {
            return true;
        }
        if matches!(self, Ty::Bytes) && matches!(target, Ty::RawPtr) {
            return true;
        }
        // First-class function pointer -> C FFI RawPtr callback coercion
        if matches!(self, Ty::Fn { .. }) && matches!(target, Ty::RawPtr) {
            return true;
        }
        // Numeric compatibility: forbid silent Float <-> Int coercions between typed values;
        // unsuffixed integer/float literals are resolved bidirectionally in `check_expr_with_expected`.
        if (self.is_int() && target.is_int()) || (self.is_float() && target.is_float()) {
            return true;
        }
        // T coerces to T?
        if let Ty::Option(inner) = target {
            if self.can_coerce_to(inner) {
                return true;
            }
        }
        // Auto-box `T -> Box[T]` (ergonomics for `indirect` fields/variants)
        if let Ty::Box(inner) = target {
            if !matches!(self, Ty::Box(_)) && self.can_coerce_to(inner) {
                return true;
            }
        }
        // Auto-deref `Box[T] -> T` when passing or reading a boxed value
        if let Ty::Box(inner) = self {
            if !matches!(target, Ty::Box(_)) && inner.can_coerce_to(target) {
                return true;
            }
        }
        match (self, target) {
            (Ty::Array(a), Ty::Array(b)) => a.can_coerce_to(b),
            (Ty::GpuSlice(a), Ty::GpuSlice(b)) => a.can_coerce_to(b),
            (Ty::Array(a), Ty::GpuSlice(b)) => a.can_coerce_to(b),
            (Ty::FixedArray(a, n1), Ty::FixedArray(b, n2)) => {
                a.can_coerce_to(b) && (n1.is_none() || n2.is_none() || n1 == n2)
            }
            (Ty::Map(k1, v1), Ty::Map(k2, v2)) => k1.can_coerce_to(k2) && v1.can_coerce_to(v2),
            (Ty::Map(_, _), Ty::Struct { name, .. }) if name == "Map" => true,
            (Ty::Struct { name, .. }, Ty::Map(_, _)) if name == "Map" => true,
            (Ty::Pool(a), Ty::Pool(b)) => a.can_coerce_to(b),
            (Ty::PoolCursor(a), Ty::PoolCursor(b)) => a.can_coerce_to(b),
            (Ty::Shared(a), Ty::Shared(b)) => a.can_coerce_to(b),
            (Ty::Box(a), Ty::Box(b)) => a.can_coerce_to(b),
            (Ty::Handle(a), Ty::Handle(b)) => a.can_coerce_to(b),
            (Ty::Option(a), Ty::Option(b)) => a.can_coerce_to(b),
            (Ty::Result(ok1, e1), Ty::Result(ok2, e2)) => {
                ok1.can_coerce_to(ok2) && e1.can_coerce_to(e2)
            }
            (Ty::Task(a), Ty::Task(b)) => a.can_coerce_to(b),
            (Ty::Tuple(a), Ty::Tuple(b)) if a.len() == b.len() => {
                a.iter().zip(b.iter()).all(|(x, y)| x.can_coerce_to(y))
            }
            (
                Ty::Fn {
                    params: p1,
                    ret: r1,
                },
                Ty::Fn {
                    params: p2,
                    ret: r2,
                },
            ) if p1.len() == p2.len() => {
                p1.iter()
                    .zip(p2.iter())
                    .all(|(a, b)| a.can_coerce_to(b) || b.can_coerce_to(a))
                    && r1.can_coerce_to(r2)
            }
            _ => false,
        }
    }

    pub fn subst(&self, map: &HashMap<String, Ty>) -> Ty {
        match self {
            Ty::TypeParam(n) => map.get(n).cloned().unwrap_or_else(|| Ty::TypeParam(n.clone())),
            Ty::Array(inner) => Ty::Array(Box::new(inner.subst(map))),
            Ty::GpuSlice(inner) => Ty::GpuSlice(Box::new(inner.subst(map))),
            Ty::FixedArray(inner, len) => Ty::FixedArray(Box::new(inner.subst(map)), *len),
            Ty::Map(k, v) => Ty::Map(Box::new(k.subst(map)), Box::new(v.subst(map))),
            Ty::Pool(inner) => Ty::Pool(Box::new(inner.subst(map))),
            Ty::PoolCursor(inner) => Ty::PoolCursor(Box::new(inner.subst(map))),
            Ty::Shared(inner) => Ty::Shared(Box::new(inner.subst(map))),
            Ty::Box(inner) => Ty::Box(Box::new(inner.subst(map))),
            Ty::Handle(inner) => Ty::Handle(Box::new(inner.subst(map))),
            Ty::Option(inner) => Ty::Option(Box::new(inner.subst(map))),
            Ty::Result(ok, err) => Ty::Result(Box::new(ok.subst(map)), Box::new(err.subst(map))),
            Ty::Task(t) => Ty::Task(Box::new(t.subst(map))),
            Ty::Tuple(elems) => Ty::Tuple(elems.iter().map(|t| t.subst(map)).collect()),
            Ty::Refined { name, base } => Ty::Refined {
                name: name.clone(),
                base: Box::new(base.subst(map)),
            },
            Ty::Fn { params, ret } => Ty::Fn {
                params: params.iter().map(|t| t.subst(map)).collect(),
                ret: Box::new(ret.subst(map)),
            },
            other => other.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct StructInfo {
    pub name: String,
    pub is_view: bool,
    pub is_linear: bool,
    pub is_packed: bool,
    pub fields: Vec<(String, Ty, Span)>,
    pub field_map: HashMap<String, Ty>,
}

#[derive(Debug, Clone)]
pub struct TraitInfo {
    pub name: String,
    pub generics: Vec<String>,
    pub required_methods: Vec<String>,
    pub all_methods: HashSet<String>,
    pub default_methods: Vec<FnDecl>,
    pub method_decls: Vec<FnDecl>,
    pub method_sigs: HashMap<String, FnSig>,
}

#[derive(Debug, Clone)]
pub struct FnSig {
    pub name: String,
    pub params: Vec<(ParamMode, String, Ty)>,
    pub param_defaults: Vec<Option<Expr>>,
    pub ffi_param_ownership: Vec<Option<FfiParamOwnership>>,
    pub ret: Ty,
    pub is_verified: bool,
    pub is_total: bool,
    pub is_view: bool,
    pub is_async: bool,
    pub is_trusted: bool,
    pub requires_caller_trusted: bool,
    pub is_extern: bool,
    pub is_safe_extern: bool,
    pub extern_sandbox: ExternSandbox,
    pub is_delegate_stub: bool,
}

impl FnSig {
    /// Returns the effective return type of a call to this function/method:
    /// wraps `self.ret` in `Ty::Task(...)` for `async def` functions and methods.
    pub fn effective_ret(&self) -> Ty {
        if self.is_async {
            Ty::Task(Box::new(self.ret.clone()))
        } else {
            self.ret.clone()
        }
    }
}

#[derive(Debug, Clone)]
pub struct CheckedProgram {
    pub program: Program,
    pub imported_programs: Vec<Program>,
    pub imported_paths: Vec<Option<std::path::PathBuf>>,
    pub imported_is_stdlib: Vec<bool>,
    /// Per-program import alias tables (`0..imported_programs.len()` for imported programs,
    /// `imported_programs.len()` for the root program), mapping each file's local import
    /// aliases to canonical module names without cross-package alias collisions.
    pub imported_local_aliases: Vec<HashMap<String, String>>,
    pub import_aliases: HashMap<String, String>, // alias -> target module name
    pub module_pub_fns: HashMap<(String, String), FnSig>, // (module_name, fn_name) -> pub sig
    pub structs: HashMap<String, StructInfo>,
    pub enums: HashMap<String, Vec<String>>,
    pub traits: HashMap<String, TraitInfo>,
    pub trait_impls: HashMap<String, HashSet<String>>, // type_name -> implemented traits
    pub methods: HashMap<(String, String), FnSig>,     // (type_name, method_name) -> sig
    pub functions: HashMap<String, FnSig>,
    pub type_aliases: HashMap<String, Ty>,
    pub no_alloc: bool,
    pub freestanding: bool,
    pub has_alloc_hooks: bool,
    pub is_test: bool,
    pub cfg: CfgContext,
    pub factories: HashMap<String, FactoryDecl>,
    pub mocked_targets: HashSet<String>,
    pub instance_mocked_structs: HashSet<String>,
    pub mocked_traits: HashSet<String>,
    pub local_user_fns: HashSet<String>,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    Param,
    LocalOwned,
    StaticLit,
}

#[derive(Debug, Clone)]
pub(crate) struct VarInfo {
    pub(crate) ty: Ty,
    pub(crate) original_option_ty: Option<Ty>,
    pub(crate) origin: Origin,
    pub(crate) moved: bool,
    pub(crate) moved_span: Option<Span>,
    pub(crate) is_immutable_param: bool,
    pub(crate) cursor_pool_root: Option<String>,
    pub(crate) invalidated_span: Option<Span>,
    pub(crate) linear_obligation: bool,
    pub(crate) def_span: Option<Span>,
}

impl VarInfo {
    pub(crate) fn new(ty: Ty, origin: Origin) -> Self {
        Self {
            ty,
            original_option_ty: None,
            origin,
            moved: false,
            moved_span: None,
            is_immutable_param: false,
            cursor_pool_root: None,
            invalidated_span: None,
            linear_obligation: false,
            def_span: None,
        }
    }

    pub(crate) fn new_param(ty: Ty, is_immutable: bool) -> Self {
        Self {
            ty,
            original_option_ty: None,
            origin: Origin::Param,
            moved: false,
            moved_span: None,
            is_immutable_param: is_immutable,
            cursor_pool_root: None,
            invalidated_span: None,
            linear_obligation: false,
            def_span: None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct FnCtx {
    pub(crate) self_struct: Option<String>,
    pub(crate) ret_ty: Ty,
    pub(crate) uses_clause: Option<HashMap<String, bool>>,
    pub(crate) in_loop: bool,
    pub(crate) in_trusted: bool,
    pub(crate) in_locked_block: Option<Span>,
}
