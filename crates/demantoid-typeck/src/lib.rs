pub mod testing;
pub use testing::{factory_seq_hash, mock_target_hash};

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use demantoid_ast::*;
use demantoid_parser::parse_str;

pub use demantoid_ast::{CfgContext, CfgPredicate, TargetOs};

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
    Handle(Box<Ty>),
    Option(Box<Ty>),
    Result(Box<Ty>, Box<Ty>),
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
    pub fn is_view(&self) -> bool {
        match self {
            Ty::Str | Ty::Bytes | Ty::GpuSlice(_) => true,
            Ty::Struct { is_view, .. } => *is_view,
            Ty::Option(inner) => inner.is_view(),
            Ty::Result(ok, err) => ok.is_view() || err.is_view(),
            Ty::Tuple(elems) => elems.iter().any(|t| t.is_view()),
            Ty::Refined { base, .. } => base.is_view(),
            _ => false,
        }
    }

    pub fn contains_view(&self) -> bool {
        match self {
            Ty::Str | Ty::Bytes | Ty::GpuSlice(_) => true,
            Ty::Struct { is_view, .. } => *is_view,
            Ty::Array(inner)
            | Ty::FixedArray(inner, _)
            | Ty::Pool(inner)
            | Ty::Option(inner) => inner.contains_view(),
            Ty::Map(k, v) => k.contains_view() || v.contains_view(),
            Ty::Result(ok, err) => ok.contains_view() || err.contains_view(),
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
            | Ty::Str
            | Ty::Bytes
            | Ty::CStr
            | Ty::RawPtr
            | Ty::Handle(_)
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
        if self == target || matches!(self, Ty::Unknown) || matches!(target, Ty::Unknown) {
            return true;
        }
        if matches!(target, Ty::TypeParam(_) | Ty::Trait(_) | Ty::AnyTrait(_)) {
            return true;
        }
        if matches!(self, Ty::TypeParam(_)) {
            return true;
        }
        // Refined type coerces to its base type
        if let Ty::Refined { base, .. } = self {
            if base.can_coerce_to(target) {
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
        // Automatic Int64 literal / Size compatibility
        if self.is_numeric() && target.is_numeric() {
            return true;
        }
        // T coerces to T?
        if let Ty::Option(inner) = target {
            if self.can_coerce_to(inner) {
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
            (Ty::Handle(a), Ty::Handle(b)) => a.can_coerce_to(b),
            (Ty::Option(a), Ty::Option(b)) => a.can_coerce_to(b),
            (Ty::Result(ok1, e1), Ty::Result(ok2, e2)) => {
                ok1.can_coerce_to(ok2) && e1.can_coerce_to(e2)
            }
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
            Ty::Handle(inner) => Ty::Handle(Box::new(inner.subst(map))),
            Ty::Option(inner) => Ty::Option(Box::new(inner.subst(map))),
            Ty::Result(ok, err) => Ty::Result(Box::new(ok.subst(map)), Box::new(err.subst(map))),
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
    pub ret: Ty,
    pub is_verified: bool,
    pub is_total: bool,
    pub is_view: bool,
    pub is_trusted: bool,
    pub is_delegate_stub: bool,
}

#[derive(Debug, Clone)]
pub struct CheckedProgram {
    pub program: Program,
    pub imported_programs: Vec<Program>,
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
    pub is_test: bool,
    pub factories: HashMap<String, FactoryDecl>,
    pub mocked_targets: HashSet<String>,
    pub instance_mocked_structs: HashSet<String>,
    pub mocked_traits: HashSet<String>,
    pub local_user_fns: HashSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Param,
    LocalOwned,
    StaticLit,
}

#[derive(Debug, Clone)]
struct VarInfo {
    ty: Ty,
    original_option_ty: Option<Ty>,
    origin: Origin,
    moved: bool,
    moved_span: Option<Span>,
    is_immutable_param: bool,
}

impl VarInfo {
    fn new(ty: Ty, origin: Origin) -> Self {
        Self {
            ty,
            original_option_ty: None,
            origin,
            moved: false,
            moved_span: None,
            is_immutable_param: false,
        }
    }

    fn new_param(ty: Ty, is_immutable: bool) -> Self {
        Self {
            ty,
            original_option_ty: None,
            origin: Origin::Param,
            moved: false,
            moved_span: None,
            is_immutable_param: is_immutable,
        }
    }
}

pub fn load_and_check(
    source_path: &Path,
    std_root: Option<&Path>,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    load_and_check_with_cfg(source_path, std_root, &CfgContext::host())
}

pub fn load_and_check_with_cfg(
    source_path: &Path,
    std_root: Option<&Path>,
    cfg: &CfgContext,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    let src = std::fs::read_to_string(source_path).map_err(|e| {
        vec![Diagnostic::new(
            format!("failed to read `{}`: {e}", source_path.display()),
            Span::default(),
        )]
    })?;
    let mut program = parse_str(&src)?;
    filter_cfg(&mut program, cfg);

    let mut imported_programs = Vec::new();
    let mut imported_paths = Vec::new();
    let mut import_aliases = HashMap::new();
    let mut visited = HashSet::new();
    let mut canon_to_module = HashMap::new();
    let base_dir = source_path.parent().unwrap_or_else(|| Path::new("."));
    // Seed `visited` with the root file so self-imports or cycles back to root do not
    // load and check the root program twice.
    if let Ok(root_canon) = source_path.canonicalize() {
        visited.insert(root_canon.clone());
        if let Some(ref m) = program.module {
            canon_to_module.insert(root_canon, m.clone());
        }
    }

    collect_imports(
        &program,
        base_dir,
        std_root,
        cfg,
        true,
        &mut visited,
        &mut canon_to_module,
        &mut imported_programs,
        &mut imported_paths,
        &mut import_aliases,
    )?;

    check_with_imports_paths_and_cfg(
        program,
        imported_programs,
        imported_paths,
        import_aliases,
        cfg,
    )
}

fn collect_all_directives<'a>(program: &'a Program) -> Vec<&'a Directive> {
    fn walk_items<'a>(items: &'a [Item], out: &mut Vec<&'a Directive>) {
        for item in items {
            if let ItemKind::Module(m) = &item.kind {
                for d in &m.directives {
                    out.push(d);
                }
                walk_items(&m.items, out);
            }
        }
    }
    let mut out: Vec<&'a Directive> = program.directives.iter().collect();
    walk_items(&program.items, &mut out);
    out
}

#[allow(clippy::too_many_arguments)]
fn collect_imports(
    program: &Program,
    base_dir: &Path,
    std_root: Option<&Path>,
    cfg: &CfgContext,
    is_root: bool,
    visited: &mut HashSet<PathBuf>,
    canon_to_module: &mut HashMap<PathBuf, String>,
    out: &mut Vec<Program>,
    out_paths: &mut Vec<Option<PathBuf>>,
    aliases: &mut HashMap<String, String>,
) -> Result<(), Vec<Diagnostic>> {
    for dir in collect_all_directives(program) {
        if let Directive::Import {
            path, alias, span, ..
        } = dir
        {
            let file_path = resolve_import_path(path, base_dir, std_root).ok_or_else(|| {
                vec![Diagnostic::new(
                    format!("cannot resolve import `{}`", path.join(".")),
                    *span,
                )]
            })?;
            let canon = file_path.canonicalize().unwrap_or(file_path.clone());
            let default_alias = path.last().cloned().unwrap_or_default();
            let eff_alias = alias.clone().unwrap_or_else(|| default_alias.clone());
            if visited.insert(canon.clone()) {
                let src = std::fs::read_to_string(&file_path).map_err(|e| {
                    vec![Diagnostic::new(
                        format!("failed to read import `{}`: {e}", file_path.display()),
                        *span,
                    )]
                })?;
                let mut parsed = parse_str(&src).map_err(|ds| {
                    ds.into_iter()
                        .map(|d| d.with_file(&file_path))
                        .collect::<Vec<_>>()
                })?;
                filter_cfg(&mut parsed, cfg);
                let mod_name = parsed
                    .module
                    .clone()
                    .unwrap_or_else(|| default_alias.clone());
                canon_to_module.insert(canon, mod_name.clone());
                if is_root {
                    aliases.insert(eff_alias, mod_name.clone());
                } else {
                    aliases.entry(eff_alias).or_insert_with(|| mod_name.clone());
                }
                aliases.entry(default_alias).or_insert(mod_name.clone());
                aliases.entry(path.join(".")).or_insert(mod_name);
                let sub_dir = file_path.parent().unwrap_or(base_dir);
                collect_imports(
                    &parsed,
                    sub_dir,
                    std_root,
                    cfg,
                    false,
                    visited,
                    canon_to_module,
                    out,
                    out_paths,
                    aliases,
                )?;
                out.push(parsed);
                out_paths.push(Some(file_path));
            } else if let Some(mod_name) = canon_to_module.get(&canon).cloned() {
                if is_root {
                    aliases.insert(eff_alias, mod_name.clone());
                } else {
                    aliases.entry(eff_alias).or_insert_with(|| mod_name.clone());
                }
                aliases.entry(path.join(".")).or_insert(mod_name);
            } else if let Some(mod_name) = aliases.get(&default_alias).cloned() {
                if is_root {
                    aliases.insert(eff_alias, mod_name.clone());
                } else {
                    aliases.entry(eff_alias).or_insert_with(|| mod_name.clone());
                }
                aliases.entry(path.join(".")).or_insert(mod_name);
            }
        }
    }
    Ok(())
}

fn resolve_import_path(
    segments: &[String],
    base_dir: &Path,
    std_root: Option<&Path>,
) -> Option<PathBuf> {
    if segments.first().map(|s| s.as_str()) == Some("std") && segments.len() >= 2 {
        let mut p = std_root?.to_path_buf();
        for seg in &segments[1..] {
            p.push(seg);
        }
        p.set_extension("dm");
        if p.exists() {
            return Some(p);
        }
    }
    let mut rel = base_dir.to_path_buf();
    for seg in segments {
        rel.push(seg);
    }
    rel.set_extension("dm");
    if rel.exists() {
        return Some(rel);
    }
    None
}

pub fn check_str(src: &str) -> Result<CheckedProgram, Vec<Diagnostic>> {
    check_str_with_cfg(src, &CfgContext::host())
}

pub fn check_str_with_cfg(src: &str, cfg: &CfgContext) -> Result<CheckedProgram, Vec<Diagnostic>> {
    let program = parse_str(src)?;
    check_with_imports_and_cfg(program, Vec::new(), HashMap::new(), cfg)
}

pub fn check_with_imports(
    program: Program,
    imported_programs: Vec<Program>,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    check_with_imports_and_cfg(program, imported_programs, HashMap::new(), &CfgContext::host())
}

pub fn check_with_imports_and_aliases(
    program: Program,
    imported_programs: Vec<Program>,
    import_aliases: HashMap<String, String>,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    check_with_imports_and_cfg(program, imported_programs, import_aliases, &CfgContext::host())
}

pub fn check_with_imports_and_cfg(
    program: Program,
    imported_programs: Vec<Program>,
    import_aliases: HashMap<String, String>,
    cfg: &CfgContext,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    let imported_paths = vec![None; imported_programs.len()];
    check_with_imports_paths_and_cfg(
        program,
        imported_programs,
        imported_paths,
        import_aliases,
        cfg,
    )
}

fn check_with_imports_paths_and_cfg(
    mut program: Program,
    mut imported_programs: Vec<Program>,
    imported_paths: Vec<Option<PathBuf>>,
    import_aliases: HashMap<String, String>,
    cfg: &CfgContext,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    filter_cfg(&mut program, cfg);
    for imp in &mut imported_programs {
        filter_cfg(imp, cfg);
    }
    let checker = Checker::new(
        program,
        imported_programs,
        imported_paths,
        import_aliases,
        cfg.test,
    );
    checker.run()
}

const MAX_TYPECK_DEPTH: usize = 64;

pub(crate) struct Checker {
    pub(crate) program: Program,
    pub(crate) imported_programs: Vec<Program>,
    pub(crate) imported_paths: Vec<Option<PathBuf>>,
    pub(crate) import_aliases: HashMap<String, String>,
    pub(crate) module_pub_fns: HashMap<(String, String), FnSig>,
    pub(crate) module_pub_consts: HashMap<(String, String), Ty>,
    pub(crate) structs: HashMap<String, StructInfo>,
    pub(crate) enums: HashMap<String, Vec<String>>,
    pub(crate) enum_variants: HashMap<(String, String), Vec<Ty>>,
    pub(crate) traits: HashMap<String, TraitInfo>,
    pub(crate) trait_impls: HashMap<String, HashSet<String>>,
    pub(crate) trait_impl_args: HashMap<(String, String), Vec<Ty>>,
    pub(crate) methods: HashMap<(String, String), FnSig>,
    pub(crate) functions: HashMap<String, FnSig>,
    pub(crate) consts: HashMap<String, Ty>,
    pub(crate) extern_libs: HashSet<String>,
    pub(crate) fn_generics: HashMap<String, Vec<GenericParam>>,
    pub(crate) module_fn_generics: HashMap<(String, String), Vec<GenericParam>>,
    pub(crate) method_generics: HashMap<(String, String), Vec<GenericParam>>,
    pub(crate) type_aliases: HashMap<String, Ty>,
    pub(crate) active_type_params: HashSet<String>,
    pub(crate) no_alloc: bool,
    pub(crate) is_test: bool,
    pub(crate) factories: HashMap<String, FactoryDecl>,
    pub(crate) mocked_targets: HashSet<String>,
    pub(crate) instance_mocked_structs: HashSet<String>,
    pub(crate) mocked_traits: HashSet<String>,
    pub(crate) local_user_fns: HashSet<String>,
    pub(crate) depth: usize,
    pub(crate) depth_exceeded: bool,
    pub(crate) errors: Vec<Diagnostic>,
}

impl Checker {
    fn new(
        program: Program,
        imported_programs: Vec<Program>,
        imported_paths: Vec<Option<PathBuf>>,
        import_aliases: HashMap<String, String>,
        is_test: bool,
    ) -> Self {
        let no_alloc = program
            .directives
            .iter()
            .any(|d| matches!(d, Directive::NoAlloc { .. }));
        Self {
            program,
            imported_programs,
            imported_paths,
            import_aliases,
            module_pub_fns: HashMap::new(),
            module_pub_consts: HashMap::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            enum_variants: HashMap::new(),
            traits: HashMap::new(),
            trait_impls: HashMap::new(),
            trait_impl_args: HashMap::new(),
            methods: HashMap::new(),
            functions: HashMap::new(),
            consts: HashMap::new(),
            extern_libs: HashSet::new(),
            fn_generics: HashMap::new(),
            module_fn_generics: HashMap::new(),
            method_generics: HashMap::new(),
            type_aliases: HashMap::new(),
            active_type_params: HashSet::new(),
            no_alloc,
            is_test,
            factories: HashMap::new(),
            mocked_targets: HashSet::new(),
            instance_mocked_structs: HashSet::new(),
            mocked_traits: HashSet::new(),
            local_user_fns: HashSet::new(),
            depth: 0,
            depth_exceeded: false,
            errors: Vec::new(),
        }
    }

    fn run(mut self) -> Result<CheckedProgram, Vec<Diagnostic>> {
        // Pass 1: register type names, structs, enums, traits, aliases across imports + main
        let all_items: Vec<Item> = self
            .imported_programs
            .iter()
            .flat_map(|p| p.items.clone())
            .chain(self.program.items.clone())
            .collect();

        self.collect_type_names(&all_items);
        let imported_clones = self.imported_programs.clone();
        for p in &imported_clones {
            let mname = p.module.clone().unwrap_or_default();
            self.collect_definitions_in(&p.items, Some(&mname), true);
        }
        let main_mname = self.program.module.clone();
        let main_items_def = self.program.items.clone();
        for it in &main_items_def {
            if let ItemKind::Fn(f) = &it.kind {
                self.local_user_fns.insert(f.name.clone());
            }
        }
        self.collect_definitions_in(&main_items_def, main_mname.as_deref(), false);

        // Pass 1b: reject removed legacy string types (`Str`, `StringBuf`) with helpful diagnostics
        self.check_removed_string_types_in_items(&main_items_def);

        // Pass 2: check MVS Rule 1 (no view fields inside persistent structs)
        self.check_struct_view_rules(&all_items);

        // Pass 3: check traits, impls, `via`, `delegate`, and `factory` declarations
        self.check_impl_rules(&all_items);
        self.collect_factories_in(&all_items);
        self.check_all_factories();

        // Pass 4: check function bodies (MVS ownership, mut aliasing, view escape, `uses`, `no_alloc`)
        // Check imported modules first so type/ownership errors in imported modules are reported
        // when checking the importing module (tagged with the imported file path when known).
        let saved_no_alloc = self.no_alloc;
        let saved_functions = self.functions.clone();
        let saved_consts = self.consts.clone();
        let saved_fn_generics = self.fn_generics.clone();
        for (idx, imp) in imported_clones.iter().enumerate() {
            let imp_no_alloc = imp
                .directives
                .iter()
                .any(|d| matches!(d, Directive::NoAlloc { .. }));
            self.no_alloc = imp_no_alloc;
            self.functions = HashMap::new();
            self.consts = HashMap::new();
            self.fn_generics = HashMap::new();
            let mname = imp.module.clone();
            self.collect_definitions_in(&imp.items, mname.as_deref(), false);
            let err_start = self.errors.len();
            self.check_items_bodies(&imp.items, None);
            if let Some(Some(path)) = self.imported_paths.get(idx) {
                for d in &mut self.errors[err_start..] {
                    if d.file.is_none() {
                        d.file = Some(path.clone());
                    }
                }
            }
        }
        self.no_alloc = saved_no_alloc;
        self.functions = saved_functions;
        self.consts = saved_consts;
        self.fn_generics = saved_fn_generics;

        let main_items = self.program.items.clone();
        self.check_items_bodies(&main_items, None);

        if self.errors.is_empty() {
            Ok(CheckedProgram {
                program: self.program,
                imported_programs: self.imported_programs,
                import_aliases: self.import_aliases,
                module_pub_fns: self.module_pub_fns,
                structs: self.structs,
                enums: self.enums,
                traits: self.traits,
                trait_impls: self.trait_impls,
                methods: self.methods,
                functions: self.functions,
                type_aliases: self.type_aliases,
                no_alloc: self.no_alloc,
                is_test: self.is_test,
                factories: self.factories,
                mocked_targets: self.mocked_targets,
                instance_mocked_structs: self.instance_mocked_structs,
                mocked_traits: self.mocked_traits,
                local_user_fns: self.local_user_fns,
            })
        } else {
            Err(self.errors)
        }
    }

    fn collect_type_names(&mut self, items: &[Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => self.collect_type_names(&m.items),
                ItemKind::Struct(st) => {
                    self.structs.insert(
                        st.name.clone(),
                        StructInfo {
                            name: st.name.clone(),
                            is_view: st.is_view,
                            fields: Vec::new(),
                            field_map: HashMap::new(),
                        },
                    );
                }
                ItemKind::Enum(en) => {
                    let variants = en.variants.iter().map(|v| v.name.clone()).collect();
                    self.enums.insert(en.name.clone(), variants);
                }
                ItemKind::Trait(tr) => {
                    let generics: Vec<String> = tr
                        .generics
                        .iter()
                        .filter_map(|g| match g {
                            GenericParam::Type { name, .. } => Some(name.clone()),
                            GenericParam::Const { .. } => None,
                        })
                        .collect();
                    let mut req = Vec::new();
                    let mut all = HashSet::new();
                    let mut default_methods = Vec::new();
                    for m in &tr.methods {
                        all.insert(m.name.clone());
                        if m.body.is_none() {
                            req.push(m.name.clone());
                        } else {
                            default_methods.push(m.clone());
                        }
                    }
                    self.traits.insert(
                        tr.name.clone(),
                        TraitInfo {
                            name: tr.name.clone(),
                            generics,
                            required_methods: req,
                            all_methods: all,
                            default_methods,
                            method_decls: tr.methods.clone(),
                            method_sigs: HashMap::new(),
                        },
                    );
                }
                _ => {}
            }
        }
    }

    fn collect_definitions_in(&mut self, items: &[Item], mod_name: Option<&str>, is_imported: bool) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => {
                    let next_mod = Some(m.name.as_str());
                    self.collect_definitions_in(&m.items, next_mod, is_imported);
                }
                ItemKind::TypeAlias(ta) => {
                    let base = self.resolve_type(&ta.target);
                    let ty = if ta.refinement.is_some() {
                        Ty::Refined {
                            name: ta.name.clone(),
                            base: Box::new(base),
                        }
                    } else {
                        base
                    };
                    self.type_aliases.insert(ta.name.clone(), ty);
                }
                ItemKind::Struct(st) => {
                    let prev_tp = self.push_generic_params(&st.generics);
                    let mut fields = Vec::new();
                    let mut field_map = HashMap::new();
                    for f in &st.fields {
                        let ty = self.resolve_type(&f.ty);
                        fields.push((f.name.clone(), ty.clone(), f.span));
                        field_map.insert(f.name.clone(), ty);
                    }
                    self.active_type_params = prev_tp;
                    self.structs.insert(
                        st.name.clone(),
                        StructInfo {
                            name: st.name.clone(),
                            is_view: st.is_view,
                            fields,
                            field_map,
                        },
                    );
                }
                ItemKind::Enum(en) => {
                    let prev_tp = self.push_generic_params(&en.generics);
                    for v in &en.variants {
                        let ftys: Vec<Ty> = v.fields.iter().map(|t| self.resolve_type(t)).collect();
                        self.enum_variants
                            .insert((en.name.clone(), v.name.clone()), ftys);
                    }
                    self.active_type_params = prev_tp;
                }
                ItemKind::Const(c) => {
                    let ty = self.resolve_type(&c.ty);
                    if let Some(m) = mod_name {
                        if !is_imported || c.is_pub {
                            self.module_pub_consts
                                .insert((m.to_string(), c.name.clone()), ty.clone());
                        }
                    }
                    if !is_imported || c.is_pub {
                        self.consts.insert(c.name.clone(), ty);
                    }
                }
                ItemKind::Fn(f) => {
                    let prev_tp = self.push_generic_params(&f.generics);
                    let sig = self.fn_to_sig(f);
                    self.active_type_params = prev_tp;
                    if let Some(m) = mod_name {
                        if !is_imported || f.modifiers.is_pub {
                            self.module_pub_fns
                                .insert((m.to_string(), f.name.clone()), sig.clone());
                            if !f.generics.is_empty() {
                                self.module_fn_generics
                                    .insert((m.to_string(), f.name.clone()), f.generics.clone());
                            }
                        }
                    }
                    if !is_imported || f.modifiers.is_pub {
                        self.functions.insert(f.name.clone(), sig);
                        if !f.generics.is_empty() {
                            self.fn_generics.insert(f.name.clone(), f.generics.clone());
                        }
                    }
                }
                ItemKind::Impl(im) => {
                    let prev_tp = self.push_generic_params(&im.generics);
                    self.active_type_params.insert("Self".to_string());
                    let target_name = Self::canonical_builtin_type_name(&self.type_name(&im.target_ty));
                    let target_ty = self.resolve_type(&im.target_ty);
                    let mut self_subst = HashMap::new();
                    self_subst.insert("Self".to_string(), target_ty.clone());

                    let trait_info_and_args = if let Some(tr_ty) = &im.trait_ty {
                        let tr_name = self.type_name(tr_ty);
                        self.trait_impls
                            .entry(target_name.clone())
                            .or_default()
                            .insert(tr_name.clone());
                        let tr_args: Vec<Ty> = match &tr_ty.kind {
                            TypeKind::Named { args, .. } => args
                                .iter()
                                .filter_map(|a| match a {
                                    TypeArg::Type(t) => Some(self.resolve_type(t)),
                                    TypeArg::ConstExpr(_) => None,
                                })
                                .collect(),
                            _ => Vec::new(),
                        };
                        self.trait_impl_args
                            .insert((target_name.clone(), tr_name.clone()), tr_args.clone());
                        Some((tr_name, tr_args))
                    } else {
                        None
                    };

                    for m in &im.methods {
                        let m_prev = self.push_generic_params(&m.generics);
                        let mut sig = self.fn_to_sig(m);
                        self.active_type_params = m_prev;
                        for (_, _, pty) in &mut sig.params {
                            *pty = pty.subst(&self_subst);
                        }
                        sig.ret = sig.ret.subst(&self_subst);
                        self.methods
                            .insert((target_name.clone(), m.name.clone()), sig);
                        if !m.generics.is_empty() {
                            self.method_generics
                                .insert((target_name.clone(), m.name.clone()), m.generics.clone());
                        }
                    }

                    // Inherit non-overridden default methods from implemented trait
                    if im.via.is_none() {
                        if let Some((tr_name, tr_args)) = trait_info_and_args {
                            if let Some(tr_info) = self.traits.get(&tr_name).cloned() {
                                let mut subst_map = HashMap::new();
                                subst_map.insert("Self".to_string(), target_ty.clone());
                                for (gname, arg_ty) in tr_info.generics.iter().zip(tr_args.iter()) {
                                    subst_map.insert(gname.clone(), arg_ty.clone());
                                }
                                for dm in &tr_info.default_methods {
                                    if !self
                                        .methods
                                        .contains_key(&(target_name.clone(), dm.name.clone()))
                                    {
                                        let dm_prev = self.active_type_params.clone();
                                        for g in &tr_info.generics {
                                            self.active_type_params.insert(g.clone());
                                        }
                                        self.active_type_params.insert("Self".to_string());
                                        let _ = self.push_generic_params(&dm.generics);
                                        let mut sig = self.fn_to_sig(dm);
                                        self.active_type_params = dm_prev;
                                        for (_, _, pty) in &mut sig.params {
                                            *pty = pty.subst(&subst_map);
                                        }
                                        sig.ret = sig.ret.subst(&subst_map);
                                        self.methods
                                            .insert((target_name.clone(), dm.name.clone()), sig);
                                    }
                                }
                            }
                        }
                    }

                    self.active_type_params = prev_tp;
                    for d in &im.delegates {
                        for mname in &d.methods {
                            self.methods.insert(
                                (target_name.clone(), mname.clone()),
                                FnSig {
                                    name: mname.clone(),
                                    params: Vec::new(),
                                    param_defaults: Vec::new(),
                                    ret: Ty::Unknown,
                                    is_verified: false,
                                    is_total: false,
                                    is_view: false,
                                    is_trusted: false,
                                    is_delegate_stub: true,
                                },
                            );
                        }
                    }
                }
                ItemKind::Extend(ex) => {
                    let target_name = Self::canonical_builtin_type_name(&self.type_name(&ex.target_ty));
                    for m in &ex.methods {
                        let sig = self.fn_to_sig(m);
                        self.methods
                            .insert((target_name.clone(), m.name.clone()), sig);
                    }
                }
                ItemKind::Trait(tr) => {
                    let prev_tp = self.push_generic_params(&tr.generics);
                    let mut sigs = HashMap::new();
                    for m in &tr.methods {
                        sigs.insert(m.name.clone(), self.fn_to_sig(m));
                    }
                    self.active_type_params = prev_tp;
                    if let Some(tinfo) = self.traits.get_mut(&tr.name) {
                        tinfo.method_sigs = sigs;
                    }
                }
                ItemKind::ExternSpec(es) => {
                    self.extern_libs.insert(es.lib_name.clone());
                    for m in &es.methods {
                        let sig = self.fn_to_sig(m);
                        self.methods
                            .insert((es.lib_name.clone(), m.name.clone()), sig);
                    }
                }
                _ => {}
            }
        }
    }

    fn push_generic_params(&mut self, generics: &[GenericParam]) -> HashSet<String> {
        let prev = self.active_type_params.clone();
        for g in generics {
            if let GenericParam::Type { name, .. } = g {
                self.active_type_params.insert(name.clone());
            }
        }
        prev
    }

    fn fn_to_sig(&self, f: &FnDecl) -> FnSig {
        let mut params = Vec::new();
        let mut param_defaults = Vec::new();
        for p in &f.params {
            if let Param::Regular {
                mode,
                name,
                ty,
                default,
                ..
            } = p
            {
                params.push((*mode, name.clone(), self.resolve_type(ty)));
                param_defaults.push(default.clone());
            }
        }
        let ret = f
            .ret
            .as_ref()
            .map(|r| self.resolve_type(&r.ty))
            .unwrap_or(Ty::Unit);
        FnSig {
            name: f.name.clone(),
            params,
            param_defaults,
            ret,
            is_verified: f.modifiers.is_verified,
            is_total: f.modifiers.is_total,
            is_view: f.modifiers.is_view,
            is_trusted: f.modifiers.trusted_reason.is_some(),
            is_delegate_stub: false,
        }
    }

    fn canonical_builtin_type_name(name: &str) -> String {
        match name {
            "StrView" => "Str".to_string(),
            other => other.to_string(),
        }
    }

    fn type_name(&self, ty: &TypeExpr) -> String {
        match &ty.kind {
            TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
            TypeKind::Any(inner) | TypeKind::Mut(inner) | TypeKind::Optional(inner) => {
                self.type_name(inner)
            }
            _ => String::new(),
        }
    }

    pub fn resolve_type(&self, ty: &TypeExpr) -> Ty {
        match &ty.kind {
            TypeKind::Named { path, args } => {
                let name = path.last().map(|s| s.as_str()).unwrap_or("");
                match name {
                    "Int128" => Ty::Int128,
                    "I128" if !self.structs.contains_key("I128") => Ty::Int128,
                    "Int" | "Int64" | "I64" => Ty::Int64,
                    "Int32" | "I32" => Ty::Int32,
                    "Int16" | "I16" => Ty::Int16,
                    "Int8" | "I8" => Ty::Int8,
                    "UInt128" => Ty::UInt128,
                    "U128" if !self.structs.contains_key("U128") => Ty::UInt128,
                    "UInt" | "UInt64" | "U64" | "Size" | "USize" => Ty::UInt64,
                    "UInt32" | "U32" => Ty::UInt32,
                    "UInt16" | "U16" => Ty::UInt16,
                    "UInt8" | "U8" | "Byte" => Ty::UInt8,
                    "Float" | "Float64" | "F64" => Ty::Float64,
                    "Float32" | "F32" => Ty::Float32,
                    "Float16" | "F16" => Ty::Float16,
                    "BFloat16" | "BF16" => Ty::BFloat16,
                    "Float8E4M3" | "F8E4M3" | "FP8" => Ty::Float8E4M3,
                    "Float8E5M2" | "F8E5M2" => Ty::Float8E5M2,
                    "Float4E2M1" | "F4E2M1" | "FP4" => Ty::Float4E2M1,
                    "Float4x2" | "FP4x2" => Ty::Float4x2,
                    "GpuSlice" | "DeviceSlice" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Float32);
                        Ty::GpuSlice(Box::new(inner))
                    }
                    "u8x16" => Ty::SimdVec(Box::new(Ty::UInt8), 16),
                    "u8x32" => Ty::SimdVec(Box::new(Ty::UInt8), 32),
                    "i8x16" => Ty::SimdVec(Box::new(Ty::Int8), 16),
                    "i8x32" => Ty::SimdVec(Box::new(Ty::Int8), 32),
                    "i32x4" => Ty::SimdVec(Box::new(Ty::Int32), 4),
                    "i32x8" => Ty::SimdVec(Box::new(Ty::Int32), 8),
                    "u32x4" => Ty::SimdVec(Box::new(Ty::UInt32), 4),
                    "u32x8" => Ty::SimdVec(Box::new(Ty::UInt32), 8),
                    "i64x2" => Ty::SimdVec(Box::new(Ty::Int64), 2),
                    "i64x4" => Ty::SimdVec(Box::new(Ty::Int64), 4),
                    "u64x2" => Ty::SimdVec(Box::new(Ty::UInt64), 2),
                    "u64x4" => Ty::SimdVec(Box::new(Ty::UInt64), 4),
                    "f16x8" => Ty::SimdVec(Box::new(Ty::Float16), 8),
                    "bf16x8" => Ty::SimdVec(Box::new(Ty::BFloat16), 8),
                    "f32x4" => Ty::SimdVec(Box::new(Ty::Float32), 4),
                    "f32x8" => Ty::SimdVec(Box::new(Ty::Float32), 8),
                    "f64x2" => Ty::SimdVec(Box::new(Ty::Float64), 2),
                    "f64x4" => Ty::SimdVec(Box::new(Ty::Float64), 4),
                    "Vec" if !self.structs.contains_key("Vec") && args.len() == 2 => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::UInt8);
                        let len = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::ConstExpr(Expr {
                                    kind: ExprKind::IntLit(s),
                                    ..
                                }) => Self::parse_usize_lit(s),
                                _ => None,
                            })
                            .unwrap_or(16);
                        Ty::SimdVec(Box::new(inner), len)
                    }
                    "Bool" => Ty::Bool,
                    "Char" => Ty::Char,
                    "Unit" | "Void" => Ty::Unit,
                    "String" => Ty::String,
                    "StrView" => Ty::Str,
                    "Bytes" => Ty::Bytes,
                    "Path" => Ty::Path,
                    "CStr" => Ty::CStr,
                    "RawPtr" | "Ptr" => Ty::RawPtr,
                    "Region" | "Arena" => Ty::Region,
                    "Slice" => Ty::Bytes,
                    "Array" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Array(Box::new(inner))
                    }
                    "FixedArray" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        let len = args.get(1).and_then(|a| match a {
                            TypeArg::ConstExpr(Expr {
                                kind: ExprKind::IntLit(s),
                                ..
                            }) => Self::parse_usize_lit(s),
                            _ => None,
                        });
                        Ty::FixedArray(Box::new(inner), len)
                    }
                    "Map" => {
                        let k = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        let v = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Map(Box::new(k), Box::new(v))
                    }
                    "Pool" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Pool(Box::new(inner))
                    }
                    "Handle" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Handle(Box::new(inner))
                    }
                    "Option" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Option(Box::new(inner))
                    }
                    "Result" => {
                        let ok = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        let err = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.resolve_type(t)),
                                _ => None,
                            })
                            .unwrap_or(Ty::Unknown);
                        Ty::Result(Box::new(ok), Box::new(err))
                    }
                    _ => {
                        if self.active_type_params.contains(name) {
                            Ty::TypeParam(name.to_string())
                        } else if let Some(alias) = self.type_aliases.get(name) {
                            alias.clone()
                        } else if let Some(st) = self.structs.get(name) {
                            Ty::Struct {
                                name: st.name.clone(),
                                is_view: st.is_view,
                            }
                        } else if self.enums.contains_key(name) {
                            Ty::Enum(name.to_string())
                        } else if self.traits.contains_key(name) {
                            Ty::Trait(name.to_string())
                        } else if name.len() == 1
                            && name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                        {
                            Ty::TypeParam(name.to_string())
                        } else {
                            Ty::Unknown
                        }
                    }
                }
            }
            TypeKind::Tuple(elems) => {
                Ty::Tuple(elems.iter().map(|t| self.resolve_type(t)).collect())
            }
            TypeKind::Optional(inner) => Ty::Option(Box::new(self.resolve_type(inner))),
            TypeKind::Any(inner) => Ty::AnyTrait(self.type_name(inner)),
            TypeKind::Mut(inner) => self.resolve_type(inner),
            TypeKind::Sum(parts) => Ty::Trait(
                parts
                    .iter()
                    .map(|p| self.type_name(p))
                    .collect::<Vec<_>>()
                    .join("+"),
            ),
            TypeKind::Fn { params, ret } => Ty::Fn {
                params: params.iter().map(|t| self.resolve_type(t)).collect(),
                ret: Box::new(self.resolve_type(ret)),
            },
        }
    }

    // ==================== MVS Rule 1: Struct View Safety ====================

    fn check_removed_string_types_in_items(&mut self, items: &[Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Struct(st) => {
                    for f in &st.fields {
                        self.check_removed_string_type_expr(&f.ty);
                    }
                    for g in &st.generics {
                        if let GenericParam::Type { bounds, .. } = g {
                            for b in bounds {
                                self.check_removed_string_type_expr(b);
                            }
                        }
                    }
                }
                ItemKind::Enum(en) => {
                    for v in &en.variants {
                        for ft in &v.fields {
                            self.check_removed_string_type_expr(ft);
                        }
                    }
                }
                ItemKind::Trait(tr) => {
                    for m in &tr.methods {
                        self.check_removed_string_types_in_fn(m);
                    }
                }
                ItemKind::TypeAlias(ta) => {
                    self.check_removed_string_type_expr(&ta.target);
                }
                ItemKind::Const(c) => {
                    self.check_removed_string_type_expr(&c.ty);
                    self.check_removed_string_types_in_expr(&c.value);
                }
                ItemKind::Fn(f) => {
                    self.check_removed_string_types_in_fn(f);
                }
                ItemKind::Impl(im) => {
                    if let Some(tr) = &im.trait_ty {
                        self.check_removed_string_type_expr(tr);
                    }
                    self.check_removed_string_type_expr(&im.target_ty);
                    for m in &im.methods {
                        self.check_removed_string_types_in_fn(m);
                    }
                }
                ItemKind::Extend(ex) => {
                    self.check_removed_string_type_expr(&ex.target_ty);
                    for m in &ex.methods {
                        self.check_removed_string_types_in_fn(m);
                    }
                }
                ItemKind::ExternSpec(es) => {
                    for m in &es.methods {
                        self.check_removed_string_types_in_fn(m);
                    }
                }
                ItemKind::Module(mb) => {
                    self.check_removed_string_types_in_items(&mb.items);
                }
                ItemKind::Factory(_) => {}
            }
        }
    }

    fn check_removed_string_types_in_fn(&mut self, f: &FnDecl) {
        for g in &f.generics {
            if let GenericParam::Type { bounds, .. } = g {
                for b in bounds {
                    self.check_removed_string_type_expr(b);
                }
            }
        }
        for p in &f.params {
            if let Param::Regular { ty, default, .. } = p {
                self.check_removed_string_type_expr(ty);
                if let Some(def_e) = default {
                    self.check_removed_string_types_in_expr(def_e);
                }
            }
        }
        if let Some(ret) = &f.ret {
            self.check_removed_string_type_expr(&ret.ty);
        }
        if let Some(body) = &f.body {
            match body {
                FnBody::Expr(e) => self.check_removed_string_types_in_expr(e),
                FnBody::Block(stmts) => self.check_removed_string_types_in_stmts(stmts),
            }
        }
    }

    fn check_removed_string_types_in_stmts(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            match &s.kind {
                StmtKind::Expr(e) => self.check_removed_string_types_in_expr(e),
                StmtKind::TypedLet { ty, value, .. } => {
                    self.check_removed_string_type_expr(ty);
                    self.check_removed_string_types_in_expr(value);
                }
                StmtKind::Assign { target, value, .. } => {
                    match target {
                        AssignTarget::Expr(e) => self.check_removed_string_types_in_expr(e),
                        AssignTarget::Multi(es) => {
                            for e in es {
                                self.check_removed_string_types_in_expr(e);
                            }
                        }
                        AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                    }
                    self.check_removed_string_types_in_expr(value);
                }
                StmtKind::Return { value, guard } => {
                    if let Some(v) = value {
                        self.check_removed_string_types_in_expr(v);
                    }
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        self.check_removed_string_types_in_expr(c);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        self.check_removed_string_types_in_expr(c);
                    }
                }
                StmtKind::While { cond, body, .. } => {
                    self.check_removed_string_types_in_expr(cond);
                    self.check_removed_string_types_in_stmts(body);
                }
                StmtKind::For { iter, body, .. } => {
                    self.check_removed_string_types_in_expr(iter);
                    self.check_removed_string_types_in_stmts(body);
                }
                StmtKind::Defer(body) | StmtKind::Proof(body) => {
                    self.check_removed_string_types_in_stmts(body);
                }
            }
        }
    }

    fn check_removed_string_types_in_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } => {
                self.check_removed_string_types_in_expr(callee);
                for ta in type_args {
                    match ta {
                        TypeArg::Type(t) => self.check_removed_string_type_expr(t),
                        TypeArg::ConstExpr(e) => self.check_removed_string_types_in_expr(e),
                    }
                }
                for a in args {
                    self.check_removed_string_types_in_expr(&a.value);
                }
                if let Some(b) = block {
                    self.check_removed_string_types_in_stmts(&b.body);
                }
            }
            ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                self.check_removed_string_types_in_expr(base);
            }
            ExprKind::Index { base, index } => {
                self.check_removed_string_types_in_expr(base);
                self.check_removed_string_types_in_expr(index);
            }
            ExprKind::Unary { expr: e, .. } | ExprKind::Spread(e) => {
                self.check_removed_string_types_in_expr(e);
            }
            ExprKind::Binary { left, right, .. } => {
                self.check_removed_string_types_in_expr(left);
                self.check_removed_string_types_in_expr(right);
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.check_removed_string_types_in_expr(s);
                }
                if let Some(e) = end {
                    self.check_removed_string_types_in_expr(e);
                }
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                for e in es {
                    self.check_removed_string_types_in_expr(e);
                }
            }
            ExprKind::MapLit(pairs) => {
                for (k, v) in pairs {
                    self.check_removed_string_types_in_expr(k);
                    self.check_removed_string_types_in_expr(v);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.check_removed_string_types_in_expr(e);
                    }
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
                        self.check_removed_string_types_in_expr(e);
                    }
                }
                self.check_removed_string_types_in_stmts(then_branch);
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            self.check_removed_string_types_in_expr(e);
                        }
                    }
                    self.check_removed_string_types_in_stmts(b);
                }
                if let Some(eb) = else_branch {
                    self.check_removed_string_types_in_stmts(eb);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.check_removed_string_types_in_expr(scrutinee);
                for arm in arms {
                    self.check_removed_string_types_in_stmts(&arm.body);
                }
            }
            ExprKind::OrControl { expr: e, fallback } => {
                self.check_removed_string_types_in_expr(e);
                match fallback {
                    OrFallback::Return(Some(fe)) | OrFallback::Expr(fe) => {
                        self.check_removed_string_types_in_expr(fe);
                    }
                    OrFallback::Block(stmts) => self.check_removed_string_types_in_stmts(stmts),
                    OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
                }
            }
            ExprKind::Lambda {
                param_types,
                ret_ty,
                body,
                block_body,
                ..
            } => {
                for pt in param_types.iter().flatten() {
                    self.check_removed_string_type_expr(pt);
                }
                if let Some(rt) = ret_ty {
                    self.check_removed_string_type_expr(rt);
                }
                if let Some(stmts) = block_body {
                    self.check_removed_string_types_in_stmts(stmts);
                } else {
                    self.check_removed_string_types_in_expr(body);
                }
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                self.check_removed_string_types_in_stmts(body);
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    self.check_removed_string_types_in_stmts(&arm.body);
                }
                self.check_removed_string_types_in_stmts(fallback);
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                for arm in arms {
                    self.check_removed_string_types_in_stmts(&arm.body);
                }
                self.check_removed_string_types_in_stmts(fallback);
            }
            ExprKind::Forall { domain, body, .. } => {
                self.check_removed_string_types_in_expr(domain);
                self.check_removed_string_types_in_expr(body);
            }
            ExprKind::StructUpdate { base, updates } => {
                self.check_removed_string_types_in_expr(base);
                for (_, e) in updates {
                    self.check_removed_string_types_in_expr(e);
                }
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
            ExprKind::MethodRef { receiver, .. } => {
                self.check_removed_string_types_in_expr(receiver);
            }
        }
    }

    fn check_removed_string_type_expr(&mut self, ty: &TypeExpr) {
        match &ty.kind {
            TypeKind::Named { path, args } => {
                if path.len() == 1 {
                    match path[0].as_str() {
                        "StringBuf"
                            if !self.structs.contains_key("StringBuf")
                                && !self.enums.contains_key("StringBuf") =>
                        {
                            self.errors.push(Diagnostic::new(
                                "StringBuf has been removed; use mutable String (`mut s = String.new` or `String.with_capacity(...)`)",
                                ty.span,
                            ));
                        }
                        "Str"
                            if !self.structs.contains_key("Str")
                                && !self.enums.contains_key("Str")
                                && !self.traits.contains_key("Str") =>
                        {
                            self.errors.push(Diagnostic::new(
                                "use `StrView` instead of `Str` for 2nd-class borrowed string views",
                                ty.span,
                            ));
                        }
                        _ => {}
                    }
                }
                for a in args {
                    match a {
                        TypeArg::Type(t) => self.check_removed_string_type_expr(t),
                        TypeArg::ConstExpr(e) => self.check_removed_string_types_in_expr(e),
                    }
                }
            }
            TypeKind::Optional(inner) | TypeKind::Mut(inner) | TypeKind::Any(inner) => {
                self.check_removed_string_type_expr(inner);
            }
            TypeKind::Tuple(elems) | TypeKind::Sum(elems) => {
                for e in elems {
                    self.check_removed_string_type_expr(e);
                }
            }
            TypeKind::Fn { params, ret } => {
                for p in params {
                    self.check_removed_string_type_expr(p);
                }
                self.check_removed_string_type_expr(ret);
            }
        }
    }

    fn check_struct_view_rules(&mut self, items: &[Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => self.check_struct_view_rules(&m.items),
                ItemKind::Struct(st) if !st.is_view => {
                    let prev_tp = self.push_generic_params(&st.generics);
                    for f in &st.fields {
                        let fty = self.resolve_type(&f.ty);
                        if fty.is_view() {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "persistent struct `{}` cannot store second-class view field `{}` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `{}` as `view struct`",
                                    st.name, f.name, st.name
                                ),
                                f.span,
                            ));
                        } else if fty.contains_view() {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "persistent struct `{}` field `{}` cannot hold a container of second-class views",
                                    st.name, f.name
                                ),
                                f.span,
                            ));
                        }
                    }
                    self.active_type_params = prev_tp;
                }
                _ => {}
            }
        }
    }

    // ==================== Trait / Impl / Via / Delegate Rules ====================

    fn check_impl_rules(&mut self, items: &[Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => self.check_impl_rules(&m.items),
                ItemKind::Impl(im) => {
                    let target_name = self.type_name(&im.target_ty);

                    // Check `delegate :m1, :m2 to: @field`
                    let mut seen_methods: HashSet<String> = HashSet::new();
                    for m in &im.methods {
                        seen_methods.insert(m.name.clone());
                    }
                    for d in &im.delegates {
                        if let Some(st) = self.structs.get(&target_name) {
                            if !st.field_map.contains_key(&d.target_field) {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "cannot delegate to unknown field `@{}` on struct `{}`",
                                        d.target_field, target_name
                                    ),
                                    d.span,
                                ));
                            }
                        }
                        for mname in &d.methods {
                            if !seen_methods.insert(mname.clone()) {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "delegated method `{mname}` collides with an existing method on `{target_name}`"
                                    ),
                                    d.span,
                                ));
                            }
                        }
                    }

                    // Check `impl Trait for Target`
                    if let Some(trait_ty) = &im.trait_ty {
                        let tr_name = self.type_name(trait_ty);
                        if let Some(via) = &im.via {
                            match via {
                                ImplVia::Field(field_name) => {
                                    if let Some(st) = self.structs.get(&target_name) {
                                        match st.field_map.get(field_name) {
                                            None => {
                                                self.errors.push(Diagnostic::new(
                                                    format!(
                                                        "cannot delegate trait `{tr_name}` via unknown field `@{field_name}` on `{target_name}`"
                                                    ),
                                                    item.span,
                                                ));
                                            }
                                            Some(Ty::Struct { name: ftype, .. }) => {
                                                let ok = self
                                                    .trait_impls
                                                    .get(ftype)
                                                    .is_some_and(|s| s.contains(&tr_name));
                                                if !ok {
                                                    self.errors.push(Diagnostic::new(
                                                        format!(
                                                            "field `@{field_name}: {ftype}` does not implement trait `{tr_name}`"
                                                        ),
                                                        item.span,
                                                    ));
                                                }
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                                ImplVia::Variants => {
                                    if let Some(variants) = self.enums.get(&target_name).cloned() {
                                        for v in variants {
                                            let payload_target = self
                                                .enum_variants
                                                .get(&(target_name.clone(), v.clone()))
                                                .and_then(|ftys| {
                                                    if ftys.len() == 1 {
                                                        Self::concrete_type_name(&ftys[0])
                                                    } else {
                                                        None
                                                    }
                                                });
                                            let ok = payload_target
                                                .is_some_and(|pt| {
                                                    self.trait_impls
                                                        .get(pt)
                                                        .is_some_and(|s| s.contains(&tr_name))
                                                })
                                                || self
                                                    .trait_impls
                                                    .get(&v)
                                                    .is_some_and(|s| s.contains(&tr_name));
                                            if !ok {
                                                self.errors.push(Diagnostic::new(
                                                    format!(
                                                        "enum variant `{v}` of `{target_name}` does not implement trait `{tr_name}` (required by `via variants`)"
                                                    ),
                                                    item.span,
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                        } else if let Some(tr_info) = self.traits.get(&tr_name).cloned() {
                            let provided: HashSet<_> =
                                im.methods.iter().map(|m| m.name.clone()).collect();
                            for req in &tr_info.required_methods {
                                if !provided.contains(req)
                                    && !self
                                        .methods
                                        .contains_key(&(target_name.clone(), req.clone()))
                                {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "`impl {tr_name} for {target_name}` is missing required method `{req}`"
                                        ),
                                        item.span,
                                    ));
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // ==================== Function Bodies & MVS / Ownership / View Escape / no_alloc ====================

    fn check_items_bodies(&mut self, items: &[Item], self_struct: Option<&str>) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => {
                    let prev_no_alloc = self.no_alloc;
                    if m.directives
                        .iter()
                        .any(|d| matches!(d, Directive::NoAlloc { .. }))
                    {
                        self.no_alloc = true;
                    }
                    self.check_items_bodies(&m.items, None);
                    self.no_alloc = prev_no_alloc;
                }
                ItemKind::Const(c) => {
                    let declared = self.resolve_type(&c.ty);
                    let mut env = HashMap::new();
                    let ctx = FnCtx {
                        self_struct: None,
                        ret_ty: declared.clone(),
                        uses_clause: None,
                        in_loop: false,
                    };
                    let (vty, _) = self.check_expr(&c.value, &mut env, &ctx);
                    if !vty.can_coerce_to(&declared) {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "type mismatch in const `{}`: expected `{declared:?}`, found `{vty:?}`",
                                c.name
                            ),
                            c.value.span,
                        ));
                    }
                }
                ItemKind::Fn(f) => self.check_fn_body(f, self_struct),
                ItemKind::Trait(tr) => {
                    let prev_tp = self.push_generic_params(&tr.generics);
                    self.active_type_params.insert("Self".to_string());
                    for m in &tr.methods {
                        if m.body.is_some() {
                            self.check_fn_body(m, Some(&tr.name));
                        }
                    }
                    self.active_type_params = prev_tp;
                }
                ItemKind::Impl(im) => {
                    let prev_tp = self.push_generic_params(&im.generics);
                    self.active_type_params.insert("Self".to_string());
                    let target = Self::canonical_builtin_type_name(&self.type_name(&im.target_ty));
                    for m in &im.methods {
                        self.check_fn_body(m, Some(&target));
                    }
                    self.active_type_params = prev_tp;
                }
                ItemKind::Extend(ex) => {
                    let target = Self::canonical_builtin_type_name(&self.type_name(&ex.target_ty));
                    for m in &ex.methods {
                        self.check_fn_body(m, Some(&target));
                    }
                }
                _ => {}
            }
        }
    }

    fn check_fn_body(&mut self, f: &FnDecl, self_struct: Option<&str>) {
        let prev_tp = self.push_generic_params(&f.generics);
        let prev_no_alloc = self.no_alloc;
        if f.modifiers.is_gpu {
            self.no_alloc = true;
        }

        let mut env: HashMap<String, VarInfo> = HashMap::new();
        let mut uses_clause: Option<HashMap<String, bool>> = None; // field -> is_mut

        for p in &f.params {
            if let Param::Uses { items, .. } = p {
                let mut map = HashMap::new();
                for u in items {
                    if let Some(sname) = self_struct {
                        if let Some(st) = self.structs.get(sname) {
                            if !st.field_map.contains_key(&u.field) {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "unknown field `@{}` in `uses(...)` clause on struct `{sname}`",
                                        u.field
                                    ),
                                    u.span,
                                ));
                            }
                        }
                    }
                    map.insert(u.field.clone(), u.is_mut);
                }
                uses_clause = Some(map);
            }
        }

        if let Some(sname) = self_struct {
            let self_ty = match sname {
                "Int128" => Ty::Int128,
                "I128" if !self.structs.contains_key("I128") => Ty::Int128,
                "Int" | "Int64" | "I64" => Ty::Int64,
                "Int32" | "I32" => Ty::Int32,
                "Int16" | "I16" => Ty::Int16,
                "Int8" | "I8" => Ty::Int8,
                "UInt128" => Ty::UInt128,
                "U128" if !self.structs.contains_key("U128") => Ty::UInt128,
                "UInt" | "UInt64" | "U64" | "Size" | "USize" => Ty::UInt64,
                "UInt32" | "U32" => Ty::UInt32,
                "UInt16" | "U16" => Ty::UInt16,
                "UInt8" | "U8" | "Byte" => Ty::UInt8,
                "Float" | "Float64" | "F64" => Ty::Float64,
                "Float32" | "F32" => Ty::Float32,
                "Float16" | "F16" => Ty::Float16,
                "BFloat16" | "BF16" => Ty::BFloat16,
                "Float8E4M3" | "F8E4M3" | "FP8" => Ty::Float8E4M3,
                "Float8E5M2" | "F8E5M2" => Ty::Float8E5M2,
                "Float4E2M1" | "F4E2M1" | "FP4" => Ty::Float4E2M1,
                "Float4x2" | "FP4x2" => Ty::Float4x2,
                "Bool" => Ty::Bool,
                "Char" => Ty::Char,
                "String" => Ty::String,
                "Str" | "StrView" => Ty::Str,
                "Bytes" => Ty::Bytes,
                _ => {
                    if self.traits.contains_key(sname) && !self.structs.contains_key(sname) {
                        Ty::Trait(sname.to_string())
                    } else if self.enums.contains_key(sname) && !self.structs.contains_key(sname) {
                        Ty::Enum(sname.to_string())
                    } else {
                        let is_view = self.structs.get(sname).is_some_and(|st| st.is_view);
                        Ty::Struct {
                            name: sname.to_string(),
                            is_view,
                        }
                    }
                }
            };
            env.insert("self".to_string(), VarInfo::new(self_ty, Origin::Param));
        }

        let ret_ty = f
            .ret
            .as_ref()
            .map(|r| self.resolve_type(&r.ty))
            .unwrap_or(Ty::Unit);

        let ctx = FnCtx {
            self_struct: self_struct.map(|s| s.to_string()),
            ret_ty: ret_ty.clone(),
            uses_clause,
            in_loop: false,
        };

        for p in &f.params {
            if let Param::Regular {
                mode,
                name,
                ty,
                default,
                ..
            } = p
            {
                let rty = self.resolve_type(ty);
                if let Some(def_expr) = default {
                    let (dty, _) = self.check_expr(def_expr, &mut env, &ctx);
                    if !dty.can_coerce_to(&rty) {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "default value for parameter `{name}` has type `{dty:?}`, expected `{rty:?}`"
                            ),
                            def_expr.span,
                        ));
                    }
                }
                let is_immutable = *mode == ParamMode::Borrow;
                env.insert(name.clone(), VarInfo::new_param(rty, is_immutable));
            }
        }

        let Some(body) = &f.body else {
            self.active_type_params = prev_tp;
            self.no_alloc = prev_no_alloc;
            return;
        };

        match body {
            FnBody::Expr(expr) => {
                let expected = if matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                    None
                } else {
                    Some(&ctx.ret_ty)
                };
                let (ty, origin) = self.check_expr_with_expected(expr, expected, &mut env, &ctx);
                self.check_return_safety(&ty, origin, expr.span, &ctx);
            }
            FnBody::Block(stmts) => {
                let len = stmts.len();
                for (idx, stmt) in stmts.iter().enumerate() {
                    let is_tail = idx + 1 == len;
                    self.check_stmt(stmt, &mut env, &ctx, is_tail);
                }
            }
        }
        self.active_type_params = prev_tp;
        self.no_alloc = prev_no_alloc;
    }

    fn check_return_safety(&mut self, ty: &Ty, origin: Origin, span: Span, ctx: &FnCtx) {
        if ctx.ret_ty.is_view()
            && origin == Origin::LocalOwned
            && (ty.is_view() || matches!(ty.base_ty(), Ty::String | Ty::Unknown))
        {
            self.errors.push(Diagnostic::new(
                "cannot return second-class view derived from a local variable dropped at end of scope (MVS view escape rule); return owned `String`/struct or borrow from a parameter",
                span,
            ));
        }
        if !matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) && !ty.can_coerce_to(&ctx.ret_ty) {
            self.errors.push(Diagnostic::new(
                format!(
                    "return type mismatch: expected `{:?}`, found `{ty:?}`",
                    ctx.ret_ty
                ),
                span,
            ));
        }
    }

    fn merge_origin(a: Origin, b: Origin) -> Origin {
        if a == Origin::LocalOwned || b == Origin::LocalOwned {
            Origin::LocalOwned
        } else if a == Origin::Param || b == Origin::Param {
            Origin::Param
        } else {
            Origin::StaticLit
        }
    }

    fn check_stmt(&mut self, stmt: &Stmt, env: &mut HashMap<String, VarInfo>, ctx: &FnCtx, is_tail: bool) {
        if self.depth >= MAX_TYPECK_DEPTH {
            if !self.depth_exceeded {
                self.depth_exceeded = true;
                self.errors.push(Diagnostic::new(
                    format!("maximum nesting depth ({MAX_TYPECK_DEPTH}) exceeded during type checking"),
                    stmt.span,
                ));
            }
            return;
        }
        self.depth += 1;
        self.check_stmt_inner(stmt, env, ctx, is_tail);
        self.depth -= 1;
    }

    fn check_stmt_inner(&mut self, stmt: &Stmt, env: &mut HashMap<String, VarInfo>, ctx: &FnCtx, is_tail: bool) {
        match &stmt.kind {
            StmtKind::Expr(expr) => {
                let expected = if is_tail && !matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                    Some(&ctx.ret_ty)
                } else {
                    None
                };
                let (ty, origin) = self.check_expr_with_expected(expr, expected, env, ctx);
                if is_tail && !matches!(ctx.ret_ty, Ty::Unit) {
                    self.check_return_safety(&ty, origin, expr.span, ctx);
                }
                // Control-flow Option[T] narrowing after diverging `if` guards:
                // e.g. `if x == nil; return 0; end` narrows `x` for the rest of the block!
                if let ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                } = &expr.kind
                {
                    if elsifs.is_empty() {
                        if let IfCond::Expr(cond_e) = cond.as_ref() {
                            if else_branch.is_none() && Self::stmts_always_diverge(then_branch) {
                                for name in Self::extract_narrowings_when_false(cond_e) {
                                    Self::narrow_var_to_inner(env, &name);
                                }
                            } else if let Some(eb) = else_branch {
                                if Self::stmts_always_diverge(eb)
                                    && !Self::stmts_always_diverge(then_branch)
                                {
                                    for name in Self::extract_narrowings_when_true(cond_e) {
                                        if !Self::stmts_assign_var(then_branch, &name) {
                                            Self::narrow_var_to_inner(env, &name);
                                        }
                                    }
                                } else if Self::stmts_always_diverge(then_branch)
                                    && !Self::stmts_always_diverge(eb)
                                {
                                    for name in Self::extract_narrowings_when_false(cond_e) {
                                        if !Self::stmts_assign_var(eb, &name) {
                                            Self::narrow_var_to_inner(env, &name);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            StmtKind::TypedLet { name, ty, value } => {
                let declared = self.resolve_type(ty);
                let (val_ty, origin) =
                    self.check_expr_with_expected(value, Some(&declared), env, ctx);
                if !val_ty.can_coerce_to(&declared) {
                    self.errors.push(Diagnostic::new(
                        format!("type mismatch in binding `{name}`: expected `{declared:?}`, found `{val_ty:?}`"),
                        value.span,
                    ));
                }
                let final_origin = if declared.is_copy() && !declared.is_view() {
                    Origin::StaticLit
                } else if declared.is_view() {
                    origin
                } else {
                    Origin::LocalOwned
                };
                env.insert(name.clone(), VarInfo::new(declared, final_origin));
            }
            StmtKind::Assign { target, op, value } => {
                let (val_ty, origin) = self.check_expr(value, env, ctx);
                if *op == AssignOp::CoalesceAssign {
                    match target {
                        AssignTarget::Expr(lhs) => match &lhs.kind {
                            ExprKind::Ident(name) => {
                                if let Some(info) = env.get(name).cloned() {
                                    let slot_ty = info
                                        .original_option_ty
                                        .clone()
                                        .unwrap_or_else(|| info.ty.clone());
                                    match slot_ty.base_ty() {
                                        Ty::Option(inner) => {
                                            if !val_ty.can_coerce_to(&slot_ty) {
                                                self.errors.push(Diagnostic::new(
                                                    format!(
                                                        "type mismatch in `??=` for `{name}`: expected `{inner:?}` or `{slot_ty:?}`, found `{val_ty:?}`"
                                                    ),
                                                    value.span,
                                                ));
                                            }
                                            let refined_ty = if matches!(inner.as_ref(), Ty::Unknown) {
                                                match &val_ty {
                                                    Ty::Option(_) => val_ty.clone(),
                                                    other => Ty::Option(Box::new(other.clone())),
                                                }
                                            } else {
                                                slot_ty
                                            };
                                            env.insert(
                                                name.clone(),
                                                VarInfo::new(
                                                    refined_ty,
                                                    Self::merge_origin(info.origin, origin),
                                                ),
                                            );
                                        }
                                        Ty::Unknown | Ty::TypeParam(_) => {
                                            let refined_ty = match &val_ty {
                                                Ty::Option(_) => val_ty.clone(),
                                                other => Ty::Option(Box::new(other.clone())),
                                            };
                                            env.insert(
                                                name.clone(),
                                                VarInfo::new(
                                                    refined_ty,
                                                    Self::merge_origin(info.origin, origin),
                                                ),
                                            );
                                        }
                                        other => {
                                            self.errors.push(Diagnostic::new(
                                                format!(
                                                    "operator `??=` requires an `Option[T]` target, found `{other:?}`"
                                                ),
                                                lhs.span,
                                            ));
                                        }
                                    }
                                } else {
                                    self.errors.push(Diagnostic::new(
                                        format!("cannot apply `??=` to undefined variable `{name}`"),
                                        lhs.span,
                                    ));
                                }
                            }
                            ExprKind::FieldRef(field) => {
                                self.check_field_access_uses(field, true, lhs.span, ctx);
                                if let Some(st_name) = &ctx.self_struct {
                                    if let Some(fty) = self
                                        .structs
                                        .get(st_name)
                                        .and_then(|st| st.field_map.get(field))
                                        .cloned()
                                    {
                                        match fty.base_ty() {
                                            Ty::Option(_) | Ty::Unknown | Ty::TypeParam(_) => {
                                                if !val_ty.can_coerce_to(&fty) {
                                                    self.errors.push(Diagnostic::new(
                                                        format!(
                                                            "type mismatch in `??=` for `@{field}`: expected `{fty:?}`, found `{val_ty:?}`"
                                                        ),
                                                        value.span,
                                                    ));
                                                }
                                            }
                                            other => {
                                                self.errors.push(Diagnostic::new(
                                                    format!(
                                                        "operator `??=` requires an `Option[T]` target, found `{other:?}`"
                                                    ),
                                                    lhs.span,
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                            _ => {
                                let (lhs_ty, _) = self.check_expr(lhs, env, ctx);
                                match lhs_ty.base_ty() {
                                    Ty::Option(_) | Ty::Unknown | Ty::TypeParam(_) => {
                                        if !val_ty.can_coerce_to(&lhs_ty) {
                                            self.errors.push(Diagnostic::new(
                                                format!(
                                                    "type mismatch in `??=`: expected `{lhs_ty:?}`, found `{val_ty:?}`"
                                                ),
                                                value.span,
                                            ));
                                        }
                                    }
                                    other => {
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "operator `??=` requires an `Option[T]` target, found `{other:?}`"
                                            ),
                                            lhs.span,
                                        ));
                                    }
                                }
                            }
                        },
                        _ => {
                            self.errors.push(Diagnostic::new(
                                "operator `??=` requires a single assignable target",
                                stmt.span,
                            ));
                        }
                    }
                    return;
                }

                match target {
                    AssignTarget::Tuple(names) => {
                        if let Ty::Tuple(ts) = &val_ty {
                            if ts.len() != names.len() {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "tuple assignment arity mismatch: {} target(s) on LHS, but {} value(s) on RHS",
                                        names.len(),
                                        ts.len()
                                    ),
                                    stmt.span,
                                ));
                            }
                        }
                        for (idx, name) in names.iter().enumerate() {
                            if name == "_" {
                                continue;
                            }
                            let elem_ty = match &val_ty {
                                Ty::Tuple(ts) => ts.get(idx).cloned().unwrap_or(Ty::Unknown),
                                _ => Ty::Unknown,
                            };
                            let elem_origin = if elem_ty.is_copy() && !elem_ty.is_view() {
                                Origin::StaticLit
                            } else if elem_ty.is_view() || matches!(elem_ty, Ty::Unknown) {
                                origin
                            } else {
                                Origin::LocalOwned
                            };
                            self.assign_ident_in_env(env, name, elem_ty, elem_origin, value.span);
                        }
                    }
                    AssignTarget::Expr(lhs) => {
                        match (&lhs.kind, op) {
                            (ExprKind::Ident(name), AssignOp::Assign) => {
                                let var_origin = if val_ty.is_copy() && !val_ty.is_view() {
                                    Origin::StaticLit
                                } else if val_ty.is_view() || matches!(val_ty, Ty::Unknown) {
                                    origin
                                } else {
                                    Origin::LocalOwned
                                };
                                self.assign_ident_in_env(env, name, val_ty, var_origin, value.span);
                            }
                            (
                                ExprKind::Unary {
                                    op: UnaryOp::Mut,
                                    expr: inner,
                                },
                                AssignOp::Assign,
                            ) if matches!(&inner.kind, ExprKind::Ident(_)) => {
                                if let ExprKind::Ident(name) = &inner.kind {
                                    let var_origin = if val_ty.is_copy() && !val_ty.is_view() {
                                        Origin::StaticLit
                                    } else if val_ty.is_view() || matches!(val_ty, Ty::Unknown) {
                                        origin
                                    } else {
                                        Origin::LocalOwned
                                    };
                                    self.assign_ident_in_env(
                                        env,
                                        name,
                                        val_ty,
                                        var_origin,
                                        value.span,
                                    );
                                }
                            }
                            (ExprKind::FieldRef(field), _) => {
                                self.check_field_access_uses(field, true, lhs.span, ctx);
                                if let Some(fty) = ctx
                                    .self_struct
                                    .as_ref()
                                    .and_then(|s| self.structs.get(s))
                                    .and_then(|st| st.field_map.get(field))
                                    .cloned()
                                {
                                    if *op == AssignOp::Assign {
                                        if !val_ty.can_coerce_to(&fty) {
                                            self.errors.push(Diagnostic::new(
                                                format!(
                                                    "type mismatch in assignment to `@{field}`: expected `{fty:?}`, found `{val_ty:?}`"
                                                ),
                                                value.span,
                                            ));
                                        }
                                    } else {
                                        self.check_compound_assign_op(
                                            *op,
                                            &fty,
                                            &val_ty,
                                            value.span,
                                        );
                                    }
                                }
                            }
                            _ => {
                                if let Some(root_field) = Self::extract_root_field_ref(lhs) {
                                    self.check_field_access_uses(root_field, true, lhs.span, ctx);
                                }
                                let (lhs_ty, _) = self.check_expr(lhs, env, ctx);
                                if *op == AssignOp::Assign {
                                    if !matches!(lhs_ty, Ty::Unknown) && !val_ty.can_coerce_to(&lhs_ty) {
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "type mismatch in assignment: expected `{lhs_ty:?}`, found `{val_ty:?}`"
                                            ),
                                            value.span,
                                        ));
                                    }
                                } else {
                                    self.check_compound_assign_op(*op, &lhs_ty, &val_ty, value.span);
                                }
                            }
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        if let Ty::Tuple(ts) = &val_ty {
                            if ts.len() != targets.len() {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "multi-assignment arity mismatch: {} target(s) on LHS, but {} value(s) on RHS",
                                        targets.len(),
                                        ts.len()
                                    ),
                                    stmt.span,
                                ));
                            }
                        }
                        for (idx, t) in targets.iter().enumerate() {
                            let elem_ty = match &val_ty {
                                Ty::Tuple(ts) => ts.get(idx).cloned().unwrap_or(Ty::Unknown),
                                _ => Ty::Unknown,
                            };
                            match &t.kind {
                                ExprKind::Ident(name) if name == "_" => {}
                                ExprKind::Ident(name) => {
                                    let elem_origin = if elem_ty.is_copy() && !elem_ty.is_view() {
                                        Origin::StaticLit
                                    } else if elem_ty.is_view() || matches!(elem_ty, Ty::Unknown) {
                                        origin
                                    } else {
                                        Origin::LocalOwned
                                    };
                                    self.assign_ident_in_env(env, name, elem_ty, elem_origin, t.span);
                                }
                                ExprKind::FieldRef(field) => {
                                    self.check_field_access_uses(field, true, t.span, ctx);
                                }
                                _ => {
                                    if let Some(root_field) = Self::extract_root_field_ref(t) {
                                        self.check_field_access_uses(root_field, true, t.span, ctx);
                                    }
                                    self.check_expr(t, env, ctx);
                                }
                            }
                        }
                    }
                    AssignTarget::StructFields(fields) => match val_ty.base_ty() {
                        Ty::Struct { name, .. } => {
                            let st_opt = self.structs.get(name).cloned();
                            for (field_name, binding) in fields {
                                let fty = if let Some(st) = &st_opt {
                                    if let Some(t) = st.field_map.get(field_name) {
                                        t.clone()
                                    } else {
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "unknown field `{field_name}` in struct destructuring of `{name}`"
                                            ),
                                            stmt.span,
                                        ));
                                        Ty::Unknown
                                    }
                                } else {
                                    Ty::Unknown
                                };
                                if binding != "_" {
                                    let f_origin = if fty.is_copy() && !fty.is_view() {
                                        Origin::StaticLit
                                    } else if fty.is_view() {
                                        origin
                                    } else {
                                        Origin::LocalOwned
                                    };
                                    env.insert(binding.clone(), VarInfo::new(fty, f_origin));
                                }
                            }
                        }
                        Ty::Unknown | Ty::TypeParam(_) => {
                            for (_, binding) in fields {
                                if binding != "_" {
                                    env.insert(
                                        binding.clone(),
                                        VarInfo::new(Ty::Unknown, Origin::LocalOwned),
                                    );
                                }
                            }
                        }
                        other => {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "cannot destructure struct fields from non-struct type `{other:?}`"
                                ),
                                value.span,
                            ));
                            for (_, binding) in fields {
                                if binding != "_" {
                                    env.insert(
                                        binding.clone(),
                                        VarInfo::new(Ty::Unknown, Origin::LocalOwned),
                                    );
                                }
                            }
                        }
                    },
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(g) = guard {
                    let (cond_expr, is_unless) = match g {
                        PostfixGuard::If(c) => (c, false),
                        PostfixGuard::Unless(c) => (c, true),
                    };
                    let (cty, _) = self.check_expr(cond_expr, env, ctx);
                    self.check_bool_cond(
                        &cty,
                        cond_expr.span,
                        if is_unless { "`unless` guard" } else { "`if` guard" },
                    );
                    if let Some(v) = value {
                        let mut taken_env = env.clone();
                        let taken_narrow = if is_unless {
                            Self::extract_narrowings_when_false(cond_expr)
                        } else {
                            Self::extract_narrowings_when_true(cond_expr)
                        };
                        for name in taken_narrow {
                            Self::narrow_var_to_inner(&mut taken_env, &name);
                        }
                        let (ty, origin) = self.check_expr_with_expected(
                            v,
                            if matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                                None
                            } else {
                                Some(&ctx.ret_ty)
                            },
                            &mut taken_env,
                            ctx,
                        );
                        self.check_return_safety(&ty, origin, v.span, ctx);
                    } else if !matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                        self.errors.push(Diagnostic::new(
                            format!("missing return value: expected `{:?}`", ctx.ret_ty),
                            stmt.span,
                        ));
                    }
                    // After a guarded return, execution only continues when guard was NOT taken!
                    let fallthrough_narrow = if is_unless {
                        Self::extract_narrowings_when_true(cond_expr)
                    } else {
                        Self::extract_narrowings_when_false(cond_expr)
                    };
                    for name in fallthrough_narrow {
                        Self::narrow_var_to_inner(env, &name);
                    }
                } else if let Some(v) = value {
                    let (ty, origin) = self.check_expr_with_expected(
                        v,
                        if matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                            None
                        } else {
                            Some(&ctx.ret_ty)
                        },
                        env,
                        ctx,
                    );
                    self.check_return_safety(&ty, origin, v.span, ctx);
                } else if !matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                    self.errors.push(Diagnostic::new(
                        format!("missing return value: expected `{:?}`", ctx.ret_ty),
                        stmt.span,
                    ));
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if !ctx.in_loop {
                    let kw = if matches!(stmt.kind, StmtKind::Break { .. }) {
                        "break"
                    } else {
                        "next"
                    };
                    self.errors.push(Diagnostic::new(
                        format!("cannot use `{kw}` outside of a loop"),
                        stmt.span,
                    ));
                }
                if let Some(g) = guard {
                    let (cond_expr, is_unless) = match g {
                        PostfixGuard::If(c) => (c, false),
                        PostfixGuard::Unless(c) => (c, true),
                    };
                    let (cty, _) = self.check_expr(cond_expr, env, ctx);
                    self.check_bool_cond(
                        &cty,
                        cond_expr.span,
                        if is_unless { "`unless` guard" } else { "`if` guard" },
                    );
                    let fallthrough_narrow = if is_unless {
                        Self::extract_narrowings_when_true(cond_expr)
                    } else {
                        Self::extract_narrowings_when_false(cond_expr)
                    };
                    for name in fallthrough_narrow {
                        Self::narrow_var_to_inner(env, &name);
                    }
                }
            }
            StmtKind::While { cond, body, .. } => {
                let (cty, _) = self.check_expr(cond, env, ctx);
                self.check_bool_cond(&cty, cond.span, "`while` condition");
                let mut inner = env.clone();
                for name in Self::extract_narrowings_when_true(cond) {
                    Self::narrow_var_to_inner(&mut inner, &name);
                }
                let loop_ctx = FnCtx {
                    in_loop: true,
                    ..ctx.clone()
                };
                for s in body {
                    self.check_stmt(s, &mut inner, &loop_ctx, false);
                }
                self.check_loop_moved_outer_vars(env, &inner, body);
                Self::propagate_unnarrowings(env, &inner);
                Self::propagate_moves(env, &inner);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                let (iter_ty, iter_orig) = self.check_expr(iter, env, ctx);
                let elem_ty = self.infer_for_elem_ty(iter, &iter_ty);
                let mut inner = env.clone();
                self.check_pattern(pattern, &elem_ty, stmt.span, &mut inner, ctx);
                let elem_orig = if elem_ty.is_copy() && !elem_ty.is_view() {
                    Origin::StaticLit
                } else if elem_ty.is_view() {
                    iter_orig
                } else {
                    Origin::LocalOwned
                };
                self.bind_pattern(pattern, &elem_ty, elem_orig, &mut inner, false);
                let loop_ctx = FnCtx {
                    in_loop: true,
                    ..ctx.clone()
                };
                for s in body {
                    self.check_stmt(s, &mut inner, &loop_ctx, false);
                }
                self.check_loop_moved_outer_vars(env, &inner, body);
                Self::propagate_unnarrowings(env, &inner);
                Self::propagate_moves(env, &inner);
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                let mut inner = env.clone();
                for s in body {
                    self.check_stmt(s, &mut inner, ctx, false);
                }
            }
        }
    }

    fn assign_ident_in_env(
        &mut self,
        env: &mut HashMap<String, VarInfo>,
        name: &str,
        val_ty: Ty,
        var_origin: Origin,
        span: Span,
    ) {
        if let Some(existing) = env.get(name).cloned() {
            if let Some(orig_opt_ty) = existing.original_option_ty {
                if matches!(val_ty.base_ty(), Ty::Option(_)) {
                    if !val_ty.can_coerce_to(&orig_opt_ty) {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "type mismatch in reassignment to `{name}`: expected `{orig_opt_ty:?}`, found `{val_ty:?}`"
                            ),
                            span,
                        ));
                    }
                    env.insert(name.to_string(), VarInfo::new(orig_opt_ty, var_origin));
                    return;
                } else if let Ty::Option(inner) = orig_opt_ty.base_ty() {
                    if val_ty.can_coerce_to(inner) {
                        env.insert(
                            name.to_string(),
                            VarInfo {
                                ty: val_ty,
                                original_option_ty: Some(orig_opt_ty),
                                origin: var_origin,
                                moved: false,
                                moved_span: None,
                                is_immutable_param: existing.is_immutable_param,
                            },
                        );
                        return;
                    }
                }
            }
        }
        env.insert(name.to_string(), VarInfo::new(val_ty, var_origin));
    }

    fn propagate_unnarrowings(
        outer: &mut HashMap<String, VarInfo>,
        inner: &HashMap<String, VarInfo>,
    ) {
        for (name, outer_info) in outer.iter_mut() {
            if let Some(orig_opt) = &outer_info.original_option_ty {
                if let Some(inner_info) = inner.get(name) {
                    if inner_info.original_option_ty.is_none()
                        && matches!(inner_info.ty.base_ty(), Ty::Option(_))
                    {
                        outer_info.ty = orig_opt.clone();
                        outer_info.original_option_ty = None;
                    }
                }
            }
        }
    }

    fn propagate_moves(
        outer: &mut HashMap<String, VarInfo>,
        inner: &HashMap<String, VarInfo>,
    ) {
        for (name, outer_info) in outer.iter_mut() {
            if !outer_info.moved {
                if let Some(inner_info) = inner.get(name) {
                    if inner_info.moved {
                        outer_info.moved = true;
                        outer_info.moved_span = inner_info.moved_span;
                    }
                }
            }
        }
    }

    fn check_loop_moved_outer_vars(
        &mut self,
        outer: &HashMap<String, VarInfo>,
        inner: &HashMap<String, VarInfo>,
        body: &[Stmt],
    ) {
        // Only skip if every path unconditionally exits the loop (`return` or `break` without `next`).
        // A loop ending in `next` DOES re-enter the next iteration!
        if Self::stmts_always_exit_loop(body) {
            return;
        }
        for (name, outer_info) in outer {
            if !outer_info.moved && !outer_info.ty.is_copy() {
                if let Some(inner_info) = inner.get(name) {
                    if inner_info.moved {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "use of moved value `{name}` in loop: `{name}` is moved inside loop body without being reassigned before the next iteration"
                            ),
                            inner_info.moved_span.unwrap_or_default(),
                        ));
                    }
                }
            }
        }
    }

    fn stmts_assign_var(stmts: &[Stmt], target_name: &str) -> bool {
        for s in stmts {
            match &s.kind {
                StmtKind::TypedLet { name, .. } if name == target_name => return true,
                StmtKind::Assign { target, .. } => match target {
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(name),
                        ..
                    }) if name == target_name => return true,
                    AssignTarget::Tuple(names) if names.iter().any(|n| n == target_name) => {
                        return true;
                    }
                    AssignTarget::Multi(exprs)
                        if exprs.iter().any(|e| {
                            matches!(&e.kind, ExprKind::Ident(n) if n == target_name)
                        }) =>
                    {
                        return true;
                    }
                    AssignTarget::StructFields(fs)
                        if fs.iter().any(|(_, b)| b == target_name) =>
                    {
                        return true;
                    }
                    _ => {}
                },
                StmtKind::Expr(Expr {
                    kind:
                        ExprKind::If {
                            then_branch,
                            elsifs,
                            else_branch,
                            ..
                        },
                    ..
                }) => {
                    if Self::stmts_assign_var(then_branch, target_name)
                        || elsifs
                            .iter()
                            .any(|(_, b)| Self::stmts_assign_var(b, target_name))
                        || else_branch
                            .as_ref()
                            .is_some_and(|b| Self::stmts_assign_var(b, target_name))
                    {
                        return true;
                    }
                }
                StmtKind::Expr(Expr {
                    kind: ExprKind::Match { arms, .. },
                    ..
                }) => {
                    if arms
                        .iter()
                        .any(|a| Self::stmts_assign_var(&a.body, target_name))
                    {
                        return true;
                    }
                }
                StmtKind::While { body, .. }
                | StmtKind::For { body, .. }
                | StmtKind::Defer(body)
                | StmtKind::Proof(body)
                    if Self::stmts_assign_var(body, target_name) =>
                {
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    fn infer_for_elem_ty(&self, iter: &Expr, iter_ty: &Ty) -> Ty {
        if matches!(iter.kind, ExprKind::Range { .. }) {
            return Ty::Int64;
        }
        match iter_ty.base_ty() {
            Ty::Array(t) | Ty::FixedArray(t, _) | Ty::SimdVec(t, _) => (**t).clone(),
            Ty::BitOnesIter => Ty::UInt64,
            Ty::Str | Ty::String | Ty::Bytes => Ty::UInt8,
            Ty::Map(k, v) => Ty::Tuple(vec![(**k).clone(), (**v).clone()]),
            Ty::Struct { name, .. } => {
                if let Some(args) = self
                    .trait_impl_args
                    .get(&(name.clone(), "Iterator".to_string()))
                {
                    if let Some(t) = args.first() {
                        return t.clone();
                    }
                }
                if let Some(args) = self
                    .trait_impl_args
                    .get(&(name.clone(), "Enumerable".to_string()))
                {
                    if let Some(t) = args.first() {
                        return t.clone();
                    }
                }
                if let Some(sig) = self.methods.get(&(name.clone(), "next!".to_string())) {
                    if let Ty::Option(inner) = sig.ret.base_ty() {
                        return (**inner).clone();
                    }
                }
                if let Some(iter_sig) = self.methods.get(&(name.clone(), "iter".to_string())) {
                    if let Ty::Struct {
                        name: iter_struct, ..
                    } = iter_sig.ret.base_ty()
                    {
                        if let Some(args) = self
                            .trait_impl_args
                            .get(&(iter_struct.clone(), "Iterator".to_string()))
                        {
                            if let Some(t) = args.first() {
                                return t.clone();
                            }
                        }
                        if let Some(next_sig) =
                            self.methods.get(&(iter_struct.clone(), "next!".to_string()))
                        {
                            if let Ty::Option(inner) = next_sig.ret.base_ty() {
                                return (**inner).clone();
                            }
                        }
                    }
                }
                Ty::Unknown
            }
            _ => Ty::Unknown,
        }
    }

    fn stmts_always_diverge(stmts: &[Stmt]) -> bool {
        stmts.iter().any(|s| {
            matches!(
                s.kind,
                StmtKind::Return { guard: None, .. }
                    | StmtKind::Break { guard: None }
                    | StmtKind::Next { guard: None }
            )
        })
    }

    fn stmts_always_return(stmts: &[Stmt]) -> bool {
        stmts
            .iter()
            .any(|s| matches!(s.kind, StmtKind::Return { guard: None, .. }))
    }

    fn stmts_always_exit_loop(stmts: &[Stmt]) -> bool {
        for s in stmts {
            match s.kind {
                StmtKind::Return { guard: None, .. } | StmtKind::Break { guard: None } => {
                    return true;
                }
                StmtKind::Next { guard: None } => return false,
                _ => {}
            }
        }
        false
    }

    fn is_nil_expr(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Nil => true,
            ExprKind::Ident(n) if n == "None" => true,
            ExprKind::Path { base, member } => {
                matches!(&base.kind, ExprKind::Ident(b) if b == "Option") && member == "None"
            }
            _ => false,
        }
    }

    fn extract_option_predicate(expr: &Expr) -> Option<(&str, bool)> {
        // Matches `x.some?` / `x.is_some?` (true) or `x.none?` / `x.is_none?` (false),
        // either as a FieldAccess or a 0-arg Call on a FieldAccess.
        let fa = match &expr.kind {
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => Some((base.as_ref(), field.as_str())),
            ExprKind::Call {
                callee,
                args,
                block: None,
                ..
            } if args.is_empty() => match &callee.kind {
                ExprKind::FieldAccess {
                    base,
                    field,
                    safe_nav: false,
                } => Some((base.as_ref(), field.as_str())),
                _ => None,
            },
            _ => None,
        }?;
        if let ExprKind::Ident(name) = &fa.0.kind {
            match fa.1 {
                "some?" | "is_some?" => Some((name.as_str(), true)),
                "none?" | "is_none?" => Some((name.as_str(), false)),
                _ => None,
            }
        } else {
            None
        }
    }

    fn extract_narrowings_when_true(expr: &Expr) -> Vec<String> {
        let mut out = Vec::new();
        match &expr.kind {
            ExprKind::Binary {
                op: BinOp::Ne,
                left,
                right,
            } => {
                if let ExprKind::Ident(name) = &left.kind {
                    if Self::is_nil_expr(right) {
                        out.push(name.clone());
                    }
                } else if let ExprKind::Ident(name) = &right.kind {
                    if Self::is_nil_expr(left) {
                        out.push(name.clone());
                    }
                }
            }
            ExprKind::Binary {
                op: BinOp::And,
                left,
                right,
            } => {
                out.extend(Self::extract_narrowings_when_true(left));
                out.extend(Self::extract_narrowings_when_true(right));
            }
            ExprKind::Unary {
                op: UnaryOp::Not,
                expr: inner,
            } => {
                out.extend(Self::extract_narrowings_when_false(inner));
            }
            _ => {
                if let Some((name, true)) = Self::extract_option_predicate(expr) {
                    out.push(name.to_string());
                }
            }
        }
        out
    }

    fn extract_narrowings_when_false(expr: &Expr) -> Vec<String> {
        let mut out = Vec::new();
        match &expr.kind {
            ExprKind::Binary {
                op: BinOp::Eq,
                left,
                right,
            } => {
                if let ExprKind::Ident(name) = &left.kind {
                    if Self::is_nil_expr(right) {
                        out.push(name.clone());
                    }
                } else if let ExprKind::Ident(name) = &right.kind {
                    if Self::is_nil_expr(left) {
                        out.push(name.clone());
                    }
                }
            }
            ExprKind::Binary {
                op: BinOp::Or,
                left,
                right,
            } => {
                out.extend(Self::extract_narrowings_when_false(left));
                out.extend(Self::extract_narrowings_when_false(right));
            }
            ExprKind::Unary {
                op: UnaryOp::Not,
                expr: inner,
            } => {
                out.extend(Self::extract_narrowings_when_true(inner));
            }
            _ => {
                if let Some((name, false)) = Self::extract_option_predicate(expr) {
                    out.push(name.to_string());
                }
            }
        }
        out
    }

    fn narrow_var_to_inner(env: &mut HashMap<String, VarInfo>, name: &str) {
        if let Some(info) = env.get_mut(name) {
            if let Ty::Option(inner) = info.ty.clone() {
                if info.original_option_ty.is_none() {
                    info.original_option_ty = Some(info.ty.clone());
                }
                info.ty = *inner;
            }
        }
    }

    fn check_field_access_uses(&mut self, field: &str, is_write: bool, span: Span, ctx: &FnCtx) {
        if let Some(st_name) = &ctx.self_struct {
            if let Some(st) = self.structs.get(st_name) {
                if !st.field_map.contains_key(field) {
                    self.errors.push(Diagnostic::new(
                        format!("unknown field `@{field}` on struct `{st_name}`"),
                        span,
                    ));
                }
            }
        }
        if let Some(uses) = &ctx.uses_clause {
            match uses.get(field) {
                None => {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "cannot access `@{field}` because method declares explicit `uses(...)` clause without `@{field}`"
                        ),
                        span,
                    ));
                }
                Some(false) if is_write => {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "cannot mutate `@{field}`: declared read-only in `uses(...)`; use `uses(mut @{field})`"
                        ),
                        span,
                    ));
                }
                _ => {}
            }
        }
    }

    fn check_expr_with_expected(
        &mut self,
        expr: &Expr,
        expected: Option<&Ty>,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> (Ty, Origin) {
        if self.depth >= MAX_TYPECK_DEPTH {
            if !self.depth_exceeded {
                self.depth_exceeded = true;
                self.errors.push(Diagnostic::new(
                    format!("maximum nesting depth ({MAX_TYPECK_DEPTH}) exceeded during type checking"),
                    expr.span,
                ));
            }
            return (Ty::Unknown, Origin::LocalOwned);
        }
        self.depth += 1;
        let res = self.check_expr_with_expected_inner(expr, expected, env, ctx);
        self.depth -= 1;
        res
    }

    fn check_expr_with_expected_inner(
        &mut self,
        expr: &Expr,
        expected: Option<&Ty>,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> (Ty, Origin) {
        if let ExprKind::Lambda {
            params,
            param_types,
            ret_ty,
            body,
            block_body,
        } = &expr.kind
        {
            return self.check_lambda(
                params,
                param_types,
                ret_ty.as_ref(),
                body,
                block_body.as_deref(),
                expected,
                env,
                ctx,
            );
        }
        // Allow 0-arg function name `my_thunk` where `Fn() -> R` is expected!
        if let Some(Ty::Fn {
            params: exp_params, ..
        }) = expected.map(Ty::base_ty)
        {
            if exp_params.is_empty() {
                if let ExprKind::Ident(name) = &expr.kind {
                    if !env.contains_key(name) {
                        if let Some(sig) = self.functions.get(name) {
                            if sig.params.is_empty() {
                                return (
                                    Ty::Fn {
                                        params: Vec::new(),
                                        ret: Box::new(sig.ret.clone()),
                                    },
                                    Origin::StaticLit,
                                );
                            }
                        }
                    }
                } else if let ExprKind::FieldAccess { base, field, .. } = &expr.kind {
                    let mod_name = match &base.kind {
                        ExprKind::Ident(bname) if !env.contains_key(bname) => {
                            self.import_aliases.get(bname).cloned().or_else(|| {
                                if self
                                    .module_pub_fns
                                    .contains_key(&(bname.clone(), field.clone()))
                                {
                                    Some(bname.clone())
                                } else {
                                    None
                                }
                            })
                        }
                        _ => Self::extract_dotted_ident(base)
                            .and_then(|d| self.import_aliases.get(&d).cloned()),
                    };
                    if let Some(m) = mod_name {
                        if let Some(sig) = self.module_pub_fns.get(&(m, field.clone())) {
                            if sig.params.is_empty() {
                                return (
                                    Ty::Fn {
                                        params: Vec::new(),
                                        ret: Box::new(sig.ret.clone()),
                                    },
                                    Origin::StaticLit,
                                );
                            }
                        }
                    }
                }
            }
        }
        // Propagate expected `Array[Fn(...)]` element type into array literal elements!
        if let (ExprKind::ArrayLit(elems), Some(Ty::Array(exp_elem))) =
            (&expr.kind, expected.map(Ty::base_ty))
        {
            if matches!(exp_elem.base_ty(), Ty::Fn { .. }) {
                if self.no_alloc {
                    self.errors.push(Diagnostic::new(
                        "dynamic array literal `[...]` allocates on the heap, which is forbidden in a `no_alloc` module; use `FixedArray`",
                        expr.span,
                    ));
                }
                for e in elems {
                    let (t, _) = self.check_expr_with_expected(e, Some(exp_elem), env, ctx);
                    if !t.can_coerce_to(exp_elem) {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "type mismatch in array literal: expected `{exp_elem:?}`, found `{t:?}`"
                            ),
                            e.span,
                        ));
                    }
                }
                return (Ty::Array(exp_elem.clone()), Origin::LocalOwned);
            }
        }
        self.check_expr(expr, env, ctx)
    }

    #[allow(clippy::too_many_arguments)]
    fn check_lambda(
        &mut self,
        params: &[String],
        param_types: &[Option<TypeExpr>],
        ret_ty: Option<&TypeExpr>,
        body: &Expr,
        block_body: Option<&[Stmt]>,
        expected: Option<&Ty>,
        outer_env: &HashMap<String, VarInfo>,
        _outer_ctx: &FnCtx,
    ) -> (Ty, Origin) {
        let (exp_params, exp_ret): (Option<&[Ty]>, Option<&Ty>) = match expected.map(Ty::base_ty) {
            Some(Ty::Fn {
                params: ep,
                ret: er,
            }) => (Some(ep.as_slice()), Some(er.as_ref())),
            _ => (None, None),
        };

        let mut resolved_params = Vec::with_capacity(params.len());
        let mut inner_env: HashMap<String, VarInfo> = HashMap::new();
        for (i, pname) in params.iter().enumerate() {
            let pty = param_types
                .get(i)
                .and_then(|o| o.as_ref())
                .map(|te| self.resolve_type(te))
                .or_else(|| exp_params.and_then(|ep| ep.get(i).cloned()))
                .unwrap_or(Ty::Unknown);
            inner_env.insert(pname.clone(), VarInfo::new(pty.clone(), Origin::Param));
            resolved_params.push(pty);
        }

        // Detect attempts to capture outer local variables (lambdas compile to zero-alloc fn ptrs)
        let mut bound: HashSet<String> = params.iter().cloned().collect();
        let mut captured: Vec<(String, Span)> = Vec::new();
        if let Some(stmts) = block_body {
            Self::find_captured_in_stmts(stmts, &mut bound, outer_env, &mut captured);
        } else {
            Self::find_captured_in_expr(body, &bound, outer_env, &mut captured);
        }
        for (cname, cspan) in captured {
            self.errors.push(Diagnostic::new(
                format!(
                    "cannot capture local variable `{cname}` inside a `Fn` lambda (lambdas compile to zero-allocation function pointers; pass context explicitly as a parameter)"
                ),
                cspan,
            ));
        }

        let declared_ret = ret_ty
            .map(|r| self.resolve_type(r))
            .or_else(|| exp_ret.cloned())
            .unwrap_or(Ty::Unknown);
        let lambda_ctx = FnCtx {
            self_struct: None,
            ret_ty: declared_ret.clone(),
            in_loop: false,
            uses_clause: None,
        };

        let inferred_ret = if let Some(stmts) = block_body {
            let mut tail_ty = Ty::Unit;
            let len = stmts.len();
            for (idx, s) in stmts.iter().enumerate() {
                let is_tail = idx + 1 == len;
                if is_tail {
                    if let StmtKind::Expr(e) = &s.kind {
                        let exp = if matches!(declared_ret, Ty::Unit | Ty::Unknown) {
                            None
                        } else {
                            Some(&declared_ret)
                        };
                        let (t, orig) =
                            self.check_expr_with_expected(e, exp, &mut inner_env, &lambda_ctx);
                        if !matches!(lambda_ctx.ret_ty, Ty::Unit) {
                            self.check_return_safety(&t, orig, e.span, &lambda_ctx);
                        }
                        tail_ty = t;
                        continue;
                    }
                }
                self.check_stmt(s, &mut inner_env, &lambda_ctx, is_tail);
            }
            if matches!(declared_ret, Ty::Unknown) {
                tail_ty
            } else {
                declared_ret
            }
        } else {
            let exp = if matches!(declared_ret, Ty::Unit | Ty::Unknown) {
                None
            } else {
                Some(&declared_ret)
            };
            let (t, orig) = self.check_expr_with_expected(body, exp, &mut inner_env, &lambda_ctx);
            if !matches!(lambda_ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                self.check_return_safety(&t, orig, body.span, &lambda_ctx);
            }
            if matches!(declared_ret, Ty::Unknown) {
                t
            } else {
                declared_ret
            }
        };

        (
            Ty::Fn {
                params: resolved_params,
                ret: Box::new(inferred_ret),
            },
            Origin::StaticLit,
        )
    }

    fn find_captured_in_stmts(
        stmts: &[Stmt],
        bound: &mut HashSet<String>,
        outer_env: &HashMap<String, VarInfo>,
        out: &mut Vec<(String, Span)>,
    ) {
        for s in stmts {
            match &s.kind {
                StmtKind::Expr(e) => Self::find_captured_in_expr(e, bound, outer_env, out),
                StmtKind::TypedLet { name, value, .. } => {
                    Self::find_captured_in_expr(value, bound, outer_env, out);
                    bound.insert(name.clone());
                }
                StmtKind::Assign { target, op, value } => {
                    Self::find_captured_in_expr(value, bound, outer_env, out);
                    match target {
                        AssignTarget::Expr(Expr {
                            kind: ExprKind::Ident(n),
                            span,
                        }) => {
                            if *op == AssignOp::Assign && !bound.contains(n) && !outer_env.contains_key(n) {
                                bound.insert(n.clone());
                            } else if !bound.contains(n) && outer_env.contains_key(n) {
                                out.push((n.clone(), *span));
                            }
                        }
                        AssignTarget::Expr(e) => Self::find_captured_in_expr(e, bound, outer_env, out),
                        AssignTarget::Tuple(names) => {
                            for n in names {
                                bound.insert(n.clone());
                            }
                        }
                        AssignTarget::Multi(exprs) => {
                            for e in exprs {
                                Self::find_captured_in_expr(e, bound, outer_env, out);
                            }
                        }
                        AssignTarget::StructFields(fields) => {
                            for (_, b) in fields {
                                bound.insert(b.clone());
                            }
                        }
                    }
                }
                StmtKind::Return { value, guard } => {
                    if let Some(v) = value {
                        Self::find_captured_in_expr(v, bound, outer_env, out);
                    }
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        Self::find_captured_in_expr(c, bound, outer_env, out);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        Self::find_captured_in_expr(c, bound, outer_env, out);
                    }
                }
                StmtKind::While { cond, body, .. } => {
                    Self::find_captured_in_expr(cond, bound, outer_env, out);
                    let mut inner = bound.clone();
                    Self::find_captured_in_stmts(body, &mut inner, outer_env, out);
                }
                StmtKind::For {
                    pattern,
                    iter,
                    body,
                } => {
                    Self::find_captured_in_expr(iter, bound, outer_env, out);
                    let mut inner = bound.clone();
                    Self::collect_pattern_names(pattern, &mut inner);
                    Self::find_captured_in_stmts(body, &mut inner, outer_env, out);
                }
                StmtKind::Defer(body) | StmtKind::Proof(body) => {
                    let mut inner = bound.clone();
                    Self::find_captured_in_stmts(body, &mut inner, outer_env, out);
                }
            }
        }
    }

    fn collect_pattern_names(pat: &Pattern, out: &mut HashSet<String>) {
        match pat {
            Pattern::Ident(n) => {
                out.insert(n.clone());
            }
            Pattern::Tuple(ps) | Pattern::Or(ps) => {
                for p in ps {
                    Self::collect_pattern_names(p, out);
                }
            }
            Pattern::Variant { args, .. } => {
                for p in args {
                    Self::collect_pattern_names(p, out);
                }
            }
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
        }
    }

    fn find_captured_in_expr(
        expr: &Expr,
        bound: &HashSet<String>,
        outer_env: &HashMap<String, VarInfo>,
        out: &mut Vec<(String, Span)>,
    ) {
        match &expr.kind {
            ExprKind::Ident(n) => {
                if !bound.contains(n)
                    && outer_env.contains_key(n)
                    && !out.iter().any(|(existing, _)| existing == n)
                {
                    out.push((n.clone(), expr.span));
                }
            }
            ExprKind::FieldRef(f) => {
                let tagged = format!("@{f}");
                if outer_env.contains_key("self") && !out.iter().any(|(e, _)| e == &tagged) {
                    out.push((tagged, expr.span));
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        Self::find_captured_in_expr(e, bound, outer_env, out);
                    }
                }
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                for e in es {
                    Self::find_captured_in_expr(e, bound, outer_env, out);
                }
            }
            ExprKind::Unary { expr: e, .. } | ExprKind::Spread(e) => {
                Self::find_captured_in_expr(e, bound, outer_env, out);
            }
            ExprKind::Binary { left, right, .. } => {
                Self::find_captured_in_expr(left, bound, outer_env, out);
                Self::find_captured_in_expr(right, bound, outer_env, out);
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    Self::find_captured_in_expr(s, bound, outer_env, out);
                }
                if let Some(e) = end {
                    Self::find_captured_in_expr(e, bound, outer_env, out);
                }
            }
            ExprKind::Path { base, .. } | ExprKind::FieldAccess { base, .. } => {
                Self::find_captured_in_expr(base, bound, outer_env, out);
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                Self::find_captured_in_expr(callee, bound, outer_env, out);
                for a in args {
                    Self::find_captured_in_expr(&a.value, bound, outer_env, out);
                }
                if let Some(b) = block {
                    let mut inner = bound.clone();
                    for p in &b.params {
                        inner.insert(p.clone());
                    }
                    Self::find_captured_in_stmts(&b.body, &mut inner, outer_env, out);
                }
            }
            ExprKind::Index { base, index } => {
                Self::find_captured_in_expr(base, bound, outer_env, out);
                Self::find_captured_in_expr(index, bound, outer_env, out);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let mut tbound = bound.clone();
                match cond.as_ref() {
                    IfCond::Expr(e) => Self::find_captured_in_expr(e, bound, outer_env, out),
                    IfCond::Binding { pattern, value } => {
                        Self::find_captured_in_expr(value, bound, outer_env, out);
                        Self::collect_pattern_names(pattern, &mut tbound);
                    }
                }
                Self::find_captured_in_stmts(then_branch, &mut tbound, outer_env, out);
                for (c, b) in elsifs {
                    let mut eb = bound.clone();
                    match c {
                        IfCond::Expr(e) => Self::find_captured_in_expr(e, bound, outer_env, out),
                        IfCond::Binding { pattern, value } => {
                            Self::find_captured_in_expr(value, bound, outer_env, out);
                            Self::collect_pattern_names(pattern, &mut eb);
                        }
                    }
                    Self::find_captured_in_stmts(b, &mut eb, outer_env, out);
                }
                if let Some(eb) = else_branch {
                    let mut b = bound.clone();
                    Self::find_captured_in_stmts(eb, &mut b, outer_env, out);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                Self::find_captured_in_expr(scrutinee, bound, outer_env, out);
                for arm in arms {
                    let mut ab = bound.clone();
                    Self::collect_pattern_names(&arm.pattern, &mut ab);
                    Self::find_captured_in_stmts(&arm.body, &mut ab, outer_env, out);
                }
            }
            ExprKind::OrControl { expr: e, fallback } => {
                Self::find_captured_in_expr(e, bound, outer_env, out);
                match fallback {
                    OrFallback::Return(Some(fe)) | OrFallback::Expr(fe) => {
                        Self::find_captured_in_expr(fe, bound, outer_env, out);
                    }
                    OrFallback::Block(stmts) => {
                        let mut b = bound.clone();
                        Self::find_captured_in_stmts(stmts, &mut b, outer_env, out);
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
                let mut inner = bound.clone();
                for p in params {
                    inner.insert(p.clone());
                }
                if let Some(stmts) = block_body {
                    Self::find_captured_in_stmts(stmts, &mut inner, outer_env, out);
                } else {
                    Self::find_captured_in_expr(body, &inner, outer_env, out);
                }
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                let mut b = bound.clone();
                Self::find_captured_in_stmts(body, &mut b, outer_env, out);
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    let mut b = bound.clone();
                    Self::find_captured_in_stmts(&arm.body, &mut b, outer_env, out);
                }
                let mut b = bound.clone();
                Self::find_captured_in_stmts(fallback, &mut b, outer_env, out);
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                for arm in arms {
                    let mut b = bound.clone();
                    Self::find_captured_in_stmts(&arm.body, &mut b, outer_env, out);
                }
                let mut b = bound.clone();
                Self::find_captured_in_stmts(fallback, &mut b, outer_env, out);
            }
            ExprKind::Forall { var, domain, body } => {
                Self::find_captured_in_expr(domain, bound, outer_env, out);
                let mut inner = bound.clone();
                inner.insert(var.clone());
                Self::find_captured_in_expr(body, &inner, outer_env, out);
            }
            ExprKind::StructUpdate { base, updates } => {
                Self::find_captured_in_expr(base, bound, outer_env, out);
                for (_, e) in updates {
                    Self::find_captured_in_expr(e, bound, outer_env, out);
                }
            }
            ExprKind::MapLit(pairs) => {
                for (k, v) in pairs {
                    Self::find_captured_in_expr(k, bound, outer_env, out);
                    Self::find_captured_in_expr(v, bound, outer_env, out);
                }
            }
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::Nil
            | ExprKind::StringLit(_)
            | ExprKind::Symbol(_) => {}
            ExprKind::MethodRef { receiver, .. } => {
                Self::find_captured_in_expr(receiver, bound, outer_env, out);
            }
        }
    }

    fn check_expr(
        &mut self,
        expr: &Expr,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> (Ty, Origin) {
        match &expr.kind {
            ExprKind::IntLit(raw) => (Self::parse_int_lit_ty(raw), Origin::StaticLit),
            ExprKind::FloatLit(raw) => (Self::parse_float_lit_ty(raw), Origin::StaticLit),
            ExprKind::CharLit(_) => (Ty::Char, Origin::StaticLit),
            ExprKind::BoolLit(_) => (Ty::Bool, Origin::StaticLit),
            ExprKind::Nil => (Ty::Option(Box::new(Ty::Unknown)), Origin::StaticLit),
            ExprKind::StringLit(_) => (Ty::String, Origin::StaticLit),
            ExprKind::Symbol(_) => (Ty::Str, Origin::StaticLit),
            ExprKind::InterpolatedString(parts) => {
                if self.no_alloc {
                    self.errors.push(Diagnostic::new(
                        "string interpolation allocates dynamic memory, which is forbidden in a `no_alloc` module",
                        expr.span,
                    ));
                }
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.check_expr(e, env, ctx);
                    }
                }
                (Ty::String, Origin::LocalOwned)
            }
            ExprKind::Ident(name) => {
                if let Some(info) = env.get(name).cloned() {
                    if info.moved {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "use of moved value `{name}` (ownership was already transferred via `take`)"
                            ),
                            expr.span,
                        ));
                    }
                    (info.ty, info.origin)
                } else if let Some(cty) = self.consts.get(name) {
                    (cty.clone(), Origin::StaticLit)
                } else if let Some(st) = self.structs.get(name) {
                    (
                        Ty::Struct {
                            name: st.name.clone(),
                            is_view: st.is_view,
                        },
                        Origin::StaticLit,
                    )
                } else if name == "None" {
                    (Ty::Option(Box::new(Ty::Unknown)), Origin::StaticLit)
                } else if self.enums.contains_key(name) {
                    (Ty::Enum(name.clone()), Origin::StaticLit)
                } else if let Some(sig) = ctx
                    .self_struct
                    .as_ref()
                    .and_then(|s| self.methods.get(&(s.clone(), name.clone())))
                {
                    if sig.params.is_empty() {
                        (sig.ret.clone(), Origin::StaticLit)
                    } else {
                        (
                            Ty::Fn {
                                params: sig.params.iter().map(|(_, _, t)| t.clone()).collect(),
                                ret: Box::new(sig.ret.clone()),
                            },
                            Origin::StaticLit,
                        )
                    }
                } else if let Some(sig) = self.functions.get(name) {
                    if sig.params.is_empty() {
                        (sig.ret.clone(), Origin::StaticLit)
                    } else {
                        (
                            Ty::Fn {
                                params: sig.params.iter().map(|(_, _, t)| t.clone()).collect(),
                                ret: Box::new(sig.ret.clone()),
                            },
                            Origin::StaticLit,
                        )
                    }
                } else {
                    (Ty::Unknown, Origin::StaticLit)
                }
            }
            ExprKind::FieldRef(field) => {
                self.check_field_access_uses(field, false, expr.span, ctx);
                let ty = ctx
                    .self_struct
                    .as_ref()
                    .and_then(|s| self.structs.get(s))
                    .and_then(|st| st.field_map.get(field))
                    .cloned()
                    .unwrap_or(Ty::Unknown);
                (ty, Origin::Param)
            }
            ExprKind::ArrayLit(elems) => {
                if self.no_alloc {
                    self.errors.push(Diagnostic::new(
                        "dynamic array literal `[...]` allocates on the heap, which is forbidden in a `no_alloc` module; use `FixedArray`",
                        expr.span,
                    ));
                }
                let mut elem_ty = Ty::Unknown;
                for e in elems {
                    let t = if let ExprKind::Spread(inner) = &e.kind {
                        let (inner_ty, _) = self.check_expr(inner, env, ctx);
                        match inner_ty.base_ty() {
                            Ty::Array(et) | Ty::FixedArray(et, _) => (**et).clone(),
                            Ty::Unknown | Ty::TypeParam(_) => Ty::Unknown,
                            other => {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "cannot spread non-array type `{other:?}` inside array literal"
                                    ),
                                    e.span,
                                ));
                                Ty::Unknown
                            }
                        }
                    } else {
                        self.check_expr(e, env, ctx).0
                    };
                    if t.contains_view() {
                        self.errors.push(Diagnostic::new(
                            "cannot store second-class view inside dynamic `Array` (MVS rule: views never escape into heap containers)",
                            e.span,
                        ));
                    }
                    if matches!(elem_ty, Ty::Unknown) {
                        elem_ty = t;
                    } else if !t.can_coerce_to(&elem_ty) {
                        // Heterogeneous structs (e.g. `[take btn, take lbl]` -> `Array[any Widget]`)
                        // widen to `Ty::Unknown` rather than rejecting trait-object arrays.
                        if matches!(
                            (elem_ty.base_ty(), t.base_ty()),
                            (Ty::Struct { .. }, Ty::Struct { .. })
                        ) {
                            elem_ty = Ty::Unknown;
                        } else {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "type mismatch in array literal: expected `{elem_ty:?}`, found `{t:?}`"
                                ),
                                e.span,
                            ));
                        }
                    }
                }
                (Ty::Array(Box::new(elem_ty)), Origin::LocalOwned)
            }
            ExprKind::Tuple(elems) => {
                let mut tys = Vec::new();
                let mut origin = Origin::StaticLit;
                for e in elems {
                    let (t, o) = self.check_expr(e, env, ctx);
                    if o == Origin::LocalOwned {
                        origin = Origin::LocalOwned;
                    } else if o == Origin::Param && origin == Origin::StaticLit {
                        origin = Origin::Param;
                    }
                    tys.push(t);
                }
                (Ty::Tuple(tys), origin)
            }
            ExprKind::Unary { op, expr: inner } => {
                match op {
                    UnaryOp::Take => {
                        let (ty, _) = self.check_expr(inner, env, ctx);
                        if let ExprKind::Ident(name) = &inner.kind {
                            if let Some(v) = env.get_mut(name) {
                                if !v.ty.is_copy() {
                                    v.moved = true;
                                    v.moved_span = Some(expr.span);
                                }
                            }
                        }
                        (ty, Origin::LocalOwned)
                    }
                    UnaryOp::Mut => {
                        if let Some(root_field) = Self::extract_root_field_ref(inner) {
                            self.check_field_access_uses(root_field, true, expr.span, ctx);
                        } else {
                            let mut cur = inner.as_ref();
                            while let ExprKind::FieldAccess { base, .. }
                            | ExprKind::Index { base, .. } = &cur.kind
                            {
                                cur = base;
                            }
                            if let ExprKind::Ident(root) = &cur.kind {
                                if !env.contains_key(root) {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "cannot pass undeclared variable `{root}` as `mut` argument"
                                        ),
                                        inner.span,
                                    ));
                                }
                            }
                        }
                        self.check_expr(inner, env, ctx)
                    }
                    UnaryOp::Not => {
                        let (ty, _) = self.check_expr(inner, env, ctx);
                        let tb = ty.base_ty();
                        if let Ty::SimdVec(elem, n) = tb {
                            if !matches!(elem.base_ty(), Ty::Bool) && !elem.is_unresolved() {
                                self.errors.push(Diagnostic::new(
                                    format!("cannot apply `!` to `{ty:?}` (expected `Bool` or SIMD bool mask)"),
                                    expr.span,
                                ));
                            }
                            (Ty::SimdVec(Box::new(Ty::Bool), *n), Origin::StaticLit)
                        } else {
                            if !matches!(tb, Ty::Bool) && !ty.is_unresolved() {
                                self.errors.push(Diagnostic::new(
                                    format!("cannot apply `!` to `{ty:?}` (expected `Bool`)"),
                                    expr.span,
                                ));
                            }
                            (Ty::Bool, Origin::StaticLit)
                        }
                    }
                    UnaryOp::Neg => {
                        let (ty, _) = self.check_expr(inner, env, ctx);
                        let tb = ty.base_ty();
                        let ok = ty.is_unresolved()
                            || ty.is_int()
                            || ty.is_float()
                            || matches!(tb, Ty::SimdVec(e, _) if e.is_int() || e.is_float() || e.is_unresolved());
                        if !ok {
                            self.errors.push(Diagnostic::new(
                                format!("cannot apply unary `-` to non-numeric type `{ty:?}`"),
                                expr.span,
                            ));
                        }
                        (ty, Origin::StaticLit)
                    }
                    UnaryOp::Try => {
                        let (ty, origin) = self.check_expr(inner, env, ctx);
                        let unwrapped = match ty {
                            Ty::Result(ok, _) => *ok,
                            Ty::Option(val) => *val,
                            other => other,
                        };
                        (unwrapped, origin)
                    }
                }
            }
            ExprKind::Binary { op, left, right } => {
                let (lt, lo) = self.check_expr(left, env, ctx);
                let (rt, ro) = match op {
                    BinOp::And | BinOp::Implies => {
                        let narrows = Self::extract_narrowings_when_true(left);
                        if narrows.is_empty() {
                            self.check_expr(right, env, ctx)
                        } else {
                            let mut r_env = env.clone();
                            for name in narrows {
                                Self::narrow_var_to_inner(&mut r_env, &name);
                            }
                            let res = self.check_expr(right, &mut r_env, ctx);
                            Self::propagate_moves(env, &r_env);
                            res
                        }
                    }
                    BinOp::Or => {
                        let narrows = Self::extract_narrowings_when_false(left);
                        if narrows.is_empty() {
                            self.check_expr(right, env, ctx)
                        } else {
                            let mut r_env = env.clone();
                            for name in narrows {
                                Self::narrow_var_to_inner(&mut r_env, &name);
                            }
                            let res = self.check_expr(right, &mut r_env, ctx);
                            Self::propagate_moves(env, &r_env);
                            res
                        }
                    }
                    _ => self.check_expr(right, env, ctx),
                };
                if *op == BinOp::In && !matches!(right.kind, ExprKind::Range { .. }) {
                    let rhs_ok = matches!(
                        rt.base_ty(),
                        Ty::Tuple(_)
                            | Ty::Array(_)
                            | Ty::FixedArray(_, _)
                            | Ty::Map(_, _)
                            | Ty::Str
                            | Ty::String
                            | Ty::Bytes
                            | Ty::Struct { .. }
                            | Ty::Trait(_)
                            | Ty::AnyTrait(_)
                            | Ty::TypeParam(_)
                            | Ty::Unknown
                    );
                    if !rhs_ok {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "right-hand side of `in` must be a Range, Tuple, Array, Map, Set, or Str; found `{rt:?}`"
                            ),
                            right.span,
                        ));
                    }
                }
                if self.no_alloc
                    && *op == BinOp::Add
                    && (matches!(lt.base_ty(), Ty::String | Ty::Str)
                        || matches!(rt.base_ty(), Ty::String | Ty::Str))
                {
                    self.errors.push(Diagnostic::new(
                        "string concatenation (`+`) allocates on the heap, which is forbidden in a `no_alloc` module",
                        expr.span,
                    ));
                }
                if *op == BinOp::Shl && matches!(lt.base_ty(), Ty::String) {
                    if self.no_alloc {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "operator `<<` on `{lt:?}` may allocate on the heap, which is forbidden in a `no_alloc` module"
                            ),
                            expr.span,
                        ));
                    }
                    self.check_string_receiver_mutable(left, "`<<`", expr.span, env, ctx);
                }
                let ty = match op {
                    BinOp::Eq
                    | BinOp::Ne
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge => {
                        if !Self::tys_comparable(&lt, &rt) {
                            let op_str = match op {
                                BinOp::Eq => "==",
                                BinOp::Ne => "!=",
                                BinOp::Lt => "<",
                                BinOp::Le => "<=",
                                BinOp::Gt => ">",
                                BinOp::Ge => ">=",
                                _ => "==",
                            };
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "cannot compare incompatible types `{lt:?}` and `{rt:?}` with `{op_str}`"
                                ),
                                expr.span,
                            ));
                        }
                        if let Ty::SimdVec(_, n) = lt.base_ty() {
                            Ty::SimdVec(Box::new(Ty::Bool), *n)
                        } else {
                            Ty::Bool
                        }
                    }
                    BinOp::In => Ty::Bool,
                    BinOp::And | BinOp::Or | BinOp::Implies => {
                        let op_str = match op {
                            BinOp::And => "&&",
                            BinOp::Or => "||",
                            _ => "==>",
                        };
                        if !matches!(lt.base_ty(), Ty::Bool) && !lt.is_unresolved() {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "left-hand side of `{op_str}` must be `Bool`, found `{lt:?}`"
                                ),
                                left.span,
                            ));
                        }
                        if !matches!(rt.base_ty(), Ty::Bool) && !rt.is_unresolved() {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "right-hand side of `{op_str}` must be `Bool`, found `{rt:?}`"
                                ),
                                right.span,
                            ));
                        }
                        Ty::Bool
                    }
                    BinOp::Coalesce => match lt {
                        Ty::Option(inner) => {
                            if matches!(inner.as_ref(), Ty::Unknown) {
                                rt
                            } else {
                                let opt_lt = Ty::Option(inner.clone());
                                if !rt.can_coerce_to(&inner) && !rt.can_coerce_to(&opt_lt) {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "type mismatch in `??` fallback: expected `{inner:?}`, found `{rt:?}`"
                                        ),
                                        right.span,
                                    ));
                                }
                                *inner
                            }
                        }
                        other => {
                            if !other.is_unresolved() {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "left-hand side of `??` must be an `Option[T]`, found `{other:?}`"
                                    ),
                                    left.span,
                                ));
                            }
                            other
                        }
                    },
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                        self.check_arith_binop(*op, &lt, &rt, expr.span)
                    }
                    BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr => {
                        self.check_bitwise_binop(*op, &lt, &rt, expr.span)
                    }
                };
                let orig = if *op == BinOp::Coalesce {
                    Self::merge_origin(lo, ro)
                } else {
                    Origin::StaticLit
                };
                (ty, orig)
            }
            ExprKind::Range { start, end, .. } => {
                let st = start.as_ref().map(|s| (self.check_expr(s, env, ctx).0, s.span));
                let et = end.as_ref().map(|e| (self.check_expr(e, env, ctx).0, e.span));
                let valid_bound = |t: &Ty| {
                    t.is_int() || matches!(t.base_ty(), Ty::Char) || t.is_unresolved()
                };
                if let Some((ref t, sp)) = st {
                    if !valid_bound(t) {
                        self.errors.push(Diagnostic::new(
                            format!("range start must be an integer or `Char`, found `{t:?}`"),
                            sp,
                        ));
                    }
                }
                if let Some((ref t, sp)) = et {
                    if !valid_bound(t) {
                        self.errors.push(Diagnostic::new(
                            format!("range end must be an integer or `Char`, found `{t:?}`"),
                            sp,
                        ));
                    }
                }
                if let (Some((ref s_ty, _)), Some((ref e_ty, _))) = (&st, &et) {
                    if !s_ty.is_unresolved()
                        && !e_ty.is_unresolved()
                        && valid_bound(s_ty)
                        && valid_bound(e_ty)
                        && s_ty.is_int() != e_ty.is_int()
                    {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "range bounds must have compatible types, found `{s_ty:?}` and `{e_ty:?}`"
                            ),
                            expr.span,
                        ));
                    }
                }
                (Ty::Unknown, Origin::StaticLit)
            }
            ExprKind::Path { base, member } => {
                if let ExprKind::Ident(bname) = &base.kind {
                    if !self.enums.contains_key(bname) {
                        if bname == "Option" && member == "None" {
                            return (Ty::Option(Box::new(Ty::Unknown)), Origin::StaticLit);
                        }
                        if matches!(member.as_str(), "MIN" | "MAX") {
                            match bname.as_str() {
                                "Int128" | "I128" => return (Ty::Int128, Origin::StaticLit),
                                "UInt128" | "U128" => return (Ty::UInt128, Origin::StaticLit),
                                "Int64" | "I64" | "Int" | "ISize" => {
                                    return (Ty::Int64, Origin::StaticLit)
                                }
                                "UInt64" | "U64" | "UInt" | "Size" | "USize" => {
                                    return (Ty::UInt64, Origin::StaticLit)
                                }
                                "Int32" | "I32" => return (Ty::Int32, Origin::StaticLit),
                                "UInt32" | "U32" => return (Ty::UInt32, Origin::StaticLit),
                                "Int16" | "I16" => return (Ty::Int16, Origin::StaticLit),
                                "UInt16" | "U16" => return (Ty::UInt16, Origin::StaticLit),
                                "Int8" | "I8" => return (Ty::Int8, Origin::StaticLit),
                                "UInt8" | "U8" | "Byte" => return (Ty::UInt8, Origin::StaticLit),
                                "Float64" | "F64" | "Float" => {
                                    return (Ty::Float64, Origin::StaticLit)
                                }
                                "Float32" | "F32" => return (Ty::Float32, Origin::StaticLit),
                                _ => {}
                            }
                        } else if matches!(
                            member.as_str(),
                            "INFINITY" | "NEG_INFINITY" | "NAN" | "EPSILON"
                        ) {
                            match bname.as_str() {
                                "Float64" | "F64" | "Float" => {
                                    return (Ty::Float64, Origin::StaticLit)
                                }
                                "Float32" | "F32" => return (Ty::Float32, Origin::StaticLit),
                                _ => {}
                            }
                        }
                    }
                }
                let (bty, _) = self.check_expr(base, env, ctx);
                if let Ty::Enum(ename) = &bty {
                    if let Some(variants) = self.enums.get(ename) {
                        if !variants.iter().any(|v| v == member)
                            && !self.methods.contains_key(&(ename.clone(), member.clone()))
                        {
                            self.errors.push(Diagnostic::new(
                                format!("unknown variant `{member}` for enum `{ename}`"),
                                expr.span,
                            ));
                        }
                    }
                }
                (bty, Origin::StaticLit)
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav,
            } => {
                let (ty, orig, sig) =
                    self.check_field_access(base, field, *safe_nav, expr.span, env, ctx);
                // Module-qualified function reference used as a first-class value (e.g. `handlers.index`)
                if let Some(s) = sig {
                    if !s.params.is_empty() {
                        let is_mod_ref = match &base.kind {
                            ExprKind::Ident(bname) => {
                                !env.contains_key(bname)
                                    && (self.import_aliases.contains_key(bname)
                                        || self
                                            .module_pub_fns
                                            .contains_key(&(bname.clone(), field.clone())))
                            }
                            _ => Self::extract_dotted_ident(base)
                                .is_some_and(|d| self.import_aliases.contains_key(&d)),
                        };
                        if is_mod_ref {
                            return (
                                Ty::Fn {
                                    params: s.params.iter().map(|(_, _, t)| t.clone()).collect(),
                                    ret: Box::new(s.ret.clone()),
                                },
                                Origin::StaticLit,
                            );
                        }
                    }
                }
                (ty, orig)
            }
            ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } => {
                if let Some(res) = self.try_check_factory_call(callee, args, expr.span, env, ctx) {
                    return res;
                }
                if let Some(res) =
                    self.try_check_testing_call(callee, args, block, expr.span, env, ctx)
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
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "cannot pass `mut {root}` more than once in the same call (mutable aliasing violates MVS exclusive mutability)"
                                        ),
                                        arg.span,
                                    ));
                                } else if borrow_roots.contains_key(&root) {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "cannot pass `mut {root}` while `{root}` is also borrowed in the same call (MVS rule)"
                                        ),
                                        arg.span,
                                    ));
                                } else if take_roots.contains_key(&root) {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "cannot pass `mut {root}` while `{root}` is also moved via `take` in the same call (MVS rule)"
                                        ),
                                        arg.span,
                                    ));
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
                                    && env.get(&root).is_some_and(|v| v.ty.is_copy());
                                if !is_copy {
                                    if mut_roots.contains_key(&root) {
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "cannot move `take {root}` while `{root}` is also passed as `mut` in the same call (MVS rule)"
                                            ),
                                            arg.span,
                                        ));
                                    } else if borrow_roots.contains_key(&root) {
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "cannot move `take {root}` while `{root}` is also borrowed in the same call (MVS rule)"
                                            ),
                                            arg.span,
                                        ));
                                    }
                                    take_roots.insert(root, arg.span);
                                }
                            }
                        }
                        _ => {
                            if let Some(root) = Self::extract_root_key(&arg.value) {
                                if mut_roots.contains_key(&root) {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "cannot borrow `{root}` while it is also passed as `mut {root}` in the same call (MVS rule)"
                                        ),
                                        arg.span,
                                    ));
                                } else if take_roots.contains_key(&root) {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "cannot borrow `{root}` while it is also moved via `take {root}` in the same call (MVS rule)"
                                        ),
                                        arg.span,
                                    ));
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
                            ret: *ret,
                            is_verified: false,
                            is_total: false,
                            is_view: false,
                            is_trusted: false,
                            is_delegate_stub: false,
                        });
                    }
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
                    let (t, o) =
                        self.check_expr_with_expected(&arg.value, expected_arg_ty.as_ref(), env, ctx);
                    arg_tys.push(t);
                    if o == Origin::LocalOwned {
                        arg_origin = Origin::LocalOwned;
                    } else if o == Origin::Param && arg_origin == Origin::StaticLit {
                        arg_origin = Origin::Param;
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
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "cannot move non-Copy `Drop` value `{vname}` out of borrowed parameter"
                                            ),
                                            arg.span,
                                        ));
                                    } else {
                                        info.moved = true;
                                        info.moved_span = Some(arg.span);
                                    }
                                }
                            } else if matches!(arg.value.kind, ExprKind::FieldRef(_)) {
                                self.errors.push(Diagnostic::new(
                                    "cannot move non-Copy `Drop` value out of struct field",
                                    arg.span,
                                ));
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
                                        if info.is_immutable_param
                                            && (matches!(info.ty.base_ty(), Ty::String)
                                                || matches!(arg_ty.base_ty(), Ty::String))
                                        {
                                            self.errors.push(Diagnostic::new(
                                                format!(
                                                    "cannot pass immutable parameter `{root}` as `mut` (MVS rule: declare parameter as `mut {root}`)"
                                                ),
                                                arg.span,
                                            ));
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
                                                self.errors.push(Diagnostic::new(
                                                    format!(
                                                        "cannot pass `{root}` to multiple `mut` parameters in the same call (MVS exclusive mutability)"
                                                    ),
                                                    arg.span,
                                                ));
                                            } else if sig_borrow_roots.contains_key(&root) {
                                                self.errors.push(Diagnostic::new(
                                                    format!(
                                                        "cannot pass `{root}` as `mut` while `{root}` is also borrowed in the same call (MVS rule)"
                                                    ),
                                                    arg.span,
                                                ));
                                            }
                                            sig_mut_roots.insert(root, arg.span);
                                        }
                                        ParamMode::Take => {
                                            if !root.starts_with('@') {
                                                if let Some(info) = env.get_mut(&root) {
                                                    if !info.ty.is_copy() {
                                                        info.moved = true;
                                                        info.moved_span = Some(arg.span);
                                                    }
                                                }
                                            }
                                        }
                                        _ => {
                                            if sig_mut_roots.contains_key(&root) {
                                                self.errors.push(Diagnostic::new(
                                                    format!(
                                                        "cannot borrow `{root}` while it is also passed to a `mut` parameter in the same call (MVS rule)"
                                                    ),
                                                    arg.span,
                                                ));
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
                        self.infer_generic_subst(sig, eff_args, &arg_tys, &mut generic_subst, expr.span);
                        self.check_generic_bounds(generics, &generic_subst, &sig.name, expr.span);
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
                            self.check_struct_ctor_args(st, eff_args, &arg_tys, expr.span);
                        }
                    } else if generic_subst.is_empty() {
                        self.check_call_args(sig, eff_args, &arg_tys, expr.span);
                    } else {
                        let mut inst_sig = sig.clone();
                        for (_, _, pty) in &mut inst_sig.params {
                            *pty = pty.subst(&generic_subst);
                        }
                        inst_sig.ret = inst_sig.ret.subst(&generic_subst);
                        self.check_call_args(&inst_sig, eff_args, &arg_tys, expr.span);
                    }
                } else if let Some(st) = &ctor_struct_info {
                    if !eff_args.is_empty() && eff_args.iter().any(|a| a.name.is_some()) {
                        self.check_struct_ctor_args(st, eff_args, &arg_tys, expr.span);
                    }
                }

                if !block_used_as_fn_arg {
                    if let Some(blk) = block {
                        let mut inner = env.clone();
                        for p in &blk.params {
                            inner.insert(p.clone(), VarInfo::new(Ty::Unknown, Origin::Param));
                        }
                        let blk_ctx = FnCtx {
                            in_loop: true,
                            ..ctx.clone()
                        };
                        for s in &blk.body {
                            self.check_stmt(s, &mut inner, &blk_ctx, false);
                        }
                        self.check_loop_moved_outer_vars(env, &inner, &blk.body);
                        Self::propagate_moves(env, &inner);
                        Self::propagate_unnarrowings(env, &inner);
                    }
                }

                let ret_ty = match &callee.kind {
                    ExprKind::Ident(name) => {
                        if let Some(sig) = &call_sig {
                            if generic_subst.is_empty() {
                                sig.ret.clone()
                            } else {
                                sig.ret.subst(&generic_subst)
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
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "`assert` condition must be `Bool`, found `{first_arg_ty:?}`"
                                    ),
                                    args.first().map(|a| a.span).unwrap_or(expr.span),
                                ));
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
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "`Array.filled` expects 2 arguments `(n, val)`, found {}",
                                            args.len()
                                        ),
                                        expr.span,
                                    ));
                                    ctor_ty
                                } else {
                                    let n_ty = &arg_tys[0];
                                    if !matches!(n_ty.base_ty(), Ty::Int64 | Ty::UInt64)
                                        && !n_ty.is_unresolved()
                                    {
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "`Array.filled` length must be `Int64` or `UInt64`, found `{n_ty:?}`"
                                            ),
                                            args[0].span,
                                        ));
                                    }
                                    let val_ty = &arg_tys[1];
                                    let effective_elem = if elem_ty.is_unresolved() {
                                        val_ty.clone()
                                    } else {
                                        if !val_ty.can_coerce_to(elem_ty) {
                                            self.errors.push(Diagnostic::new(
                                                format!(
                                                    "`Array.filled` value type mismatch: expected `{elem_ty:?}`, found `{val_ty:?}`"
                                                ),
                                                args[1].span,
                                            ));
                                        }
                                        (**elem_ty).clone()
                                    };
                                    if !effective_elem.is_unresolved()
                                        && self.is_droppable_ty(&effective_elem)
                                    {
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "`Array.filled` requires a copyable (non-droppable) element type, found `{effective_elem:?}`"
                                            ),
                                            args[1].span,
                                        ));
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
                    ExprKind::FieldAccess { field, .. } if field == "extend_bytes!" => {
                        if args.len() != 1 {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "`Array[UInt8].extend_bytes!` expects 1 argument, found {}",
                                    args.len()
                                ),
                                expr.span,
                            ));
                        } else {
                            let src_ty = &arg_tys[0];
                            if !matches!(src_ty.base_ty(), Ty::Str | Ty::String | Ty::Bytes)
                                && !src_ty.is_unresolved()
                            {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "`Array[UInt8].extend_bytes!` expects `StrView`, `String`, or `Bytes`, found `{src_ty:?}`"
                                    ),
                                    args[0].span,
                                ));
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
                };

                let res_origin = if ret_ty.is_copy() && !ret_ty.is_view() {
                    Origin::StaticLit
                } else if ret_ty.is_view() || matches!(ret_ty, Ty::Unknown) {
                    arg_origin
                } else {
                    Origin::LocalOwned
                };
                (ret_ty, res_origin)
            }
            ExprKind::Index { base, index } => {
                let (bty, borigin) = self.check_expr(base, env, ctx);
                let (ity, _) = self.check_expr(index, env, ctx);
                let is_range = matches!(index.kind, ExprKind::Range { .. });
                if !is_range {
                    match bty.base_ty() {
                        Ty::Array(_)
                        | Ty::FixedArray(_, _)
                        | Ty::GpuSlice(_)
                        | Ty::Bytes
                        | Ty::Str
                        | Ty::String
                        | Ty::SimdVec(_, _) => {
                            if !ity.is_int() && !ity.is_unresolved() {
                                self.errors.push(Diagnostic::new(
                                    format!("index must be an integer, found `{ity:?}`"),
                                    index.span,
                                ));
                            }
                        }
                        Ty::Map(k, _) if !Self::tys_comparable(&ity, k) => {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "map index type mismatch: expected `{k:?}`, found `{ity:?}`"
                                ),
                                index.span,
                            ));
                        }
                        _ => {}
                    }
                }
                let ty = match bty.base_ty().clone() {
                    Ty::Bytes if is_range => Ty::Bytes,
                    Ty::Bytes => Ty::UInt8,
                    Ty::Str | Ty::String if is_range => Ty::Str,
                    Ty::Str | Ty::String => Ty::UInt8,
                    Ty::Array(elem)
                    | Ty::FixedArray(elem, _)
                    | Ty::GpuSlice(elem)
                    | Ty::Pool(elem)
                    | Ty::SimdVec(elem, _) => *elem,
                    Ty::Map(_, val) => Ty::Option(val),
                    _ => Ty::Unknown,
                };
                let res_origin = if ty.is_copy() && !ty.is_view() {
                    Origin::StaticLit
                } else {
                    borigin
                };
                (ty, res_origin)
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let mut then_env;
                let mut fallthrough_env = env.clone();
                match cond.as_ref() {
                    IfCond::Expr(e) => {
                        let (cty, _) = self.check_expr(e, env, ctx);
                        self.check_bool_cond(&cty, e.span, "`if` condition");
                        then_env = env.clone();
                        for name in Self::extract_narrowings_when_true(e) {
                            Self::narrow_var_to_inner(&mut then_env, &name);
                        }
                        for name in Self::extract_narrowings_when_false(e) {
                            Self::narrow_var_to_inner(&mut fallthrough_env, &name);
                        }
                    }
                    IfCond::Binding { pattern, value } => {
                        let (vty, vorig) = self.check_expr(value, env, ctx);
                        let bound_ty = match vty {
                            Ty::Option(v) => *v,
                            Ty::Result(ok, _) => *ok,
                            other => other,
                        };
                        then_env = env.clone();
                        self.check_pattern(pattern, &bound_ty, value.span, &mut then_env, ctx);
                        self.bind_pattern(pattern, &bound_ty, vorig, &mut then_env, false);
                    }
                }
                let mut res_ty = Ty::Unit;
                let mut res_orig = Origin::StaticLit;
                let mut all_diverge = else_branch.is_some();

                let then_diverges = Self::stmts_always_diverge(then_branch);
                if !then_diverges {
                    all_diverge = false;
                }
                for (idx, s) in then_branch.iter().enumerate() {
                    let last = idx + 1 == then_branch.len();
                    if last {
                        if let StmtKind::Expr(e) = &s.kind {
                            let (t, o) = self.check_expr(e, &mut then_env, ctx);
                            if !then_diverges {
                                res_ty = t;
                                res_orig = o;
                            }
                            continue;
                        }
                    }
                    self.check_stmt(s, &mut then_env, ctx, false);
                }
                if !Self::stmts_always_return(then_branch) {
                    Self::propagate_unnarrowings(env, &then_env);
                    Self::propagate_moves(env, &then_env);
                }

                for (c, b) in elsifs {
                    let mut e_env = fallthrough_env.clone();
                    match c {
                        IfCond::Expr(e) => {
                            let (cty, _) = self.check_expr(e, &mut fallthrough_env, ctx);
                            self.check_bool_cond(&cty, e.span, "`elsif` condition");
                            e_env = fallthrough_env.clone();
                            for name in Self::extract_narrowings_when_true(e) {
                                Self::narrow_var_to_inner(&mut e_env, &name);
                            }
                            for name in Self::extract_narrowings_when_false(e) {
                                Self::narrow_var_to_inner(&mut fallthrough_env, &name);
                            }
                        }
                        IfCond::Binding { pattern, value } => {
                            let (vty, vorig) = self.check_expr(value, &mut e_env, ctx);
                            let bound_ty = match vty {
                                Ty::Option(v) => *v,
                                Ty::Result(ok, _) => *ok,
                                other => other,
                            };
                            self.check_pattern(pattern, &bound_ty, value.span, &mut e_env, ctx);
                            self.bind_pattern(pattern, &bound_ty, vorig, &mut e_env, false);
                        }
                    }
                    let b_diverges = Self::stmts_always_diverge(b);
                    if !b_diverges {
                        all_diverge = false;
                    }
                    for (idx, s) in b.iter().enumerate() {
                        let last = idx + 1 == b.len();
                        if last {
                            if let StmtKind::Expr(e) = &s.kind {
                                let (t, o) = self.check_expr(e, &mut e_env, ctx);
                                if !b_diverges {
                                    if matches!(res_ty, Ty::Unit | Ty::Unknown) {
                                        res_ty = t;
                                    } else if matches!(res_ty.base_ty(), Ty::String)
                                        && matches!(t.base_ty(), Ty::Str)
                                    {
                                        res_ty = Ty::Str;
                                    } else if !matches!(t, Ty::Unit | Ty::Unknown)
                                        && !t.can_coerce_to(&res_ty)
                                        && !res_ty.can_coerce_to(&t)
                                    {
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "type mismatch between `if`/`elsif` branches: expected `{res_ty:?}`, found `{t:?}`"
                                            ),
                                            e.span,
                                        ));
                                    }
                                    res_orig = Self::merge_origin(res_orig, o);
                                }
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut e_env, ctx, false);
                    }
                    if !Self::stmts_always_return(b) {
                        Self::propagate_unnarrowings(env, &e_env);
                        Self::propagate_moves(env, &e_env);
                    }
                }
                if let Some(eb) = else_branch {
                    let mut e_env = fallthrough_env;
                    let eb_diverges = Self::stmts_always_diverge(eb);
                    if !eb_diverges {
                        all_diverge = false;
                    }
                    for (idx, s) in eb.iter().enumerate() {
                        let last = idx + 1 == eb.len();
                        if last {
                            if let StmtKind::Expr(e) = &s.kind {
                                let (t, o) = self.check_expr(e, &mut e_env, ctx);
                                if !eb_diverges {
                                    if matches!(res_ty, Ty::Unit | Ty::Unknown) {
                                        res_ty = t;
                                    } else if matches!(res_ty.base_ty(), Ty::String)
                                        && matches!(t.base_ty(), Ty::Str)
                                    {
                                        res_ty = Ty::Str;
                                    } else if !matches!(t, Ty::Unit | Ty::Unknown)
                                        && !t.can_coerce_to(&res_ty)
                                        && !res_ty.can_coerce_to(&t)
                                    {
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "type mismatch between `if` and `else` branches: expected `{res_ty:?}`, found `{t:?}`"
                                            ),
                                            e.span,
                                        ));
                                    }
                                    res_orig = Self::merge_origin(res_orig, o);
                                }
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut e_env, ctx, false);
                    }
                    if !Self::stmts_always_return(eb) {
                        Self::propagate_unnarrowings(env, &e_env);
                        Self::propagate_moves(env, &e_env);
                    }
                }
                if all_diverge {
                    (Ty::Unknown, Origin::StaticLit)
                } else if else_branch.is_none() {
                    (Ty::Unit, Origin::StaticLit)
                } else {
                    (res_ty, res_orig)
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                let (sty, sorig) = self.check_expr(scrutinee, env, ctx);
                self.check_match_exhaustiveness(&sty, arms, expr.span);
                let mut res_ty = Ty::Unknown;
                let mut res_orig = Origin::StaticLit;
                let mut all_diverge = !arms.is_empty();
                for arm in arms {
                    let mut a_env = env.clone();
                    self.check_pattern(&arm.pattern, &sty, arm.span, &mut a_env, ctx);
                    self.bind_pattern(&arm.pattern, &sty, sorig, &mut a_env, true);
                    let arm_diverges = Self::stmts_always_diverge(&arm.body);
                    if !arm_diverges {
                        all_diverge = false;
                    }
                    for (idx, s) in arm.body.iter().enumerate() {
                        if idx + 1 == arm.body.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                let (t, o) = self.check_expr(e, &mut a_env, ctx);
                                if !arm_diverges {
                                    if matches!(res_ty, Ty::Unknown | Ty::Unit) {
                                        res_ty = t;
                                    } else if matches!(res_ty.base_ty(), Ty::String)
                                        && matches!(t.base_ty(), Ty::Str)
                                    {
                                        res_ty = Ty::Str;
                                    } else if !matches!(t, Ty::Unknown | Ty::Unit)
                                        && !t.can_coerce_to(&res_ty)
                                        && !res_ty.can_coerce_to(&t)
                                    {
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "type mismatch between `match` arms: expected `{res_ty:?}`, found `{t:?}`"
                                            ),
                                            e.span,
                                        ));
                                    }
                                    res_orig = Self::merge_origin(res_orig, o);
                                }
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut a_env, ctx, false);
                    }
                    if !arm_diverges {
                        Self::propagate_unnarrowings(env, &a_env);
                        Self::propagate_moves(env, &a_env);
                    }
                }
                if all_diverge {
                    (Ty::Unknown, Origin::StaticLit)
                } else {
                    (res_ty, res_orig)
                }
            }
            ExprKind::OrControl { expr: inner, fallback } => {
                let (ty, orig) = self.check_expr(inner, env, ctx);
                let unwrapped = match ty {
                    Ty::Option(v) => *v,
                    Ty::Result(ok, _) => *ok,
                    other => other,
                };
                let mut fallback_val_ty: Option<Ty> = None;
                let mut res_orig = orig;
                match fallback {
                    OrFallback::Return(Some(e)) => {
                        let (rty, rorig) = self.check_expr(e, env, ctx);
                        self.check_return_safety(&rty, rorig, e.span, ctx);
                    }
                    OrFallback::Expr(e) => {
                        let (ety, eorig) = self.check_expr(e, env, ctx);
                        fallback_val_ty = Some(ety);
                        res_orig = Self::merge_origin(res_orig, eorig);
                    }
                    OrFallback::Block(stmts) => {
                        let mut blk_env = env.clone();
                        let diverges = Self::stmts_always_diverge(stmts);
                        let mut blk_ty = Ty::Unit;
                        let mut blk_orig = Origin::StaticLit;
                        for (idx, s) in stmts.iter().enumerate() {
                            let last = idx + 1 == stmts.len();
                            if last {
                                if let StmtKind::Expr(e) = &s.kind {
                                    let (t, o) = self.check_expr(e, &mut blk_env, ctx);
                                    blk_ty = t;
                                    blk_orig = o;
                                    continue;
                                }
                            }
                            self.check_stmt(s, &mut blk_env, ctx, false);
                        }
                        if !diverges {
                            fallback_val_ty = Some(blk_ty);
                            res_orig = Self::merge_origin(res_orig, blk_orig);
                            Self::propagate_unnarrowings(env, &blk_env);
                            Self::propagate_moves(env, &blk_env);
                        }
                    }
                    OrFallback::Next | OrFallback::Break => {
                        if !ctx.in_loop {
                            let kw = if matches!(fallback, OrFallback::Break) {
                                "break"
                            } else {
                                "next"
                            };
                            self.errors.push(Diagnostic::new(
                                format!("cannot use `{kw}` outside of a loop"),
                                expr.span,
                            ));
                        }
                    }
                    OrFallback::Return(None) => {
                        if !matches!(ctx.ret_ty, Ty::Unit | Ty::Unknown) {
                            self.errors.push(Diagnostic::new(
                                format!("missing return value: expected `{:?}`", ctx.ret_ty),
                                expr.span,
                            ));
                        }
                    }
                }
                let res_ty = if matches!(unwrapped, Ty::Unknown) {
                    fallback_val_ty.unwrap_or(Ty::Unknown)
                } else {
                    unwrapped
                };
                (res_ty, res_orig)
            }
            ExprKind::Lambda {
                params,
                param_types,
                ret_ty,
                body,
                block_body,
            } => self.check_lambda(
                params,
                param_types,
                ret_ty.as_ref(),
                body,
                block_body.as_deref(),
                None,
                env,
                ctx,
            ),
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                let mut inner = env.clone();
                let mut res = (Ty::Unit, Origin::StaticLit);
                let diverges = Self::stmts_always_diverge(body);
                for (idx, s) in body.iter().enumerate() {
                    if idx + 1 == body.len() {
                        if let StmtKind::Expr(e) = &s.kind {
                            res = self.check_expr(e, &mut inner, ctx);
                            continue;
                        }
                    }
                    self.check_stmt(s, &mut inner, ctx, false);
                }
                if !diverges {
                    Self::propagate_unnarrowings(env, &inner);
                    Self::propagate_moves(env, &inner);
                }
                if diverges {
                    (Ty::Unknown, Origin::StaticLit)
                } else {
                    res
                }
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                let mut merged_ty = Ty::Unknown;
                let mut merged_orig = Origin::StaticLit;
                for arm in arms {
                    for feat in &arm.features {
                        if cpu_feature_bit(&arm.arch, feat).is_none() {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "unknown CPU feature `{feat}` for architecture `{}` in `dispatch cpu`",
                                    arm.arch
                                ),
                                arm.span,
                            ));
                        }
                    }
                    let mut inner = env.clone();
                    let mut arm_res = (Ty::Unit, Origin::StaticLit);
                    for (idx, s) in arm.body.iter().enumerate() {
                        if idx + 1 == arm.body.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                arm_res = self.check_expr(e, &mut inner, ctx);
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut inner, ctx, false);
                    }
                    if matches!(merged_ty, Ty::Unknown) && !matches!(arm_res.0, Ty::Unknown) {
                        merged_ty = arm_res.0;
                    }
                    merged_orig = Self::merge_origin(merged_orig, arm_res.1);
                }
                if !fallback.is_empty() {
                    let mut inner = env.clone();
                    let mut fb_res = (Ty::Unit, Origin::StaticLit);
                    for (idx, s) in fallback.iter().enumerate() {
                        if idx + 1 == fallback.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                fb_res = self.check_expr(e, &mut inner, ctx);
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut inner, ctx, false);
                    }
                    if matches!(merged_ty, Ty::Unknown) && !matches!(fb_res.0, Ty::Unknown) {
                        merged_ty = fb_res.0;
                    }
                    merged_orig = Self::merge_origin(merged_orig, fb_res.1);
                } else if matches!(merged_ty, Ty::Unknown) {
                    merged_ty = Ty::Unit;
                }
                (merged_ty, merged_orig)
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                let mut merged_ty = Ty::Unknown;
                let mut merged_orig = Origin::StaticLit;
                for arm in arms {
                    for cap in &arm.capabilities {
                        let lc = cap.trim().to_ascii_lowercase();
                        if matches!(
                            lc.as_str(),
                            "cuda" | "rocm" | "hip" | "intel" | "sycl" | "level_zero" | "nvidia" | "amd"
                        ) {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "`dispatch gpu` is strictly vendor-neutral: do not match vendor `{cap}`; dispatch on hardware capabilities such as `matrix_bf16`, `fp8`, `fp4`, `subgroup_shuffle`, or `hardware_gpu`"
                                ),
                                arm.span,
                            ));
                        } else if gpu_capability_bit(cap).is_none() {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "unknown GPU capability `{cap}` in `dispatch gpu` (supported: f16, bf16, fp8, fp4, f64, matrix_f16, matrix_bf16, matrix_fp8, matrix_fp4, subgroup_shuffle, async_copy, graph_capture, hardware_gpu, shared_mem, atomics_f32)"
                                ),
                                arm.span,
                            ));
                        }
                    }
                    let mut inner = env.clone();
                    let mut arm_res = (Ty::Unit, Origin::StaticLit);
                    for (idx, s) in arm.body.iter().enumerate() {
                        if idx + 1 == arm.body.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                arm_res = self.check_expr(e, &mut inner, ctx);
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut inner, ctx, false);
                    }
                    if matches!(merged_ty, Ty::Unknown) && !matches!(arm_res.0, Ty::Unknown) {
                        merged_ty = arm_res.0;
                    }
                    merged_orig = Self::merge_origin(merged_orig, arm_res.1);
                }
                if !fallback.is_empty() {
                    let mut inner = env.clone();
                    let mut fb_res = (Ty::Unit, Origin::StaticLit);
                    for (idx, s) in fallback.iter().enumerate() {
                        if idx + 1 == fallback.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                fb_res = self.check_expr(e, &mut inner, ctx);
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut inner, ctx, false);
                    }
                    if matches!(merged_ty, Ty::Unknown) && !matches!(fb_res.0, Ty::Unknown) {
                        merged_ty = fb_res.0;
                    }
                    merged_orig = Self::merge_origin(merged_orig, fb_res.1);
                } else if matches!(merged_ty, Ty::Unknown) {
                    merged_ty = Ty::Unit;
                }
                (merged_ty, merged_orig)
            }
            ExprKind::Forall { var, domain, body } => {
                self.check_expr(domain, env, ctx);
                let mut inner = env.clone();
                inner.insert(var.clone(), VarInfo::new(Ty::UInt64, Origin::Param));
                self.check_expr(body, &mut inner, ctx);
                (Ty::Bool, Origin::StaticLit)
            }
            ExprKind::StructUpdate { base, updates } => {
                let (bty, borig) = self.check_expr(base, env, ctx);
                match bty.base_ty() {
                    Ty::Struct { name, is_view } => {
                        let st_opt = self.structs.get(name).cloned();
                        let mut upd_orig = borig;
                        for (fname, fexpr) in updates {
                            let (vty, vorig) = self.check_expr(fexpr, env, ctx);
                            upd_orig = Self::merge_origin(upd_orig, vorig);
                            if let Some(st) = &st_opt {
                                match st.field_map.get(fname) {
                                    None => {
                                        self.errors.push(Diagnostic::new(
                                            format!(
                                                "unknown field `{fname}` in struct update for `{name}`"
                                            ),
                                            fexpr.span,
                                        ));
                                    }
                                    Some(expected_ty) => {
                                        if !vty.can_coerce_to(expected_ty) {
                                            self.errors.push(Diagnostic::new(
                                                format!(
                                                    "type mismatch for field `{fname}` in struct update for `{name}`: expected `{expected_ty:?}`, found `{vty:?}`"
                                                ),
                                                fexpr.span,
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        let final_orig = if *is_view {
                            upd_orig
                        } else {
                            Origin::LocalOwned
                        };
                        (
                            Ty::Struct {
                                name: name.clone(),
                                is_view: *is_view,
                            },
                            final_orig,
                        )
                    }
                    Ty::Unknown | Ty::TypeParam(_) => {
                        for (_, v) in updates {
                            self.check_expr(v, env, ctx);
                        }
                        (bty, Origin::LocalOwned)
                    }
                    other => {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "struct update `with` requires a struct base, found `{other:?}`"
                            ),
                            base.span,
                        ));
                        for (_, v) in updates {
                            self.check_expr(v, env, ctx);
                        }
                        (bty, Origin::LocalOwned)
                    }
                }
            }
            ExprKind::MapLit(entries) => {
                if self.no_alloc {
                    self.errors.push(Diagnostic::new(
                        "map literal `{ ... => ... }` allocates on the heap, which is forbidden in a `no_alloc` module",
                        expr.span,
                    ));
                }
                let mut key_ty = Ty::Unknown;
                let mut val_ty = Ty::Unknown;
                for (k, v) in entries {
                    let (kt, _) = self.check_expr(k, env, ctx);
                    let (vt, _) = self.check_expr(v, env, ctx);
                    if kt.contains_view() {
                        self.errors.push(Diagnostic::new(
                            "cannot store second-class view as key inside dynamic `Map` (MVS rule: views never escape into heap containers)",
                            k.span,
                        ));
                    }
                    if vt.contains_view() {
                        self.errors.push(Diagnostic::new(
                            "cannot store second-class view as value inside dynamic `Map` (MVS rule: views never escape into heap containers)",
                            v.span,
                        ));
                    }
                    if matches!(key_ty, Ty::Unknown) {
                        key_ty = kt;
                    } else if !kt.can_coerce_to(&key_ty) {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "type mismatch in map literal key: expected `{key_ty:?}`, found `{kt:?}`"
                            ),
                            k.span,
                        ));
                    }
                    if matches!(val_ty, Ty::Unknown) {
                        val_ty = vt;
                    } else if !vt.can_coerce_to(&val_ty) {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "type mismatch in map literal value: expected `{val_ty:?}`, found `{vt:?}`"
                            ),
                            v.span,
                        ));
                    }
                }
                (
                    Ty::Map(Box::new(key_ty), Box::new(val_ty)),
                    Origin::LocalOwned,
                )
            }
            ExprKind::Yield(args) => {
                for a in args {
                    self.check_expr(a, env, ctx);
                }
                (Ty::Unknown, Origin::LocalOwned)
            }
            ExprKind::Spread(inner) => {
                let (inner_ty, _) = self.check_expr(inner, env, ctx);
                let elem = match inner_ty.base_ty() {
                    Ty::Array(t) | Ty::FixedArray(t, _) => (**t).clone(),
                    _ => Ty::Unknown,
                };
                (elem, Origin::LocalOwned)
            }
            ExprKind::MethodRef { .. } => {
                self.errors.push(Diagnostic::new(
                    "`Type#method` method references can only be used as targets in `allow(...)`, `expect_call(...)`, `expect_no_call(...)`, or `spy(...)`",
                    expr.span,
                ));
                (Ty::Unknown, Origin::StaticLit)
            }
        }
    }

    fn check_field_access(
        &mut self,
        base: &Expr,
        field: &str,
        safe_nav: bool,
        span: Span,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> (Ty, Origin, Option<FnSig>) {
        if let Some(res) = self.try_check_factory_field_access(base, field, span) {
            return res;
        }
        if let ExprKind::Ident(bname) = &base.kind {
            if !env.contains_key(bname) {
                if bname == "StringBuf" {
                    self.errors.push(Diagnostic::new(
                        "StringBuf has been removed; use mutable String (`mut s = String.new` or `String.with_capacity(...)`)",
                        span,
                    ));
                    return (Ty::String, Origin::LocalOwned, None);
                }
                if self.no_alloc {
                    if matches!(
                        bname.as_str(),
                        "Array" | "String" | "Map" | "Hash" | "Pool" | "Shared"
                    ) && matches!(field, "new" | "with_capacity" | "filled")
                    {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "`{bname}.{field}` allocates on the heap, which is forbidden in a `no_alloc` module"
                            ),
                            span,
                        ));
                    } else if (bname == "Math" && field == "fmt_f64")
                        || (bname == "Env" && matches!(field, "arg" | "get"))
                        || (bname == "Ffi"
                            && matches!(field, "from_cstr" | "string_from_ptr" | "alloc"))
                        || (bname == "Gpu" && matches!(field, "device_name" | "backend_name"))
                        || (bname == "File"
                            && matches!(
                                field,
                                "read" | "write" | "exists?" | "append" | "remove" | "size"
                            ))
                    {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "`{bname}.{field}` may allocate on the heap, which is forbidden in a `no_alloc` module"
                            ),
                            span,
                        ));
                    }
                }
                let static_builtin_ty: Option<(Ty, Option<FnSig>)> = match (bname.as_str(), field) {
                    (
                        "Math",
                        "sqrt" | "cbrt" | "sin" | "cos" | "tan" | "atan2" | "exp" | "ln"
                        | "log2" | "log10" | "pow" | "floor" | "ceil" | "round" | "abs"
                        | "fmod",
                    ) => Some((Ty::Float64, None)),
                    ("Math", "nan?" | "is_nan?" | "finite?" | "is_finite?") => {
                        Some((Ty::Bool, None))
                    }
                    ("Math", "fmt_f64") => Some((Ty::String, None)),
                    ("Bits", "popcount" | "clz" | "ctz" | "bswap64" | "rotl64" | "rotr64" | "bit_reverse64" | "pext64" | "pdep64") => {
                        Some((Ty::UInt64, None))
                    }
                    ("Bits", "bswap32" | "rotl32" | "rotr32" | "bit_reverse32" | "pext32" | "pdep32") => {
                        Some((Ty::UInt32, None))
                    }
                    ("Bits", "clmul64") => Some((Ty::UInt128, None)),
                    ("Cpu", "has_feature?" | "mask_matches?") => Some((Ty::Bool, None)),
                    ("Cpu", "feature_mask" | "cycles") => Some((Ty::UInt64, None)),
                    ("Cpu", "spin_hint") => Some((Ty::Unit, None)),
                    (
                        "gpu",
                        "id" | "global_id" | "global_id_x" | "global_id_y" | "global_id_z"
                        | "block_id" | "block_id_x" | "block_id_y" | "block_id_z"
                        | "thread_id" | "thread_id_x" | "thread_id_y" | "thread_id_z"
                        | "block_dim" | "block_dim_x" | "block_dim_y" | "block_dim_z"
                        | "grid_dim" | "grid_dim_x" | "grid_dim_y" | "grid_dim_z"
                        | "subgroup_size" | "lane_id",
                    ) => Some((Ty::Int64, None)),
                    ("gpu", "barrier!") => Some((Ty::Unit, None)),
                    ("gpu", "subgroup_reduce_sum" | "subgroup_reduce_max" | "subgroup_shuffle_xor") => {
                        Some((Ty::Float32, None))
                    }
                    ("gpu", "atomic_add_f32!") => Some((Ty::Float32, None)),
                    ("gpu", "atomic_add_u32!") => Some((Ty::UInt32, None)),
                    ("Gpu", "available?" | "has_capability?") => Some((Ty::Bool, None)),
                    ("Gpu", "device_count" | "subgroup_size" | "backend_kind") => {
                        Some((Ty::Int64, None))
                    }
                    ("Gpu", "capability_mask" | "vram_bytes") => Some((Ty::UInt64, None)),
                    ("Gpu", "device_name" | "backend_name") => Some((Ty::String, None)),
                    ("Gpu", "alloc_bytes" | "graph_begin") => Some((Ty::RawPtr, None)),
                    (
                        "Gpu",
                        "free!" | "sync!" | "copy_h2d!" | "copy_d2h!" | "copy_d2d!"
                        | "memset_zero!" | "launch" | "launch_grid" | "graph_end"
                        | "graph_replay!" | "graph_destroy!",
                    ) => Some((Ty::Unit, None)),
                    ("Gpu", "fp8_e4m3_from_f32") => Some((Ty::Float8E4M3, None)),
                    ("Gpu", "fp8_e4m3_to_f32" | "fp8_e5m2_to_f32" | "fp4_to_f32") => {
                        Some((Ty::Float32, None))
                    }
                    ("Gpu", "fp8_e5m2_from_f32") => Some((Ty::Float8E5M2, None)),
                    ("Gpu", "fp4_from_f32") => Some((Ty::Float4E2M1, None)),
                    ("Gpu", "fp4x2_pack") | ("Float4x2" | "FP4x2", "pack") => {
                        Some((Ty::Float4x2, None))
                    }
                    ("Gpu", "fp4x2_lo" | "fp4x2_hi") => Some((Ty::Float4E2M1, None)),
                    ("CryptoHw", "crc32c_u8" | "crc32c_u32" | "crc32c_u64") => {
                        Some((Ty::UInt32, None))
                    }
                    ("CryptoHw", "clmul64") => Some((Ty::UInt128, None)),
                    ("CryptoHw", "aes_enc_round" | "aes_enc_last" | "aes_dec_round" | "aes_dec_last") => {
                        Some((Ty::SimdVec(Box::new(Ty::UInt8), 16), None))
                    }
                    ("CryptoHw", "sha256_rnds2" | "sha256_msg1" | "sha256_msg2") => {
                        Some((Ty::SimdVec(Box::new(Ty::UInt32), 4), None))
                    }
                    (
                        "u8x16",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::UInt8), 16), None)),
                    (
                        "u8x32",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::UInt8), 32), None)),
                    (
                        "i8x16",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Int8), 16), None)),
                    (
                        "i32x4",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Int32), 4), None)),
                    (
                        "i32x8",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Int32), 8), None)),
                    (
                        "u32x4",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::UInt32), 4), None)),
                    (
                        "u64x2",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::UInt64), 2), None)),
                    (
                        "u64x4",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::UInt64), 4), None)),
                    (
                        "f16x8",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Float16), 8), None)),
                    (
                        "bf16x8",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::BFloat16), 8), None)),
                    (
                        "f32x4",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Float32), 4), None)),
                    (
                        "f32x8",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Float32), 8), None)),
                    (
                        "f64x2",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Float64), 2), None)),
                    (
                        "f64x4",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Float64), 4), None)),
                    (
                        "Simd",
                        "add_f64x4" | "sub_f64x4" | "mul_f64x4" | "fma_f64x4" | "min_f64x4"
                        | "max_f64x4",
                    ) => Some((Ty::FixedArray(Box::new(Ty::Float64), Some(4)), None)),
                    ("Simd", "dot_f64x4" | "hsum_f64x4") => Some((Ty::Float64, None)),
                    ("Simd", "add_f32x4" | "sub_f32x4" | "mul_f32x4" | "fma_f32x4") => {
                        Some((Ty::FixedArray(Box::new(Ty::Float32), Some(4)), None))
                    }
                    ("Simd", "dot_f32x4" | "hsum_f32x4") => Some((Ty::Float32, None)),
                    ("Simd", "add_i32x4" | "sub_i32x4" | "mul_i32x4") => {
                        Some((Ty::FixedArray(Box::new(Ty::Int32), Some(4)), None))
                    }
                    ("Simd", "hsum_i32x4") => Some((Ty::Int32, None)),
                    ("Simd", "add_u8x16" | "xor_u8x16" | "min_u8x16" | "max_u8x16") => {
                        Some((Ty::FixedArray(Box::new(Ty::UInt8), Some(16)), None))
                    }
                    ("Clock", "now_ms" | "monotonic_ns") => Some((Ty::Int64, None)),
                    ("Clock", "sleep_ms" | "sleep_ns") => Some((Ty::Unit, None)),
                    ("Env", "args_count") => Some((Ty::Int64, None)),
                    ("Env", "arg" | "get") => Some((Ty::String, None)),
                    ("Env", "has?") => Some((Ty::Bool, None)),
                    ("File", "read") => Some((Ty::String, None)),
                    ("File", "write" | "exists?" | "append" | "remove") => Some((Ty::Bool, None)),
                    ("File", "size") => Some((Ty::Int64, None)),
                    ("Ffi", "null" | "alloc" | "ptr_add") => Some((Ty::RawPtr, None)),
                    ("Ffi", "null?") => Some((Ty::Bool, None)),
                    ("Ffi", "from_cstr" | "string_from_ptr") => Some((Ty::String, None)),
                    ("Ffi", "bytes_from_ptr") => Some((Ty::Bytes, None)),
                    ("Ffi", "cstr_len") => Some((Ty::UInt64, None)),
                    ("Ffi", "free") => Some((Ty::Unit, None)),
                    ("Target", "os" | "arch" | "family") => Some((Ty::Str, None)),
                    ("Target", "is_unix?" | "is_windows?" | "is_wasm?") => Some((Ty::Bool, None)),
                    ("Mem", "volatile_read_u8") => Some((Ty::UInt8, None)),
                    ("Mem", "volatile_read_u16") => Some((Ty::UInt16, None)),
                    ("Mem", "volatile_read_u32") => Some((Ty::UInt32, None)),
                    ("Mem", "volatile_read_u64") => Some((Ty::UInt64, None)),
                    ("Mem", "read_f64") => Some((Ty::Float64, None)),
                    (
                        "Mem",
                        "volatile_write_u8"
                        | "volatile_write_u16"
                        | "volatile_write_u32"
                        | "volatile_write_u64"
                        | "write_f64"
                        | "volatile_zero"
                        | "compiler_fence"
                        | "memory_fence"
                        | "prefetch_read"
                        | "prefetch_write"
                        | "stream_store_u64"
                        | "stream_store_u128"
                        | "stream_copy!",
                    ) => Some((Ty::Unit, None)),
                    ("Mem", "size_of" | "align_of") => Some((Ty::UInt64, None)),
                    ("Mem", "addr_of") => Some((Ty::RawPtr, None)),
                    (
                        "Atomic",
                        "load_u128"
                        | "load_u128_acquire"
                        | "load_u128_relaxed"
                        | "exchange_u128",
                    ) => Some((Ty::UInt128, None)),
                    ("Atomic", "cas_u128") => Some((Ty::Bool, None)),
                    (
                        "Atomic",
                        "store_u128" | "store_u128_release" | "store_u128_relaxed",
                    ) => Some((Ty::Unit, None)),
                    (
                        "Atomic",
                        "load_i64"
                        | "load_i64_acquire"
                        | "load_i64_relaxed"
                        | "fetch_add_i64"
                        | "fetch_sub_i64"
                        | "exchange_i64",
                    ) => Some((Ty::Int64, None)),
                    (
                        "Atomic",
                        "load_u64"
                        | "load_u64_acquire"
                        | "load_u64_relaxed"
                        | "fetch_add_u64"
                        | "fetch_sub_u64"
                        | "exchange_u64",
                    ) => Some((Ty::UInt64, None)),
                    (
                        "Atomic",
                        "load_i32"
                        | "load_i32_acquire"
                        | "load_i32_relaxed"
                        | "fetch_add_i32"
                        | "fetch_sub_i32"
                        | "exchange_i32",
                    ) => Some((Ty::Int32, None)),
                    ("Atomic", "cas_i64" | "cas_u64" | "cas_i32") => Some((Ty::Bool, None)),
                    (
                        "Atomic",
                        "store_i64"
                        | "store_i64_release"
                        | "store_i64_relaxed"
                        | "store_u64"
                        | "store_u64_release"
                        | "store_u64_relaxed"
                        | "store_i32"
                        | "store_i32_release"
                        | "store_i32_relaxed"
                        | "fence_acquire"
                        | "fence_release"
                        | "fence_seq_cst",
                    ) => Some((Ty::Unit, None)),
                    _ => {
                        let resolved_mod = self.import_aliases.get(bname).cloned().or_else(|| {
                            let k = (bname.clone(), field.to_string());
                            if self.module_pub_fns.contains_key(&k)
                                || self.module_pub_consts.contains_key(&k)
                            {
                                Some(bname.clone())
                            } else {
                                None
                            }
                        });
                        resolved_mod
                            .and_then(|m| {
                                self.module_pub_fns
                                    .get(&(m.clone(), field.to_string()))
                                    .map(|sig| (sig.ret.clone(), Some(sig.clone())))
                                    .or_else(|| {
                                        self.module_pub_consts
                                            .get(&(m, field.to_string()))
                                            .map(|ty| (ty.clone(), None))
                                    })
                                    .or_else(|| {
                                        if self.enums.contains_key(field) {
                                            Some((Ty::Enum(field.to_string()), None))
                                        } else {
                                            self.structs.get(field).map(|st| {
                                                (
                                                    Ty::Struct {
                                                        name: st.name.clone(),
                                                        is_view: st.is_view,
                                                    },
                                                    None,
                                                )
                                            })
                                        }
                                    })
                            })
                            .or_else(|| {
                                self.methods
                                    .get(&(bname.clone(), field.to_string()))
                                    .map(|sig| (sig.ret.clone(), Some(sig.clone())))
                            })
                            .or_else(|| self.resolve_constructor_type(base, field).map(|t| (t, None)))
                    }
                };
                if let Some((ty, sig)) = static_builtin_ty {
                    let origin = if ty.is_copy() || ty.is_view() {
                        Origin::StaticLit
                    } else {
                        Origin::LocalOwned
                    };
                    return (ty, origin, sig);
                }
            }
        } else {
            if let Some(dotted) = Self::extract_dotted_ident(base) {
                let root = dotted.split('.').next().unwrap_or("");
                if !env.contains_key(root) {
                    if let Some(m) = self.import_aliases.get(&dotted).cloned() {
                        if let Some(sig) = self.module_pub_fns.get(&(m.clone(), field.to_string())) {
                            let ty = sig.ret.clone();
                            let origin = if ty.is_copy() || ty.is_view() {
                                Origin::StaticLit
                            } else {
                                Origin::LocalOwned
                            };
                            return (ty, origin, Some(sig.clone()));
                        }
                        if let Some(ty) = self.module_pub_consts.get(&(m, field.to_string())) {
                            let origin = if ty.is_copy() || ty.is_view() {
                                Origin::StaticLit
                            } else {
                                Origin::LocalOwned
                            };
                            return (ty.clone(), origin, None);
                        }
                    }
                }
            }
            if self.no_alloc {
                if let Some(root) = Self::extract_root_ident(base) {
                    if matches!(
                        root,
                        "Array" | "String" | "Map" | "Hash" | "Pool" | "Shared"
                    ) && matches!(field, "new" | "with_capacity" | "filled")
                    {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "`{root}.{field}` allocates on the heap, which is forbidden in a `no_alloc` module"
                            ),
                            span,
                        ));
                    }
                }
            }
            if let ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } = &base.kind
            {
                if !type_args.is_empty() && args.is_empty() && block.is_none() {
                    if let Some(bname) = Self::extract_type_expr_ident(callee) {
                        let static_ty = self
                            .methods
                            .get(&(bname.to_string(), field.to_string()))
                            .map(|sig| (sig.ret.clone(), Some(sig.clone())))
                            .or_else(|| {
                                self.resolve_constructor_type(base, field).map(|t| (t, None))
                            });
                        if let Some((ty, sig)) = static_ty {
                            let origin = if ty.is_copy() || ty.is_view() {
                                Origin::StaticLit
                            } else {
                                Origin::LocalOwned
                            };
                            return (ty, origin, sig);
                        }
                    }
                }
            }
            if matches!(base.kind, ExprKind::FieldAccess { .. } | ExprKind::Path { .. })
                && !Self::extract_root_ident(base).is_some_and(|r| env.contains_key(r))
            {
                if let Some(bname) = Self::extract_type_expr_ident(base) {
                    if self.structs.contains_key(bname) {
                        let static_ty = self
                            .methods
                            .get(&(bname.to_string(), field.to_string()))
                            .map(|sig| (sig.ret.clone(), Some(sig.clone())))
                            .or_else(|| {
                                self.resolve_constructor_type(base, field).map(|t| (t, None))
                            });
                        if let Some((ty, sig)) = static_ty {
                            let origin = if ty.is_copy() || ty.is_view() {
                                Origin::StaticLit
                            } else {
                                Origin::LocalOwned
                            };
                            return (ty, origin, sig);
                        }
                    }
                }
            }
        }

        let (bty, borigin) = self.check_expr(base, env, ctx);
        if let Some(res) = self.try_check_mock_or_expect_field_access(&bty, field, span) {
            return res;
        }
        if self.no_alloc {
            let allocates = match bty.base_ty() {
                Ty::Str => {
                    matches!(field, "to_string" | "clone" | "upcase" | "downcase" | "to_array")
                }
                Ty::String => matches!(
                    field,
                    "to_string"
                        | "clone"
                        | "upcase"
                        | "downcase"
                        | "to_array"
                        | "push!"
                        | "push_str!"
                        | "push_byte!"
                        | "push_char!"
                        | "clear!"
                        | "reserve!"
                        | "truncate!"
                ),
                Ty::Bytes => matches!(field, "to_array" | "to_string" | "clone"),
                Ty::Array(_) => matches!(
                    field,
                    "to_string"
                        | "clone"
                        | "push!"
                        | "append!"
                        | "insert!"
                        | "concat"
                        | "resize!"
                        | "extend_bytes!"
                        | "map"
                        | "flat_map"
                        | "select"
                        | "reject"
                        | "take"
                        | "drop"
                        | "to_a"
                ),
                Ty::Pool(_) => matches!(field, "insert!" | "new" | "clone"),
                Ty::Map(_, _) => matches!(field, "set!" | "keys" | "values" | "entries" | "clone"),
                _ => false,
            };
            if allocates {
                self.errors.push(Diagnostic::new(
                    format!("method `.{field}` may allocate on the heap, which is forbidden in a `no_alloc` module"),
                    span,
                ));
            }
        }
        let mut resolved_sig: Option<FnSig> = None;
        let mut inner_ty = match bty.base_ty() {
            Ty::Struct { name, .. } => self
                .structs
                .get(name)
                .and_then(|st| st.field_map.get(field))
                .cloned()
                .or_else(|| {
                    self.methods.get(&(name.clone(), field.to_string())).map(|s| {
                        resolved_sig = Some(s.clone());
                        s.ret.clone()
                    })
                })
                .unwrap_or(Ty::Unknown),
            Ty::Map(k, v) => {
                // Heterogeneous lookup: Map[String, V] accepts `StrView` (`Ty::Str`) as well as `String`!
                let lookup_k = if matches!(k.base_ty(), Ty::String) {
                    Ty::Str
                } else {
                    (**k).clone()
                };
                match field {
                    "get" | "remove!" | "delete!" => {
                        let ret = Ty::Option(v.clone());
                        resolved_sig = Some(Self::builtin_sig(
                            field,
                            vec![("key", lookup_k)],
                            ret.clone(),
                        ));
                        ret
                    }
                    "get_or" => {
                        let ret = (**v).clone();
                        resolved_sig = Some(Self::builtin_sig(
                            field,
                            vec![("key", lookup_k), ("fallback", ret.clone())],
                            ret.clone(),
                        ));
                        ret
                    }
                    "has?" | "contains?" => {
                        resolved_sig = Some(Self::builtin_sig(
                            field,
                            vec![("key", lookup_k)],
                            Ty::Bool,
                        ));
                        Ty::Bool
                    }
                    "empty?" | "is_empty?" => Ty::Bool,
                    "len" | "size" => Ty::Int64,
                    "set!" | "clear!" => Ty::Unit,
                    "keys" => Ty::Array(k.clone()),
                    "values" => Ty::Array(v.clone()),
                    "entries" => Ty::Array(Box::new(Ty::Tuple(vec![(**k).clone(), (**v).clone()]))),
                    _ => self
                        .methods
                        .get(&("Map".to_string(), field.to_string()))
                        .map(|s| {
                            resolved_sig = Some(s.clone());
                            s.ret.clone()
                        })
                        .unwrap_or(Ty::Unknown),
                }
            }
            Ty::Option(inner) if safe_nav => match inner.base_ty() {
                Ty::Struct { name, .. } => self
                    .structs
                    .get(name)
                    .and_then(|st| st.field_map.get(field))
                    .cloned()
                    .or_else(|| {
                        self.methods.get(&(name.clone(), field.to_string())).map(|s| {
                            resolved_sig = Some(s.clone());
                            s.ret.clone()
                        })
                    })
                    .unwrap_or(Ty::Unknown),
                Ty::String | Ty::Str => match field {
                    "size" | "len" | "byte_len" | "bytesize" => Ty::Int64,
                    "empty?" | "blank?" => Ty::Bool,
                    "trim" | "as_str" | "slice" | "slice_bytes" => Ty::Str,
                    _ => Ty::Unknown,
                },
                _ => Ty::Unknown,
            },
            Ty::Option(inner) => match field {
                "some?" | "is_some?" | "none?" | "is_none?" => Ty::Bool,
                "unwrap" | "unwrap_or" => inner.as_ref().clone(),
                _ => Ty::Unknown,
            },
            Ty::Result(ok, err) => match field {
                "ok?" | "is_ok?" | "err?" | "is_err?" => Ty::Bool,
                "unwrap" | "unwrap_or" => ok.as_ref().clone(),
                "unwrap_err" => err.as_ref().clone(),
                _ => Ty::Unknown,
            },
            Ty::Float64
            | Ty::Float32
            | Ty::Float16
            | Ty::BFloat16
            | Ty::Float8E4M3
            | Ty::Float8E5M2
            | Ty::Float4E2M1 => match field {
                "abs" | "floor" | "ceil" | "round" | "sqrt" | "rsqrt" | "cbrt" | "exp" | "ln"
                | "log2" | "sin" | "cos" | "tanh" | "erf" | "min" | "max" | "fma" | "powf" => {
                    if matches!(bty.base_ty(), Ty::Float32) {
                        Ty::Float32
                    } else {
                        Ty::Float64
                    }
                }
                "to_f64" => Ty::Float64,
                "to_f32" => Ty::Float32,
                "to_f16" => Ty::Float16,
                "to_bf16" => Ty::BFloat16,
                "to_f8e4m3" | "to_f8" => Ty::Float8E4M3,
                "to_f8e5m2" => Ty::Float8E5M2,
                "to_f4" | "to_f4e2m1" => Ty::Float4E2M1,
                "to_i8" => Ty::Int8,
                "to_i16" => Ty::Int16,
                "to_i32" => Ty::Int32,
                "to_i64" | "to_int" => Ty::Int64,
                "to_i128" => Ty::Int128,
                "to_u8" => Ty::UInt8,
                "to_u16" => Ty::UInt16,
                "to_u32" => Ty::UInt32,
                "to_u64" | "to_size" => Ty::UInt64,
                "to_u128" => Ty::UInt128,
                "nan?" | "is_nan?" | "finite?" | "is_finite?" => Ty::Bool,
                _ => {
                    let tn = match bty.base_ty() {
                        Ty::Float32 => "Float32",
                        Ty::Float16 => "Float16",
                        Ty::BFloat16 => "BFloat16",
                        Ty::Float8E4M3 => "Float8E4M3",
                        Ty::Float8E5M2 => "Float8E5M2",
                        Ty::Float4E2M1 => "Float4E2M1",
                        _ => "Float64",
                    };
                    self.methods
                        .get(&(tn.to_string(), field.to_string()))
                        .map(|s| {
                            resolved_sig = Some(s.clone());
                            s.ret.clone()
                        })
                        .unwrap_or(Ty::Unknown)
                }
            },
            Ty::Float4x2 => match field {
                "lo" | "hi" => Ty::Float4E2M1,
                "to_u8" | "bits" => Ty::UInt8,
                _ => Ty::Unknown,
            },
            Ty::GpuSlice(_) => match field {
                "len" | "size" => Ty::Int64,
                "empty?" => Ty::Bool,
                "as_ptr" | "as_mut_ptr" => Ty::RawPtr,
                _ => Ty::Unknown,
            },
            Ty::SimdVec(elem, n) => match field {
                "len" | "lanes" => Ty::UInt64,
                "bitmask" => Ty::UInt64,
                "sum" | "hsum" | "dot" => elem.as_ref().clone(),
                "dot_i8x16" => Ty::Int32,
                "min" | "max" | "fma" | "shuffle" | "sat_add" | "sat_sub" => {
                    Ty::SimdVec(elem.clone(), *n)
                }
                "store" | "store_aligned" | "stream_store" => Ty::Unit,
                "to_array" => Ty::FixedArray(elem.clone(), Some(*n)),
                "get" => elem.as_ref().clone(),
                _ => Ty::Unknown,
            },
            Ty::Int128
            | Ty::Int64
            | Ty::Int32
            | Ty::Int16
            | Ty::Int8
            | Ty::UInt128
            | Ty::UInt64
            | Ty::UInt32
            | Ty::UInt16
            | Ty::UInt8 => match field {
                "to_i8" => Ty::Int8,
                "to_i16" => Ty::Int16,
                "to_i32" => Ty::Int32,
                "to_i64" | "to_i64_exact" | "to_int" | "abs" => {
                    if field == "abs" && matches!(bty.base_ty(), Ty::Int128) {
                        Ty::Int128
                    } else {
                        Ty::Int64
                    }
                }
                "to_i128" => Ty::Int128,
                "to_u8" => Ty::UInt8,
                "to_u16" => Ty::UInt16,
                "to_u32" => Ty::UInt32,
                "to_u64" | "to_u64_exact" | "to_size" => Ty::UInt64,
                "to_u128" => Ty::UInt128,
                "to_f16" => Ty::Float16,
                "to_bf16" => Ty::BFloat16,
                "to_f8e4m3" | "to_f8" => Ty::Float8E4M3,
                "to_f8e5m2" => Ty::Float8E5M2,
                "to_f4" | "to_f4e2m1" => Ty::Float4E2M1,
                "to_f32" => Ty::Float32,
                "to_f64" => Ty::Float64,
                "rotl" | "rotr" | "bit_reverse" | "pext" | "pdep" | "sat_add" | "sat_sub"
                | "bswap" => bty.base_ty().clone(),
                "checked_add" | "checked_sub" | "checked_mul" | "checked_div" => {
                    Ty::Option(Box::new(bty.base_ty().clone()))
                }
                "popcount" | "clz" | "ctz" => Ty::UInt64,
                "clmul" => Ty::UInt128,
                "widening_mul" => Ty::Tuple(vec![Ty::UInt64, Ty::UInt64]),
                "carrying_add" | "borrowing_sub" => Ty::Tuple(vec![Ty::UInt64, Ty::Bool]),
                "div_rem_u64" => Ty::Tuple(vec![Ty::UInt64, Ty::UInt64]),
                "ones" => Ty::BitOnesIter,
                _ => {
                    let tn = match bty.base_ty() {
                        Ty::Int128 => "Int128",
                        Ty::Int64 => "Int64",
                        Ty::Int32 => "Int32",
                        Ty::Int16 => "Int16",
                        Ty::Int8 => "Int8",
                        Ty::UInt128 => "UInt128",
                        Ty::UInt64 => "UInt64",
                        Ty::UInt32 => "UInt32",
                        Ty::UInt16 => "UInt16",
                        Ty::UInt8 => "UInt8",
                        _ => "Int64",
                    };
                    self.methods
                        .get(&(tn.to_string(), field.to_string()))
                        .map(|s| {
                            resolved_sig = Some(s.clone());
                            s.ret.clone()
                        })
                        .unwrap_or(Ty::Unknown)
                }
            },
            Ty::Bool => self
                .methods
                .get(&("Bool".to_string(), field.to_string()))
                .map(|s| {
                    resolved_sig = Some(s.clone());
                    s.ret.clone()
                })
                .unwrap_or(Ty::Unknown),
            Ty::Char => self
                .methods
                .get(&("Char".to_string(), field.to_string()))
                .map(|s| {
                    resolved_sig = Some(s.clone());
                    s.ret.clone()
                })
                .unwrap_or(Ty::Unknown),
            Ty::String | Ty::Str => match field {
                "size" | "len" | "byte_len" | "bytesize" => Ty::Int64,
                "empty?" | "blank?" | "casecmp?" | "starts_with?" | "ends_with?" | "contains?" => {
                    Ty::Bool
                }
                "trim" | "as_str" | "take_chars" | "strip_prefix"
                | "strip_suffix" | "slice" | "slice_bytes" => Ty::Str,
                "take_graphemes" => {
                    self.errors.push(Diagnostic::new(
                        "built-in `.take_graphemes` has been removed; use `std.text.unicode` `.graphemes` for UAX #29 graphemes or `.take_chars` for UTF-8 scalars",
                        span,
                    ));
                    Ty::Str
                }
                "to_string" | "clone" | "upcase" | "downcase" => Ty::String,
                "bytes" | "as_bytes" => Ty::Bytes,
                "to_array" => Ty::Array(Box::new(Ty::UInt8)),
                "as_cstr" => {
                    if matches!(bty.base_ty(), Ty::Str) {
                        self.errors.push(Diagnostic::new(
                            "cannot call `.as_cstr` on a `StrView` slice (not guaranteed NUL-terminated); use `.to_string.as_cstr` or an owned `String`",
                            span,
                        ));
                    }
                    Ty::CStr
                }
                "as_ptr" => Ty::RawPtr,
                "find" | "rfind" => {
                    let ret = Ty::Option(Box::new(Ty::Int64));
                    resolved_sig = Some(Self::builtin_sig(
                        field,
                        vec![("needle", Ty::Str)],
                        ret.clone(),
                    ));
                    ret
                }
                "find_char" | "rfind_char" => {
                    let ret = Ty::Option(Box::new(Ty::Int64));
                    resolved_sig = Some(Self::builtin_sig(
                        field,
                        vec![("ch", Ty::Char)],
                        ret.clone(),
                    ));
                    ret
                }
                "index_of" | "index_of_str" | "rindex_of" | "to_i64" | "to_int" | "parse_i64" => {
                    Ty::Int64
                }
                "to_f64" | "parse_f64" => Ty::Float64,
                "byte_at" => Ty::UInt8,
                "push!" | "push_str!" | "push_byte!" | "push_char!" | "clear!" | "reserve!"
                | "truncate!" => {
                    if matches!(bty.base_ty(), Ty::Str) {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "cannot mutate borrowed `StrView` via `.{field}` (convert to owned `String` first)"
                            ),
                            span,
                        ));
                    } else {
                        self.check_string_receiver_mutable(
                            base,
                            &format!("`.{field}`"),
                            span,
                            env,
                            ctx,
                        );
                    }
                    match field {
                        "push_str!" => {
                            resolved_sig = Some(Self::builtin_sig(
                                field,
                                vec![("v", Ty::Str)],
                                Ty::Unit,
                            ));
                        }
                        "push_byte!" => {
                            resolved_sig = Some(Self::builtin_sig(
                                field,
                                vec![("b", Ty::UInt8)],
                                Ty::Unit,
                            ));
                        }
                        "push_char!" => {
                            resolved_sig = Some(Self::builtin_sig(
                                field,
                                vec![("c", Ty::Char)],
                                Ty::Unit,
                            ));
                        }
                        "reserve!" => {
                            resolved_sig = Some(Self::builtin_sig(
                                field,
                                vec![("extra", Ty::Int64)],
                                Ty::Unit,
                            ));
                        }
                        "truncate!" => {
                            resolved_sig = Some(Self::builtin_sig(
                                field,
                                vec![("new_len", Ty::Int64)],
                                Ty::Unit,
                            ));
                        }
                        _ => {}
                    }
                    Ty::Unit
                }
                _ => {
                    let tn = if matches!(bty.base_ty(), Ty::String) {
                        "String"
                    } else {
                        "Str"
                    };
                    self.methods
                        .get(&(tn.to_string(), field.to_string()))
                        .or_else(|| self.methods.get(&("Str".to_string(), field.to_string())))
                        .map(|s| {
                            resolved_sig = Some(s.clone());
                            s.ret.clone()
                        })
                        .unwrap_or(Ty::Unknown)
                }
            },
            Ty::Bytes => match field {
                "size" | "len" => Ty::UInt64,
                "empty?" => Ty::Bool,
                "byte_at" => Ty::UInt8,
                "slice" | "as_bytes" => Ty::Bytes,
                "to_array" => Ty::Array(Box::new(Ty::UInt8)),
                "as_ptr" => Ty::RawPtr,
                "as_cstr" => {
                    self.errors.push(Diagnostic::new(
                        "cannot call `.as_cstr` on a `Bytes` slice (not guaranteed NUL-terminated); use an owned `String`",
                        span,
                    ));
                    Ty::CStr
                }
                _ => self
                    .methods
                    .get(&("Bytes".to_string(), field.to_string()))
                    .map(|s| {
                        resolved_sig = Some(s.clone());
                        s.ret.clone()
                    })
                    .unwrap_or(Ty::Unknown),
            },
            Ty::RawPtr | Ty::CStr => match field {
                "null?" | "is_null?" => Ty::Bool,
                _ => Ty::Unknown,
            },
            Ty::Array(elem) => match field {
                "size" | "len" => Ty::UInt64,
                "empty?" | "any?" | "all?" | "none?" | "contains?" => Ty::Bool,
                "as_ptr" | "as_mut_ptr" => Ty::RawPtr,
                "as_bytes" => Ty::Bytes,
                "clear!" | "push!" | "reverse!" | "resize!" | "each" | "each_with_index" => {
                    Ty::Unit
                }
                "extend_bytes!" => {
                    self.check_array_receiver_mutable(base, "`.extend_bytes!`", span, env, ctx);
                    if !matches!(elem.base_ty(), Ty::UInt8) && !elem.is_unresolved() {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "`.extend_bytes!` is only supported on `Array[UInt8]`, found `Array[{elem:?}]`"
                            ),
                            span,
                        ));
                    }
                    Ty::Unit
                }
                "first" | "last" | "pop!" | "sum" => elem.as_ref().clone(),
                "map" | "flat_map" => Ty::Array(Box::new(Ty::Unknown)),
                "select" | "reject" | "take" | "drop" | "to_a" => Ty::Array(elem.clone()),
                "count" => Ty::Int64,
                "find" => Ty::Option(elem.clone()),
                "reduce" | "inject" => Ty::Unknown,
                _ => self
                    .methods
                    .get(&("Array".to_string(), field.to_string()))
                    .map(|s| {
                        resolved_sig = Some(s.clone());
                        s.ret.clone()
                    })
                    .unwrap_or(Ty::Unknown),
            },
            Ty::FixedArray(_, _) => match field {
                "size" | "len" => Ty::UInt64,
                "empty?" => Ty::Bool,
                "as_ptr" | "as_mut_ptr" => Ty::RawPtr,
                _ => Ty::Unknown,
            },
            _ => Ty::Unknown,
        };
        if matches!(inner_ty, Ty::Unknown) && resolved_sig.is_none() {
            let narrowed_option_inner = if !safe_nav {
                if let ExprKind::Ident(name) = &base.kind {
                    env.get(name)
                        .and_then(|v| v.original_option_ty.as_ref())
                        .and_then(|orig| match orig.base_ty() {
                            Ty::Option(inner) => Some(inner.as_ref().clone()),
                            _ => None,
                        })
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(opt_inner) = narrowed_option_inner {
                match field {
                    "some?" | "is_some?" | "none?" | "is_none?" => {
                        inner_ty = Ty::Bool;
                    }
                    "unwrap" | "unwrap_or" => {
                        inner_ty = opt_inner;
                    }
                    "ok?" | "is_ok?" | "err?" | "is_err?" | "unwrap_err" => {
                        self.errors.push(Diagnostic::new(
                            format!("cannot call `.{field}` on non-Result type `Option({opt_inner:?})`"),
                            span,
                        ));
                    }
                    _ => {}
                }
            } else {
                let recv_ty = match bty.base_ty() {
                    Ty::Option(inner) if safe_nav => inner.base_ty(),
                    other => other,
                };
                let is_known_struct_field = matches!(
                    recv_ty,
                    Ty::Struct { name, .. }
                        if self
                            .structs
                            .get(name)
                            .is_some_and(|st| st.field_map.contains_key(field))
                );
                let is_known_trait_method = matches!(
                    recv_ty,
                    Ty::Trait(name) | Ty::AnyTrait(name)
                        if self
                            .traits
                            .get(name)
                            .is_some_and(|t| t.all_methods.contains(field))
                );
                if !recv_ty.is_unresolved() && !is_known_struct_field && !is_known_trait_method {
                    match field {
                        "unwrap" | "unwrap_or"
                            if !matches!(recv_ty, Ty::Option(_) | Ty::Result(_, _)) =>
                        {
                            self.errors.push(Diagnostic::new(
                                format!("cannot call `.{field}` on non-Option/Result type `{recv_ty:?}`"),
                                span,
                            ));
                        }
                        "some?" | "is_some?" | "none?" | "is_none?"
                            if !matches!(recv_ty, Ty::Option(_)) =>
                        {
                            self.errors.push(Diagnostic::new(
                                format!("cannot call `.{field}` on non-Option type `{recv_ty:?}`"),
                                span,
                            ));
                        }
                        "ok?" | "is_ok?" | "err?" | "is_err?" | "unwrap_err"
                            if !matches!(recv_ty, Ty::Result(_, _)) =>
                        {
                            self.errors.push(Diagnostic::new(
                                format!("cannot call `.{field}` on non-Result type `{recv_ty:?}`"),
                                span,
                            ));
                        }
                        _ => {}
                    }
                }
            }
        }
        let res_ty = if safe_nav {
            Ty::Option(Box::new(inner_ty))
        } else {
            inner_ty
        };
        (res_ty, borigin, resolved_sig)
    }

    fn check_struct_ctor_args(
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
                self.errors.push(Diagnostic::new(
                    format!("duplicate field `{fname}` in constructor for `{}`", st.name),
                    arg.span,
                ));
            }
            if let Some(expected) = st.field_map.get(fname) {
                if !arg_ty.can_coerce_to(expected) {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "type mismatch for field `{fname}` in `{}`: expected `{expected:?}`, found `{arg_ty:?}`",
                            st.name
                        ),
                        arg.span,
                    ));
                }
            } else {
                self.errors.push(Diagnostic::new(
                    format!("unknown field `{fname}` in constructor for `{}`", st.name),
                    arg.span,
                ));
            }
        }
    }

    fn check_call_args(&mut self, sig: &FnSig, args: &[Arg], arg_tys: &[Ty], call_span: Span) {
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
                        self.errors.push(Diagnostic::new(
                            format!(
                                "duplicate argument `{aname}` in call to `{}`",
                                sig.name
                            ),
                            arg.span,
                        ));
                    }
                    provided[idx] = true;
                    let expected = &sig.params[idx].2;
                    if !arg_ty.can_coerce_to(expected) {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "type mismatch for argument `{aname}` in call to `{}`: expected `{expected:?}`, found `{arg_ty:?}`",
                                sig.name
                            ),
                            arg.span,
                        ));
                    }
                } else {
                    self.errors.push(Diagnostic::new(
                        format!("unknown named argument `{aname}` in call to `{}`", sig.name),
                        arg.span,
                    ));
                }
            } else {
                while pos_idx < n_params && provided[pos_idx] {
                    pos_idx += 1;
                }
                if pos_idx < n_params {
                    provided[pos_idx] = true;
                    let expected = &sig.params[pos_idx].2;
                    if !arg_ty.can_coerce_to(expected) {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "type mismatch for argument `{}` in call to `{}`: expected `{expected:?}`, found `{arg_ty:?}`",
                                sig.params[pos_idx].1, sig.name
                            ),
                            arg.span,
                        ));
                    }
                    pos_idx += 1;
                } else {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "too many arguments in call to `{}`: expected at most {n_params}, got {}",
                            sig.name,
                            args.len()
                        ),
                        arg.span,
                    ));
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
                    self.errors.push(Diagnostic::new(
                        format!(
                            "missing required argument `{pname}` in call to `{}`",
                            sig.name
                        ),
                        call_span,
                    ));
                }
            }
        }
    }

    fn extract_dotted_ident(expr: &Expr) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.clone()),
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => Some(format!("{}.{field}", Self::extract_dotted_ident(base)?)),
            _ => None,
        }
    }

    fn is_const_pattern_variant(&self, path: &[String], args: &[Pattern], ty: &Ty) -> bool {
        if path.len() != 1 || !args.is_empty() {
            return false;
        }
        let name = &path[0];
        let is_ty_variant = match ty.base_ty() {
            Ty::Option(_) => name == "None",
            Ty::Result(_, _) => matches!(name.as_str(), "Ok" | "Err"),
            Ty::Enum(ename) => self
                .enums
                .get(ename)
                .is_some_and(|vs| vs.iter().any(|v| v == name)),
            _ => false,
        };
        !is_ty_variant && self.consts.contains_key(name)
    }

    fn collect_pattern_bound_names(&self, pat: &Pattern, out: &mut HashSet<String>) {
        match pat {
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
            Pattern::Ident(n) => {
                if n != "_" && !self.consts.contains_key(n) {
                    out.insert(n.clone());
                }
            }
            Pattern::Tuple(ps) | Pattern::Or(ps) => {
                for p in ps {
                    self.collect_pattern_bound_names(p, out);
                }
            }
            Pattern::Variant { args, .. } => {
                for p in args {
                    self.collect_pattern_bound_names(p, out);
                }
            }
        }
    }

    fn check_pattern(
        &mut self,
        pattern: &Pattern,
        ty: &Ty,
        span: Span,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) {
        if self.depth >= MAX_TYPECK_DEPTH {
            if !self.depth_exceeded {
                self.depth_exceeded = true;
                self.errors.push(Diagnostic::new(
                    format!("maximum nesting depth ({MAX_TYPECK_DEPTH}) exceeded during type checking"),
                    span,
                ));
            }
            return;
        }
        self.depth += 1;
        self.check_pattern_inner(pattern, ty, span, env, ctx);
        self.depth -= 1;
    }

    fn check_pattern_inner(
        &mut self,
        pattern: &Pattern,
        ty: &Ty,
        span: Span,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) {
        match pattern {
            Pattern::Wildcard | Pattern::Ident(_) => {}
            Pattern::Literal(e) => {
                let (pt, _) = self.check_expr(e, env, ctx);
                if Self::is_nil_expr(e) {
                    if !matches!(ty.base_ty(), Ty::Option(_)) && !ty.is_unresolved() {
                        self.errors.push(Diagnostic::new(
                            format!("cannot match `nil` pattern against non-Option type `{ty:?}`"),
                            e.span,
                        ));
                    }
                } else if !Self::tys_comparable(&pt, ty) {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "pattern type mismatch: scrutinee has type `{ty:?}`, literal pattern has type `{pt:?}`"
                        ),
                        e.span,
                    ));
                }
            }
            Pattern::Range { start, end, .. } => {
                let (st, _) = self.check_expr(start, env, ctx);
                let (et, _) = self.check_expr(end, env, ctx);
                if !st.is_numeric() && !matches!(st.base_ty(), Ty::Char | Ty::Unknown | Ty::TypeParam(_)) {
                    self.errors.push(Diagnostic::new(
                        format!("range pattern start must be numeric or Char, found `{st:?}`"),
                        start.span,
                    ));
                } else if !Self::tys_comparable(&st, ty) {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "range pattern type mismatch: scrutinee has type `{ty:?}`, start has type `{st:?}`"
                        ),
                        start.span,
                    ));
                }
                if !et.is_numeric() && !matches!(et.base_ty(), Ty::Char | Ty::Unknown | Ty::TypeParam(_)) {
                    self.errors.push(Diagnostic::new(
                        format!("range pattern end must be numeric or Char, found `{et:?}`"),
                        end.span,
                    ));
                } else if !Self::tys_comparable(&et, ty) {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "range pattern type mismatch: scrutinee has type `{ty:?}`, end has type `{et:?}`"
                        ),
                        end.span,
                    ));
                }
            }
            Pattern::Tuple(pats) => {
                for (i, p) in pats.iter().enumerate() {
                    let elem = match ty {
                        Ty::Tuple(ts) => ts.get(i).cloned().unwrap_or(Ty::Unknown),
                        _ => Ty::Unknown,
                    };
                    self.check_pattern(p, &elem, span, env, ctx);
                }
            }
            Pattern::Variant { path, args } => {
                if self.is_const_pattern_variant(path, args, ty) {
                    return;
                }
                let vname = path.last().map(|s| s.as_str()).unwrap_or("");
                match ty.base_ty() {
                    Ty::Option(_) => {
                        if vname == "Some" {
                            if args.len() != 1 {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "pattern `Some` expects 1 argument, found {}",
                                        args.len()
                                    ),
                                    span,
                                ));
                            }
                        } else if vname == "None" {
                            if !args.is_empty() {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "pattern `None` expects 0 arguments, found {}",
                                        args.len()
                                    ),
                                    span,
                                ));
                            }
                        } else {
                            self.errors.push(Diagnostic::new(
                                format!("unknown variant `{vname}` for `Option`"),
                                span,
                            ));
                        }
                    }
                    Ty::Result(_, _) => {
                        if matches!(vname, "Ok" | "Err") {
                            if args.len() != 1 {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "pattern `{vname}` expects 1 argument, found {}",
                                        args.len()
                                    ),
                                    span,
                                ));
                            }
                        } else {
                            self.errors.push(Diagnostic::new(
                                format!("unknown variant `{vname}` for `Result`"),
                                span,
                            ));
                        }
                    }
                    Ty::Enum(ename) => {
                        if path.len() > 1 {
                            let prefix = &path[path.len() - 2];
                            if prefix != ename {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "enum pattern `{}` does not match scrutinee enum `{ename}`",
                                        path.join("::")
                                    ),
                                    span,
                                ));
                            }
                        }
                        if let Some(variants) = self.enums.get(ename) {
                            if !variants.iter().any(|v| v == vname) {
                                self.errors.push(Diagnostic::new(
                                    format!("unknown variant `{vname}` for enum `{ename}`"),
                                    span,
                                ));
                            } else if let Some(ftys) =
                                self.enum_variants.get(&(ename.clone(), vname.to_string()))
                            {
                                if !args.is_empty() && args.len() != ftys.len() {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "variant `{ename}::{vname}` expects {} field(s), found {}",
                                            ftys.len(),
                                            args.len()
                                        ),
                                        span,
                                    ));
                                }
                            }
                        }
                    }
                    _ => {}
                }
                for (i, p) in args.iter().enumerate() {
                    let elem = match ty.base_ty() {
                        Ty::Option(inner) if vname == "Some" && i == 0 => inner.as_ref().clone(),
                        Ty::Result(ok, _) if vname == "Ok" && i == 0 => ok.as_ref().clone(),
                        Ty::Result(_, err) if vname == "Err" && i == 0 => err.as_ref().clone(),
                        Ty::Enum(ename) => self
                            .enum_variants
                            .get(&(ename.clone(), vname.to_string()))
                            .and_then(|ftys| ftys.get(i))
                            .cloned()
                            .unwrap_or(Ty::Unknown),
                        _ => Ty::Unknown,
                    };
                    self.check_pattern(p, &elem, span, env, ctx);
                }
            }
            Pattern::Or(pats) => {
                for p in pats {
                    self.check_pattern(p, ty, span, env, ctx);
                }
                if let Some((first, rest)) = pats.split_first() {
                    let mut expected = HashSet::new();
                    self.collect_pattern_bound_names(first, &mut expected);
                    for other in rest {
                        let mut actual = HashSet::new();
                        self.collect_pattern_bound_names(other, &mut actual);
                        if actual != expected {
                            self.errors.push(Diagnostic::new(
                                "all alternatives in an `or` pattern must bind the exact same set of variables",
                                span,
                            ));
                            break;
                        }
                    }
                }
            }
        }
    }

    fn bind_pattern(
        &self,
        pattern: &Pattern,
        ty: &Ty,
        origin: Origin,
        env: &mut HashMap<String, VarInfo>,
        allow_const_patterns: bool,
    ) {
        match pattern {
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
            Pattern::Or(pats) => {
                for p in pats {
                    self.bind_pattern(p, ty, origin, env, allow_const_patterns);
                }
            }
            Pattern::Ident(name) => {
                if allow_const_patterns && self.consts.contains_key(name) {
                    return;
                }
                env.insert(name.clone(), VarInfo::new(ty.clone(), origin));
            }
            Pattern::Tuple(pats) => {
                for (i, p) in pats.iter().enumerate() {
                    let elem = match ty {
                        Ty::Tuple(ts) => ts.get(i).cloned().unwrap_or(Ty::Unknown),
                        _ => Ty::Unknown,
                    };
                    self.bind_pattern(p, &elem, origin, env, allow_const_patterns);
                }
            }
            Pattern::Variant { path, args } => {
                if allow_const_patterns && self.is_const_pattern_variant(path, args, ty) {
                    return;
                }
                let vname = path.last().map(|s| s.as_str()).unwrap_or("");
                match ty {
                    Ty::Option(inner) if vname == "Some" => {
                        if let Some(p0) = args.first() {
                            self.bind_pattern(p0, inner, origin, env, allow_const_patterns);
                        }
                    }
                    Ty::Result(ok, err) => {
                        if vname == "Ok" {
                            if let Some(p0) = args.first() {
                                self.bind_pattern(p0, ok, origin, env, allow_const_patterns);
                            }
                        } else if vname == "Err" {
                            if let Some(p0) = args.first() {
                                self.bind_pattern(p0, err, origin, env, allow_const_patterns);
                            }
                        }
                    }
                    Ty::Enum(ename) => {
                        let ftys = self
                            .enum_variants
                            .get(&(ename.clone(), vname.to_string()))
                            .cloned()
                            .unwrap_or_default();
                        for (i, p) in args.iter().enumerate() {
                            let fty = ftys.get(i).cloned().unwrap_or(Ty::Unknown);
                            self.bind_pattern(p, &fty, origin, env, allow_const_patterns);
                        }
                    }
                    _ => {
                        for p in args {
                            self.bind_pattern(p, &Ty::Unknown, origin, env, allow_const_patterns);
                        }
                    }
                }
            }
        }
    }

    fn resolve_constructor_type(&self, base: &Expr, field: &str) -> Option<Ty> {
        if !matches!(field, "new" | "with_capacity" | "filled") {
            return None;
        }
        let (root, type_args): (&str, &[TypeArg]) = match &base.kind {
            ExprKind::Ident(name) => (name.as_str(), &[]),
            ExprKind::FieldAccess { field: name, .. } => (name.as_str(), &[]),
            ExprKind::Path { member: name, .. } => (name.as_str(), &[]),
            ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } if !type_args.is_empty() && args.is_empty() && block.is_none() => {
                (Self::extract_type_expr_ident(callee)?, type_args.as_slice())
            }
            _ => return None,
        };
        let first_ty = type_args
            .first()
            .and_then(|a| match a {
                TypeArg::Type(t) => Some(self.resolve_type(t)),
                _ => None,
            })
            .unwrap_or(Ty::Unknown);
        match root {
            "String" => Some(Ty::String),
            "Array" => Some(Ty::Array(Box::new(first_ty))),
            "Map" => {
                let second_ty = type_args
                    .get(1)
                    .and_then(|a| match a {
                        TypeArg::Type(t) => Some(self.resolve_type(t)),
                        _ => None,
                    })
                    .unwrap_or(Ty::Unknown);
                Some(Ty::Map(Box::new(first_ty), Box::new(second_ty)))
            }
            "Pool" => Some(Ty::Pool(Box::new(first_ty))),
            "FixedArray" => {
                let len = type_args.get(1).and_then(|a| match a {
                    TypeArg::ConstExpr(Expr {
                        kind: ExprKind::IntLit(s),
                        ..
                    }) => Self::parse_usize_lit(s),
                    _ => None,
                });
                Some(Ty::FixedArray(Box::new(first_ty), len))
            }
            "Vec" => {
                let len = type_args
                    .get(1)
                    .and_then(|a| match a {
                        TypeArg::ConstExpr(Expr {
                            kind: ExprKind::IntLit(s),
                            ..
                        }) => Self::parse_usize_lit(s),
                        _ => None,
                    })
                    .unwrap_or(16);
                Some(Ty::SimdVec(Box::new(first_ty), len))
            }
            _ => self.structs.get(root).map(|st| Ty::Struct {
                name: st.name.clone(),
                is_view: st.is_view,
            }),
        }
    }

    fn contains_custom_drop(&self, ty: &Ty) -> bool {
        let mut visiting = HashSet::new();
        self.contains_custom_drop_inner(ty, &mut visiting)
    }

    fn contains_custom_drop_inner(&self, ty: &Ty, visiting: &mut HashSet<String>) -> bool {
        match ty.base_ty() {
            Ty::Struct { name, .. } => {
                if self
                    .trait_impls
                    .get(name)
                    .is_some_and(|ts| ts.contains("Drop"))
                {
                    return true;
                }
                if !visiting.insert(name.clone()) {
                    return false;
                }
                let res = self
                    .structs
                    .get(name)
                    .map(|st| {
                        st.fields
                            .iter()
                            .any(|(_, ft, _)| self.contains_custom_drop_inner(ft, visiting))
                    })
                    .unwrap_or(false);
                visiting.remove(name);
                res
            }
            Ty::Option(inner) | Ty::Array(inner) | Ty::FixedArray(inner, _) | Ty::Pool(inner) => {
                self.contains_custom_drop_inner(inner, visiting)
            }
            Ty::Result(ok, err) => {
                self.contains_custom_drop_inner(ok, visiting)
                    || self.contains_custom_drop_inner(err, visiting)
            }
            Ty::Tuple(elems) => elems
                .iter()
                .any(|e| self.contains_custom_drop_inner(e, visiting)),
            _ => false,
        }
    }

    fn check_bool_cond(&mut self, ty: &Ty, span: Span, context: &str) {
        if !matches!(ty.base_ty(), Ty::Bool) && !ty.is_unresolved() {
            self.errors.push(Diagnostic::new(
                format!("{context} must be `Bool`, found `{ty:?}`"),
                span,
            ));
        }
    }

    fn tys_comparable(lt: &Ty, rt: &Ty) -> bool {
        let lb = lt.base_ty();
        let rb = rt.base_ty();
        if lb.is_unresolved() || rb.is_unresolved() {
            return true;
        }
        if (lb.is_int() && rb.is_float()) || (lb.is_float() && rb.is_int()) {
            return false;
        }
        if let (Ty::SimdVec(e1, n1), Ty::SimdVec(e2, n2)) = (lb, rb) {
            return n1 == n2
                && (e1.base_ty() == e2.base_ty() || e1.is_unresolved() || e2.is_unresolved());
        }
        if let Ty::SimdVec(elem, _) = lb {
            let eb = elem.base_ty();
            return (eb.is_int() && rb.is_int()) || (eb.is_float() && rb.is_float());
        }
        if let Ty::SimdVec(elem, _) = rb {
            let eb = elem.base_ty();
            return (eb.is_int() && lb.is_int()) || (eb.is_float() && lb.is_float());
        }
        lb.can_coerce_to(rb) || rb.can_coerce_to(lb) || (lb.is_str_like() && rb.is_str_like())
    }

    fn check_arith_binop(&mut self, op: BinOp, lt: &Ty, rt: &Ty, span: Span) -> Ty {
        let lb = lt.base_ty();
        let rb = rt.base_ty();
        if lb.is_unresolved() || rb.is_unresolved() {
            return if lb.is_unresolved() {
                rt.clone()
            } else {
                lt.clone()
            };
        }
        if op == BinOp::Add
            && matches!(lb, Ty::String | Ty::Str)
            && matches!(rb, Ty::String | Ty::Str)
        {
            return Ty::String;
        }
        if lb.is_int() && rb.is_int() {
            return lt.clone();
        }
        if lb.is_float() && rb.is_float() {
            return lt.clone();
        }
        if let (Ty::SimdVec(e1, n1), Ty::SimdVec(e2, n2)) = (lb, rb) {
            if n1 == n2
                && (e1.base_ty() == e2.base_ty() || e1.is_unresolved() || e2.is_unresolved())
            {
                return lt.clone();
            }
        } else if let Ty::SimdVec(elem, _) = lb {
            if (elem.is_int() && rb.is_int()) || (elem.is_float() && rb.is_float()) {
                return lt.clone();
            }
        } else if let Ty::SimdVec(elem, _) = rb {
            if (elem.is_int() && lb.is_int()) || (elem.is_float() && lb.is_float()) {
                return rt.clone();
            }
        }
        let op_str = match op {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            _ => "+",
        };
        self.errors.push(Diagnostic::new(
            format!("cannot apply `{op_str}` to incompatible types `{lt:?}` and `{rt:?}`"),
            span,
        ));
        lt.clone()
    }

    fn builtin_sig(name: &str, params: Vec<(&str, Ty)>, ret: Ty) -> FnSig {
        let n = params.len();
        FnSig {
            name: name.to_string(),
            params: params
                .into_iter()
                .map(|(p, t)| (ParamMode::Borrow, p.to_string(), t))
                .collect(),
            param_defaults: vec![None; n],
            ret,
            is_verified: false,
            is_total: false,
            is_view: false,
            is_trusted: false,
            is_delegate_stub: false,
        }
    }

    fn extract_mut_target_ident(expr: &Expr) -> Option<&str> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.as_str()),
            ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => {
                Self::extract_mut_target_ident(base)
            }
            ExprKind::Binary {
                op: BinOp::Shl,
                left,
                ..
            } => Self::extract_mut_target_ident(left),
            _ => None,
        }
    }

    fn check_string_receiver_mutable(
        &mut self,
        receiver: &Expr,
        op_desc: &str,
        span: Span,
        env: &HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) {
        if let Some(root_field) = Self::extract_root_field_ref(receiver) {
            self.check_field_access_uses(root_field, true, span, ctx);
        }
        if let Some(root) = Self::extract_mut_target_ident(receiver) {
            if let Some(info) = env.get(root) {
                if info.is_immutable_param {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "cannot mutate immutable parameter `{root}` via {op_desc} (MVS rule: declare parameter as `mut {root}: String` or `take {root}: String`)"
                        ),
                        span,
                    ));
                }
            }
        }
    }

    fn check_array_receiver_mutable(
        &mut self,
        receiver: &Expr,
        op_desc: &str,
        span: Span,
        env: &HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) {
        if let Some(root_field) = Self::extract_root_field_ref(receiver) {
            self.check_field_access_uses(root_field, true, span, ctx);
        }
        if let Some(root) = Self::extract_mut_target_ident(receiver) {
            if let Some(info) = env.get(root) {
                if info.is_immutable_param {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "cannot mutate immutable parameter `{root}` via {op_desc} (MVS rule: declare parameter as `mut {root}: Array[...]` or `take {root}: Array[...]`)"
                        ),
                        span,
                    ));
                }
            }
        }
    }

    fn is_droppable_ty(&self, ty: &Ty) -> bool {
        let mut visiting = HashSet::new();
        self.is_droppable_ty_inner(ty, &mut visiting)
    }

    fn is_droppable_ty_inner(&self, ty: &Ty, visiting: &mut HashSet<String>) -> bool {
        if self.contains_custom_drop(ty) {
            return true;
        }
        match ty.base_ty() {
            Ty::String | Ty::Array(_) | Ty::Map(_, _) | Ty::Pool(_) => true,
            Ty::Option(inner) => self.is_droppable_ty_inner(inner, visiting),
            Ty::Result(ok, err) => {
                self.is_droppable_ty_inner(ok, visiting)
                    || self.is_droppable_ty_inner(err, visiting)
            }
            Ty::Tuple(elems) => elems.iter().any(|e| self.is_droppable_ty_inner(e, visiting)),
            Ty::FixedArray(inner, _) => self.is_droppable_ty_inner(inner, visiting),
            Ty::Struct { name, .. } => {
                if !visiting.insert(name.clone()) {
                    return false;
                }
                self.structs.get(name).is_some_and(|st| {
                    st.fields
                        .iter()
                        .any(|(_, ft, _)| self.is_droppable_ty_inner(ft, visiting))
                })
            }
            _ => false,
        }
    }

    fn check_bitwise_binop(&mut self, op: BinOp, lt: &Ty, rt: &Ty, span: Span) -> Ty {
        let lb = lt.base_ty();
        let rb = rt.base_ty();
        if op == BinOp::Shl && matches!(lb, Ty::String) {
            return lb.clone();
        }
        if lb.is_unresolved() || rb.is_unresolved() {
            return if lb.is_unresolved() {
                rt.clone()
            } else {
                lt.clone()
            };
        }
        if lb.is_int() && rb.is_int() {
            return lt.clone();
        }
        let allow_bool_mask = matches!(op, BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor);
        let vec_elem_ok = |e: &Ty| {
            e.is_int() || e.is_unresolved() || (allow_bool_mask && matches!(e.base_ty(), Ty::Bool))
        };
        if let (Ty::SimdVec(e1, n1), Ty::SimdVec(e2, n2)) = (lb, rb) {
            if n1 == n2
                && vec_elem_ok(e1)
                && vec_elem_ok(e2)
                && (e1.base_ty() == e2.base_ty() || e1.is_unresolved() || e2.is_unresolved())
            {
                return lt.clone();
            }
        } else if let Ty::SimdVec(elem, _) = lb {
            if elem.is_int() && rb.is_int() {
                return lt.clone();
            }
        } else if let Ty::SimdVec(elem, _) = rb {
            if elem.is_int() && lb.is_int() {
                return rt.clone();
            }
        }
        let op_str = match op {
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
            _ => "&",
        };
        self.errors.push(Diagnostic::new(
            format!(
                "bitwise/shift operator `{op_str}` requires integer operands, found `{lt:?}` and `{rt:?}`"
            ),
            span,
        ));
        lt.clone()
    }

    fn check_compound_assign_op(&mut self, op: AssignOp, lhs_ty: &Ty, val_ty: &Ty, span: Span) {
        if lhs_ty.is_unresolved() || val_ty.is_unresolved() {
            return;
        }
        let bin_op = match op {
            AssignOp::AddAssign => BinOp::Add,
            AssignOp::SubAssign => BinOp::Sub,
            AssignOp::MulAssign => BinOp::Mul,
            AssignOp::DivAssign => BinOp::Div,
            _ => return,
        };
        let prev_errs = self.errors.len();
        let _ = self.check_arith_binop(bin_op, lhs_ty, val_ty, span);
        if self.errors.len() > prev_errs {
            if let Some(last) = self.errors.last_mut() {
                last.message = format!("type mismatch in compound assignment: {}", last.message);
            }
        } else if !val_ty.can_coerce_to(lhs_ty) {
            self.errors.push(Diagnostic::new(
                format!(
                    "type mismatch in compound assignment: left side has `{lhs_ty:?}`, right side has `{val_ty:?}`"
                ),
                span,
            ));
        }
    }

    fn extract_type_expr_ident(expr: &Expr) -> Option<&str> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.as_str()),
            ExprKind::FieldAccess { field, .. } => Some(field.as_str()),
            ExprKind::Path { member, .. } => Some(member.as_str()),
            ExprKind::Call { callee, .. } => Self::extract_type_expr_ident(callee),
            _ => None,
        }
    }

    fn extract_root_ident(expr: &Expr) -> Option<&str> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.as_str()),
            ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => {
                Self::extract_root_ident(base)
            }
            ExprKind::Call { callee, .. } => Self::extract_root_ident(callee),
            _ => None,
        }
    }

    fn extract_root_field_ref(expr: &Expr) -> Option<&str> {
        match &expr.kind {
            ExprKind::FieldRef(f) => Some(f.as_str()),
            ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => {
                Self::extract_root_field_ref(base)
            }
            ExprKind::Call { callee, .. } => Self::extract_root_field_ref(callee),
            _ => None,
        }
    }

    fn extract_root_key(expr: &Expr) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.clone()),
            ExprKind::FieldRef(f) => Some(format!("@{f}")),
            ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => {
                Self::extract_root_key(base)
            }
            ExprKind::Call { callee, .. } => Self::extract_root_key(callee),
            _ => None,
        }
    }

    fn parse_int_lit_ty(raw: &str) -> Ty {
        if raw.ends_with("_u128") {
            Ty::UInt128
        } else if raw.ends_with("_i128") {
            Ty::Int128
        } else if raw.ends_with("_bf16") {
            Ty::BFloat16
        } else if raw.ends_with("_f8e5m2") {
            Ty::Float8E5M2
        } else if raw.ends_with("_f8e4m3") || raw.ends_with("_f8") {
            Ty::Float8E4M3
        } else if raw.ends_with("_f4e2m1") || raw.ends_with("_f4") {
            Ty::Float4E2M1
        } else if raw.ends_with("_f16") {
            Ty::Float16
        } else if raw.ends_with("_f32") {
            Ty::Float32
        } else if raw.ends_with("_f64") {
            Ty::Float64
        } else if raw.ends_with("_u8") {
            Ty::UInt8
        } else if raw.ends_with("_u16") {
            Ty::UInt16
        } else if raw.ends_with("_u32") {
            Ty::UInt32
        } else if raw.ends_with("_u64") || raw.ends_with("_usize") || raw.ends_with("_size") {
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

    fn parse_float_lit_ty(raw: &str) -> Ty {
        if raw.ends_with("_bf16") {
            Ty::BFloat16
        } else if raw.ends_with("_f8e5m2") {
            Ty::Float8E5M2
        } else if raw.ends_with("_f8e4m3") || raw.ends_with("_f8") {
            Ty::Float8E4M3
        } else if raw.ends_with("_f4e2m1") || raw.ends_with("_f4") {
            Ty::Float4E2M1
        } else if raw.ends_with("_f16") {
            Ty::Float16
        } else if raw.ends_with("_f32") {
            Ty::Float32
        } else {
            Ty::Float64
        }
    }

    fn parse_usize_lit(raw: &str) -> Option<usize> {
        let mut s = raw;
        for suf in [
            "_u8", "_u16", "_u32", "_u64", "_i8", "_i16", "_i32", "_i64", "_usize", "_size",
        ] {
            if let Some(stripped) = s.strip_suffix(suf) {
                s = stripped;
                break;
            }
        }
        let clean = s.replace('_', "");
        if let Some(hex) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X")) {
            usize::from_str_radix(hex, 16).ok()
        } else if let Some(bin) = clean.strip_prefix("0b").or_else(|| clean.strip_prefix("0B")) {
            usize::from_str_radix(bin, 2).ok()
        } else if let Some(oct) = clean.strip_prefix("0o").or_else(|| clean.strip_prefix("0O")) {
            usize::from_str_radix(oct, 8).ok()
        } else {
            clean.parse::<usize>().ok()
        }
    }

    fn unify_type_param(
        &mut self,
        param_ty: &Ty,
        arg_ty: &Ty,
        subst: &mut HashMap<String, Ty>,
        fn_name: &str,
        span: Span,
    ) {
        if matches!(arg_ty, Ty::Unknown) {
            return;
        }
        match param_ty {
            Ty::TypeParam(tp) => {
                if let Some(existing) = subst.get(tp).cloned() {
                    if !matches!(existing, Ty::Unknown | Ty::TypeParam(_))
                        && !matches!(arg_ty, Ty::TypeParam(_))
                        && !arg_ty.can_coerce_to(&existing)
                        && !existing.can_coerce_to(arg_ty)
                    {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "type mismatch for generic parameter `{tp}` in call to `{fn_name}`: inferred `{existing:?}` and `{arg_ty:?}`"
                            ),
                            span,
                        ));
                    }
                } else if !matches!(arg_ty, Ty::TypeParam(_)) {
                    subst.insert(tp.clone(), arg_ty.clone());
                }
            }
            Ty::Array(p_in) => {
                if let Ty::Array(a_in) = arg_ty.base_ty() {
                    self.unify_type_param(p_in, a_in, subst, fn_name, span);
                }
            }
            Ty::FixedArray(p_in, _) => {
                if let Ty::FixedArray(a_in, _) = arg_ty.base_ty() {
                    self.unify_type_param(p_in, a_in, subst, fn_name, span);
                }
            }
            Ty::Option(p_in) => match arg_ty.base_ty() {
                Ty::Option(a_in) => self.unify_type_param(p_in, a_in, subst, fn_name, span),
                other => self.unify_type_param(p_in, other, subst, fn_name, span),
            },
            Ty::Result(p_ok, p_err) => {
                if let Ty::Result(a_ok, a_err) = arg_ty.base_ty() {
                    self.unify_type_param(p_ok, a_ok, subst, fn_name, span);
                    self.unify_type_param(p_err, a_err, subst, fn_name, span);
                }
            }
            Ty::Map(p_k, p_v) => {
                if let Ty::Map(a_k, a_v) = arg_ty.base_ty() {
                    self.unify_type_param(p_k, a_k, subst, fn_name, span);
                    self.unify_type_param(p_v, a_v, subst, fn_name, span);
                }
            }
            Ty::Pool(p_in) => {
                if let Ty::Pool(a_in) = arg_ty.base_ty() {
                    self.unify_type_param(p_in, a_in, subst, fn_name, span);
                }
            }
            Ty::Handle(p_in) => {
                if let Ty::Handle(a_in) = arg_ty.base_ty() {
                    self.unify_type_param(p_in, a_in, subst, fn_name, span);
                }
            }
            Ty::Tuple(p_elems) => {
                if let Ty::Tuple(a_elems) = arg_ty.base_ty() {
                    for (pe, ae) in p_elems.iter().zip(a_elems.iter()) {
                        self.unify_type_param(pe, ae, subst, fn_name, span);
                    }
                }
            }
            Ty::Fn {
                params: p_params,
                ret: p_ret,
            } => {
                if let Ty::Fn {
                    params: a_params,
                    ret: a_ret,
                } = arg_ty.base_ty()
                {
                    for (pp, ap) in p_params.iter().zip(a_params.iter()) {
                        self.unify_type_param(pp, ap, subst, fn_name, span);
                    }
                    self.unify_type_param(p_ret, a_ret, subst, fn_name, span);
                }
            }
            _ => {}
        }
    }

    fn infer_generic_subst(
        &mut self,
        sig: &FnSig,
        args: &[Arg],
        arg_tys: &[Ty],
        subst: &mut HashMap<String, Ty>,
        call_span: Span,
    ) {
        let n_params = sig.params.len();
        let mut used = vec![false; n_params];
        let mut pos_idx = 0usize;
        for (arg, arg_ty) in args.iter().zip(arg_tys.iter()) {
            let idx_opt = if let Some(aname) = &arg.name {
                sig.params.iter().position(|(_, p, _)| p == aname)
            } else {
                while pos_idx < n_params && used[pos_idx] {
                    pos_idx += 1;
                }
                if pos_idx < n_params {
                    let i = pos_idx;
                    pos_idx += 1;
                    Some(i)
                } else {
                    None
                }
            };
            if let Some(idx) = idx_opt {
                used[idx] = true;
                let param_ty = &sig.params[idx].2;
                self.unify_type_param(param_ty, arg_ty, subst, &sig.name, arg.span);
            } else {
                let _ = call_span;
            }
        }
    }

    fn concrete_type_name(ty: &Ty) -> Option<&str> {
        match ty.base_ty() {
            Ty::Int128 => Some("Int128"),
            Ty::Int64 => Some("Int64"),
            Ty::Int32 => Some("Int32"),
            Ty::Int16 => Some("Int16"),
            Ty::Int8 => Some("Int8"),
            Ty::UInt128 => Some("UInt128"),
            Ty::UInt64 => Some("UInt64"),
            Ty::UInt32 => Some("UInt32"),
            Ty::UInt16 => Some("UInt16"),
            Ty::UInt8 => Some("UInt8"),
            Ty::Float64 => Some("Float64"),
            Ty::Float32 => Some("Float32"),
            Ty::Float16 => Some("Float16"),
            Ty::BFloat16 => Some("BFloat16"),
            Ty::Bool => Some("Bool"),
            Ty::Char => Some("Char"),
            Ty::String => Some("String"),
            Ty::Str => Some("Str"),
            Ty::Bytes => Some("Bytes"),
            Ty::Struct { name, .. } => Some(name.as_str()),
            Ty::Enum(name) => Some(name.as_str()),
            _ => None,
        }
    }

    fn is_builtin_prelude_trait_satisfied(ty: &Ty, trait_name: &str) -> bool {
        matches!(
            (ty.base_ty(), trait_name),
            (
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
                    | Ty::Bool
                    | Ty::Char
                    | Ty::String
                    | Ty::Str,
                "Equatable" | "Comparable" | "Hashable" | "Printable"
            )
        )
    }

    fn check_generic_bounds(
        &mut self,
        generics: &[GenericParam],
        subst: &HashMap<String, Ty>,
        fn_name: &str,
        span: Span,
    ) {
        for gp in generics {
            if let GenericParam::Type { name, bounds, .. } = gp {
                let Some(concrete_ty) = subst.get(name) else {
                    continue;
                };
                let Some(tname) = Self::concrete_type_name(concrete_ty) else {
                    continue;
                };
                for bound in bounds {
                    let bound_names: Vec<String> = match &bound.kind {
                        TypeKind::Sum(parts) => parts.iter().map(|p| self.type_name(p)).collect(),
                        _ => vec![self.type_name(bound)],
                    };
                    for bname in bound_names {
                        if bname.is_empty() || !self.traits.contains_key(&bname) {
                            continue;
                        }
                        let ok = self
                            .trait_impls
                            .get(tname)
                            .is_some_and(|s| s.contains(&bname))
                            || Self::is_builtin_prelude_trait_satisfied(concrete_ty, &bname)
                            || (bname == "Iterator"
                                && self
                                    .methods
                                    .contains_key(&(tname.to_string(), "next!".to_string())));
                        if !ok {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "type `{tname}` does not satisfy trait bound `{bname}` for generic parameter `{name}` in call to `{fn_name}`"
                                ),
                                span,
                            ));
                        }
                    }
                }
            }
        }
    }

    fn is_irrefutable_pattern(&self, pat: &Pattern) -> bool {
        match pat {
            Pattern::Wildcard => true,
            Pattern::Ident(n) => !self.consts.contains_key(n),
            Pattern::Tuple(ps) => ps.iter().all(|p| self.is_irrefutable_pattern(p)),
            Pattern::Or(ps) => ps.iter().any(|p| self.is_irrefutable_pattern(p)),
            Pattern::Literal(_) | Pattern::Range { .. } | Pattern::Variant { .. } => false,
        }
    }

    fn collect_covered_patterns(
        &self,
        pat: &Pattern,
        scrutinee_ty: &Ty,
        has_catchall: &mut bool,
        variants: &mut HashSet<String>,
        bools: &mut HashSet<bool>,
    ) {
        match pat {
            Pattern::Wildcard => *has_catchall = true,
            Pattern::Ident(n) => {
                if !self.consts.contains_key(n) {
                    *has_catchall = true;
                }
            }
            Pattern::Or(ps) => {
                for p in ps {
                    self.collect_covered_patterns(p, scrutinee_ty, has_catchall, variants, bools);
                }
            }
            Pattern::Variant { path, args } => {
                if self.is_const_pattern_variant(path, args, scrutinee_ty) {
                    return;
                }
                if args.iter().all(|p| self.is_irrefutable_pattern(p)) {
                    if let Some(last) = path.last() {
                        variants.insert(last.clone());
                    }
                }
            }
            Pattern::Literal(Expr {
                kind: ExprKind::BoolLit(b),
                ..
            }) => {
                bools.insert(*b);
            }
            Pattern::Literal(Expr {
                kind: ExprKind::Nil,
                ..
            }) => {
                variants.insert("None".to_string());
            }
            _ => {}
        }
    }

    fn check_match_exhaustiveness(&mut self, scrutinee_ty: &Ty, arms: &[MatchArm], span: Span) {
        let mut has_catchall = false;
        let mut covered_variants = HashSet::new();
        let mut covered_bools = HashSet::new();
        for arm in arms {
            self.collect_covered_patterns(
                &arm.pattern,
                scrutinee_ty,
                &mut has_catchall,
                &mut covered_variants,
                &mut covered_bools,
            );
        }
        if has_catchall {
            return;
        }
        match scrutinee_ty.base_ty() {
            Ty::Enum(ename) => {
                if let Some(all_variants) = self.enums.get(ename) {
                    let missing: Vec<&str> = all_variants
                        .iter()
                        .filter(|v| !covered_variants.contains(v.as_str()))
                        .map(|s| s.as_str())
                        .collect();
                    if !missing.is_empty() {
                        self.errors.push(Diagnostic::new(
                            format!(
                                "non-exhaustive `match` on enum `{ename}`: missing variant(s) {}",
                                missing.join(", ")
                            ),
                            span,
                        ));
                    }
                }
            }
            Ty::Option(_) => {
                let mut missing = Vec::new();
                if !covered_variants.contains("Some") {
                    missing.push("Some(_)");
                }
                if !covered_variants.contains("None") {
                    missing.push("None");
                }
                if !missing.is_empty() {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "non-exhaustive `match` on `Option`: missing {}",
                            missing.join(", ")
                        ),
                        span,
                    ));
                }
            }
            Ty::Result(_, _) => {
                let mut missing = Vec::new();
                if !covered_variants.contains("Ok") {
                    missing.push("Ok(_)");
                }
                if !covered_variants.contains("Err") {
                    missing.push("Err(_)");
                }
                if !missing.is_empty() {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "non-exhaustive `match` on `Result`: missing {}",
                            missing.join(", ")
                        ),
                        span,
                    ));
                }
            }
            Ty::Bool => {
                let mut missing = Vec::new();
                if !covered_bools.contains(&true) {
                    missing.push("true");
                }
                if !covered_bools.contains(&false) {
                    missing.push("false");
                }
                if !missing.is_empty() {
                    self.errors.push(Diagnostic::new(
                        format!(
                            "non-exhaustive `match` on `Bool`: missing {}",
                            missing.join(", ")
                        ),
                        span,
                    ));
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone)]
struct FnCtx {
    self_struct: Option<String>,
    ret_ty: Ty,
    uses_clause: Option<HashMap<String, bool>>,
    in_loop: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_view_field_inside_persistent_struct() {
        let src = r#"
module BadStruct
struct User
  name: StrView
end
"#;
        let errs = check_str(src).expect_err("persistent struct storing StrView must fail MVS check");
        assert!(errs[0].message.contains("second-class view"));
    }

    #[test]
    fn allows_view_field_inside_view_struct() {
        let src = r#"
module GoodView
view struct Packet
  header: StrView
  payload: Bytes
end
"#;
        check_str(src).expect("view struct holding StrView/Bytes must pass");
    }

    #[test]
    fn rejects_returning_view_derived_from_local() {
        let src = r#"
module BadEscape
def leaked -> StrView
  local_s = "hello #{1 + 2}"
  local_s.trim
end
"#;
        let errs = check_str(src).expect_err("returning view of local owned variable must fail");
        assert!(errs[0].message.contains("view escape"));
    }

    #[test]
    fn rejects_mutable_aliasing_in_same_call() {
        let src = r#"
module BadAlias
struct Account
  balance: UInt64
end
def transfer!(mut a: Account, mut b: Account)
  a.balance += 1
  b.balance -= 1
end
def main
  acc = Account.new(balance: 100)
  transfer!(mut acc, mut acc)
end
"#;
        let errs = check_str(src).expect_err("double mut alias must be rejected");
        assert!(errs[0].message.contains("mutable aliasing"));
    }

    #[test]
    fn rejects_use_after_move() {
        let src = r#"
module BadMove
struct Boxed
  val: Int64
end
def consume(take b: Boxed) -> Int64 = b.val
def main -> Int64
  x = Boxed.new(val: 10)
  y = consume(take x)
  y + x.val
end
"#;
        let errs = check_str(src).expect_err("use after take must be rejected");
        assert!(errs[0].message.contains("use of moved value"));
    }

    #[test]
    fn rejects_heap_allocation_in_no_alloc_module() {
        let src = r#"
module Embedded
  no_alloc
def bad -> String
  mut buf = String.new
  buf.push!("x")
  buf
end
"#;
        let errs = check_str(src).expect_err("String.new in no_alloc must fail");
        assert!(errs[0].message.contains("no_alloc"));
    }

    #[test]
    fn allows_no_alloc_safe_builtins_and_rejects_allocating_ones() {
        let good = r#"
module EmbeddedOk
  no_alloc
def compute(s: StrView, x: Float64, bits: UInt64) -> Float64
  v = Math.sqrt(x) + s.to_f64
  _c = Bits.popcount(bits) + Bits.clz(bits) + Bits.ctz(bits)
  _t = Clock.monotonic_ns
  _n = Env.args_count
  _has = Env.has?("PATH")
  _eq = s.casecmp?("3.14")
  _idx = s.rindex_of('.')
  v.abs
end
"#;
        check_str(good).expect("no_alloc-safe builtins must pass");

        let bad_fmt = r#"
module EmbeddedBadFmt
  no_alloc
def bad(x: Float64) -> String
  Math.fmt_f64(x, 2)
end
"#;
        let errs = check_str(bad_fmt).expect_err("Math.fmt_f64 in no_alloc must fail");
        assert!(errs[0].message.contains("no_alloc"));

        let bad_env = r#"
module EmbeddedBadEnv
  no_alloc
def bad -> String
  Env.get("HOME")
end
"#;
        let errs2 = check_str(bad_env).expect_err("Env.get in no_alloc must fail");
        assert!(errs2[0].message.contains("no_alloc"));
    }

    #[test]
    fn rejects_missing_trait_method() {
        let src = r#"
module BadTrait
trait Greeter
  def greet -> String
end
struct Bot
  id: Int64
end
impl Greeter for Bot
end
"#;
        let errs = check_str(src).expect_err("missing trait method must fail");
        assert!(errs[0].message.contains("missing required method `greet`"));
    }

    #[test]
    fn typechecks_all_six_example_files() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("examples");
        let mut entries: Vec<_> = std::fs::read_dir(&dir)
            .expect("examples dir")
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "dm"))
            .collect();
        entries.sort();
        assert!(entries.len() >= 6);
        for path in entries {
            let src = std::fs::read_to_string(&path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            if let Err(errs) = check_str(&src) {
                let rendered: Vec<_> = errs.iter().map(|e| e.render(&name, &src)).collect();
                panic!("Typecheck failed for {name}:\n{}", rendered.join("\n\n"));
            }
        }
    }

    #[test]
    fn typechecks_phase0_builtins_and_generic_array_preservation() {
        let ok_src = r#"
module Phase0Builtins

def slice_from_param(ptr: RawPtr, len: Size) -> Bytes
  Ffi.bytes_from_ptr(ptr, len)
end

def main
  u1: Unit = Clock.sleep_ms(5)
  u2: Unit = Clock.sleep_ns(1000)
  u3: Unit = eprint("diagnostic")

  buf = Array[UInt8].with_capacity(32)
  u4: Unit = buf.resize!(16)
  p: RawPtr = buf.as_mut_ptr
  b: Bytes = Ffi.bytes_from_ptr(p, 16)
  s: String = Ffi.string_from_ptr(p, 16)
  n: Size = b.size
  m: Size = s.size

  nums = Array[Int64].new
  p2: RawPtr = nums.as_mut_ptr
  _done = (u1, u2, u3, u4, n, m, p2)
end
"#;
        check_str(ok_src).expect("Phase 0 builtins must typecheck cleanly");

        let bad_bytes = r#"
module BadBytes
def bad(p: RawPtr)
  x: Int64 = Ffi.bytes_from_ptr(p, 4)
end
"#;
        let errs = check_str(bad_bytes).expect_err("Bytes must not coerce to Int64");
        assert!(errs[0].message.contains("type mismatch"));

        let bad_eprint = r#"
module BadEprint
def bad
  x: Int64 = eprint("err")
end
"#;
        let errs2 = check_str(bad_eprint).expect_err("eprint returns Unit, not Int64");
        assert!(errs2[0].message.contains("type mismatch"));

        let bad_sleep = r#"
module BadSleep
def bad
  x: Int64 = Clock.sleep_ms(10)
end
"#;
        let errs3 = check_str(bad_sleep).expect_err("Clock.sleep_ms returns Unit, not Int64");
        assert!(errs3[0].message.contains("type mismatch"));
    }

    #[test]
    fn no_alloc_allows_phase0_safe_builtins_and_rejects_allocating_ones() {
        let good = r#"
module EmbeddedPhase0Ok
  no_alloc

def poll(buf: Array[UInt8], n: Size) -> Bytes
  Clock.sleep_ms(1)
  Clock.sleep_ns(500)
  eprint("tick")
  p: RawPtr = buf.as_mut_ptr
  Ffi.bytes_from_ptr(p, n)
end
"#;
        check_str(good).expect("no_alloc-safe Phase 0 builtins must pass");

        let bad_str_ptr = r#"
module EmbeddedBadStringFromPtr
  no_alloc
def bad(p: RawPtr, n: Size) -> String
  Ffi.string_from_ptr(p, n)
end
"#;
        let errs = check_str(bad_str_ptr).expect_err("Ffi.string_from_ptr in no_alloc must fail");
        assert!(errs[0].message.contains("no_alloc"));

        let bad_resize = r#"
module EmbeddedBadResize
  no_alloc
def bad(mut buf: Array[UInt8])
  buf.resize!(64)
end
"#;
        let errs2 = check_str(bad_resize).expect_err("Array.resize! in no_alloc must fail");
        assert!(errs2[0].message.contains("no_alloc"));
    }

    #[test]
    fn extern_spec_accepts_mut_args_for_ffi_types() {
        let src = r#"
module ExternMutArgs

extern_spec("sys")
  def fill_all(
    mut a: Int32,
    mut b: Int64,
    mut s: String,
    mut arr: Array[UInt8],
    mut view: StrView,
    mut ptr: RawPtr
  ) -> Int32 as "sys_fill_all"
end

def run -> Int32
  a: Int32 = 1
  b: Int64 = 2
  s: String = "hello"
  arr = Array[UInt8].new
  view: StrView = "world"
  ptr: RawPtr = Ffi.null
  rc: Int32 = trusted(reason: "test extern_spec mut args") do
    sys.fill_all(mut a, mut b, mut s, mut arr, mut view, mut ptr)
  end
  rc
end
"#;
        check_str(src).expect("extern_spec with mut args must typecheck cleanly");
    }

    #[test]
    fn file_struct_coexists_with_legacy_file_builtins() {
        let src = r#"
module FsCoexist

struct File
  fd: Int32
end

impl File
  pub def open(path: StrView) -> Result[File, StrView]
    Ok(File.new(fd: 3))
  end

  pub def create(path: StrView) -> Result[File, StrView]
    Ok(File.new(fd: 4))
  end

  pub def open_with(path: StrView, flags: Int32) -> Result[File, StrView]
    Ok(File.new(fd: 5))
  end

  pub def read!(mut buf: Array[UInt8]) -> Int64
    @fd.to_i64
  end

  pub def write!(data: StrView) -> Int64
    data.size
  end
end

def main
  # Legacy 6 File.* builtins continue to work
  s: String = File.read("a.txt")
  ok: Bool = File.exists?("a.txt")
  sz: Int64 = File.size("a.txt")

  # Struct File constructors, static methods, and instance methods work without conflict
  f0: File = File.new(fd: 1)
  r1: Result[File, StrView] = File.open("a.txt")
  r2: Result[File, StrView] = File.create("b.txt")
  r3: Result[File, StrView] = File.open_with("c.txt", 0)
  f1: File = r1.unwrap
  buf = Array[UInt8].new
  n1: Int64 = f1.read!(mut buf)
  n2: Int64 = f0.write!("hi")
  _all = (s, ok, sz, r2, r3, n1, n2)
end
"#;
        check_str(src).expect("struct File and legacy File.* builtins must coexist cleanly");
    }

    #[test]
    fn default_trait_methods_enumerable_yield_and_array_methods() {
        let src = r#"
module EnumTest

trait Iterator[T]
  def next! -> Option[T]
end

trait Enumerable[T]
  def each

  def select -> Array[T]
    out = Array[T].new
    each do |x|
      if yield x
        out.push!(x)
      end
    end
    out
  end

  def find -> Option[T]
    each do |x|
      return Some(x) if yield x
    end
    None
  end

  def any? -> Bool
    each do |x|
      return true if yield x
    end
    false
  end

  def count -> Int64
    n = 0
    each do |_x|
      n += 1
    end
    n
  end

  def sum -> T
    acc = 0
    each do |x|
      acc += x
    end
    acc
  end
end

struct RangeIter
  cur: Int64
  stop: Int64
end

impl RangeIter
  pub def next! -> Option[Int64]
    return None if @cur >= @stop
    v = @cur
    @cur += 1
    Some(v)
  end

  pub def sum -> Int64
    @stop - @cur
  end
end

impl Iterator[Int64] for RangeIter
end

impl Enumerable[Int64] for RangeIter
  def each
    while true
      if v = next!
        yield v
      else
        break
      end
    end
  end
end

def main
  r = RangeIter.new(cur: 0, stop: 5)
  evens: Array[Int64] = r.select { |x| x % 2 == 0 }
  found: Option[Int64] = r.find { |x| x > 2 }
  has_any: Bool = r.any? { |x| x == 3 }
  cnt: Int64 = r.count
  total: Int64 = r.sum

  nums = [1, 2, 3, 4]
  f: Int64 = nums.first
  l: Int64 = nums.last
  s: Int64 = nums.sum
  c: Int64 = nums.count
  a: Bool = nums.any? { |x| x > 2 }
  al: Bool = nums.all? { |x| x > 0 }
  no: Bool = nums.none? { |x| x < 0 }
  ct: Bool = nums.contains?(2)
  fd: Option[Int64] = nums.find { |x| x == 2 }
  sel: Array[Int64] = nums.select { |x| x > 1 }
  rej: Array[Int64] = nums.reject { |x| x > 2 }
  tk: Array[Int64] = nums.take(2)
  dr: Array[Int64] = nums.drop(1)
  ta: Array[Int64] = nums.to_a
  u1: Unit = nums.each { |x| puts(x) }
  u2: Unit = nums.each_with_index { |x, i| puts(x + i) }
  red: Int64 = nums.reduce(0) { |acc, x| acc + x }
  inj: Int64 = nums.inject(1) { |acc, x| acc * x }
  _keep = (evens, found, has_any, cnt, total, f, l, s, c, a, al, no, ct, fd, sel, rej, tk, dr, ta, u1, u2, red, inj)
end
"#;
        let checked = check_str(src).expect("default trait methods & array methods must pass");
        assert_eq!(
            checked.methods[&("RangeIter".to_string(), "select".to_string())].ret,
            Ty::Array(Box::new(Ty::Int64))
        );
        assert_eq!(
            checked.methods[&("RangeIter".to_string(), "find".to_string())].ret,
            Ty::Option(Box::new(Ty::Int64))
        );
        assert_eq!(
            checked.methods[&("RangeIter".to_string(), "any?".to_string())].ret,
            Ty::Bool
        );
        assert_eq!(
            checked.methods[&("RangeIter".to_string(), "sum".to_string())].ret,
            Ty::Int64
        );

        let missing_req = r#"
module MissingReq
trait Enumerable[T]
  def each
  def count -> Int64
    0
  end
end
struct Empty
  x: Int64
end
impl Enumerable[Int64] for Empty
end
"#;
        let errs = check_str(missing_req).expect_err("missing required `each` must fail");
        assert!(errs[0].message.contains("missing required method `each`"));
    }

    #[test]
    fn for_loops_element_inference_and_break_next_scope() {
        let src = r#"
module ForTest

trait Iterator[T]
  def next! -> Option[T]
end

struct Counter
  n: Int64
end

impl Iterator[Int64] for Counter
  def next! -> Option[Int64]
    Some(@n)
  end
end

def main
  sum = 0
  for i in 0..10
    next if i == 2
    break if i == 8
    v: Int64 = i
    sum += v
  end

  arr = [10, 20, 30]
  for x in arr
    n: Int64 = x
    sum += n
  end

  s: StrView = "hi"
  for b in s
    byte: UInt8 = b
    sum += byte.to_i64
  end

  c = Counter.new(n: 1)
  for cv in c
    n: Int64 = cv
    sum += n
    break
  end

  m = { "a" => 1, "b" => 2 }
  for (k, v) in m
    ks: String = k
    vi: Int64 = v
    sum += vi + ks.size.to_i64
  end
end
"#;
        check_str(src).expect("for loops with element inference and break/next must pass");

        let bad_elem = r#"
module BadForElem
def main
  for x in [1, 2, 3]
    s: Bool = x
  end
end
"#;
        let errs = check_str(bad_elem).expect_err("wrong element type in `for` must fail");
        assert!(errs[0].message.contains("type mismatch"));

        let bad_break = r#"
module BadBreak
def main
  break
end
"#;
        let errs2 = check_str(bad_break).expect_err("`break` outside loop must fail");
        assert!(errs2[0].message.contains("outside of a loop"));
    }

    #[test]
    fn match_or_range_patterns_in_op_coalesce_assign_or_block_and_swap() {
        let src = r#"
module SugarTest

struct Boxed
  val: Int64
end

def classify(n: Int64, opt: Option[Int64]) -> Int64
  tag = case n
  when 1, 2, 3
    10
  when 4..=10
    20
  when 11...20
    30
  when _
    40
  end

  b1: Bool = n in 0..10
  b2: Bool = n in (1, 2, 3)
  b3: Bool = n in [1, 2, 3]
  b4: Bool = "a" in "abc"
  m = { "k" => 1 }
  b5: Bool = "k" in m

  x: Option[Int64] = opt
  x ??= 42
  x ??= Some(7)

  v: Int64 = x or do
    puts("missing")
    return 0
  end

  v2: Int64 = opt or do
    puts("fallback")
    99
  end

  # Parallel tuple swap (including non-Copy structs!) and multi-assign swap
  a = Boxed.new(val: 1)
  b = Boxed.new(val: 2)
  a, b = b, a
  arr = [1, 2, 3]
  arr[0], arr[1] = arr[1], arr[0]

  _use = (b1, b2, b3, b4, b5, a.val, b.val)
  tag + v + v2
end
"#;
        check_str(src).expect("new syntax sugar features must typecheck cleanly");

        let bad_in = r#"
module BadIn
def f -> Bool
  1 in 42
end
"#;
        let errs = check_str(bad_in).expect_err("`in` with Int64 RHS must fail");
        assert!(errs[0].message.contains("right-hand side of `in`"));

        let bad_coalesce = r#"
module BadCoalesce
def f
  x: Int64 = 1
  x ??= 2
end
"#;
        let errs2 = check_str(bad_coalesce).expect_err("`??=` on non-Option must fail");
        assert!(errs2[0].message.contains("Option[T]"));

        let bad_or_pat = r#"
module BadOrPat
def f(opt: Option[Int64]) -> Int64
  match opt
  when Some(x), None
    1
  when _
    0
  end
end
"#;
        let errs3 = check_str(bad_or_pat).expect_err("inconsistent bindings in or-pattern must fail");
        assert!(errs3[0].message.contains("same set of variables"));
    }

    #[test]
    fn struct_update_with_and_map_literals() {
        let src = r#"
module UpdateMapTest

struct Config
  host: String
  port: Int64
  tls: Bool
end

def main
  c1 = Config.new(host: "localhost", port: 8080, tls: false)
  c2: Config = c1 with { port: 9090, tls: true }

  m: Map[String, Int64] = { "a" => 1, "b" => 2 }
  empty: Map[String, Int64] = {}
  v: Option[Int64] = m.get("a")
  has: Bool = m.has?("a")
  _keep = (c2, empty, v, has)
end
"#;
        check_str(src).expect("struct update and map literals must typecheck cleanly");

        let bad_field = r#"
module BadUpdateField
struct Cfg
  port: Int64
end
def f(c: Cfg) -> Cfg
  c with { bogus: 1 }
end
"#;
        let errs = check_str(bad_field).expect_err("unknown field in `with` must fail");
        assert!(errs[0].message.contains("unknown field `bogus`"));

        let bad_field_ty = r#"
module BadUpdateTy
struct Cfg
  port: Int64
end
def f(c: Cfg) -> Cfg
  c with { port: true }
end
"#;
        let errs2 = check_str(bad_field_ty).expect_err("wrong field type in `with` must fail");
        assert!(errs2[0].message.contains("type mismatch"));

        let bad_map_ty = r#"
module BadMapTy
def f
  m: Map[String, Bool] = { "a" => 1 }
end
"#;
        let errs3 = check_str(bad_map_ty).expect_err("Map[String, Int64] != Map[String, Bool]");
        assert!(errs3[0].message.contains("type mismatch"));

        let bad_map_no_alloc = r#"
module NoAllocMap
  no_alloc
def f
  _m = { "a" => 1 }
end
"#;
        let errs4 = check_str(bad_map_no_alloc).expect_err("map literal in no_alloc must fail");
        assert!(errs4[0].message.contains("no_alloc"));
    }

    #[test]
    fn default_params_struct_destructuring_and_array_spread() {
        let src = r#"
module TsErgonomicsTest

struct Config
  host: String
  port: Int64
  tls: Bool
end

def connect(host: StrView, port: Int64 = 8080, timeout: Int64 = 5000) -> Int64
  port + timeout + host.size
end

def main
  r1: Int64 = connect("localhost")
  r2: Int64 = connect("localhost", 9090)
  r3: Int64 = connect("localhost", timeout: 1000)
  r4: Int64 = connect("localhost", 443, 2500)

  cfg = Config.new(host: "example.com", port: 443, tls: true)
  { host, port } = cfg
  h_chk: String = host
  p_chk: Int64 = port
  { host: h2, tls: is_tls } = cfg
  h2_chk: String = h2
  t_chk: Bool = is_tls

  a = [1, 2]
  b = [4, 5]
  combined: Array[Int64] = [...a, 3, ...b]
  _all = (r1, r2, r3, r4, h_chk, p_chk, h2_chk, t_chk, combined)
end
"#;
        check_str(src).expect("default params, struct destructuring, and spread must pass");

        let missing_req = r#"
module MissingReqArg
def connect(host: StrView, port: Int64 = 8080) -> Int64
  port
end
def main -> Int64
  connect()
end
"#;
        let errs = check_str(missing_req).expect_err("missing required arg must fail");
        assert!(errs[0].message.contains("missing required argument `host`"));

        let bad_default = r#"
module BadDefault
def connect(port: Int64 = true) -> Int64
  port
end
"#;
        let errs2 = check_str(bad_default).expect_err("default expr type mismatch must fail");
        assert!(errs2[0].message.contains("default value for parameter `port`"));

        let bad_destr_field = r#"
module BadDestr
struct Cfg
  port: Int64
end
def f(c: Cfg)
  { nope } = c
end
"#;
        let errs3 = check_str(bad_destr_field).expect_err("unknown destructured field must fail");
        assert!(errs3[0].message.contains("unknown field `nope`"));

        let bad_spread = r#"
module BadSpread
def f
  x = 42
  _a = [...x]
end
"#;
        let errs4 = check_str(bad_spread).expect_err("spreading non-array must fail");
        assert!(errs4[0].message.contains("cannot spread non-array"));
    }

    #[test]
    fn option_control_flow_narrowing() {
        let src = r#"
module NarrowTest

struct User
  age: Int64
end

def guard_eq_nil(x: Option[Int64]) -> Int64
  return 0 if x == nil
  y: Int64 = x + 1
  y
end

def guard_none_q(x: Option[Int64]) -> Int64
  return 0 if x.none?
  y: Int64 = x + 2
  y
end

def guard_unless_ne_nil(x: Option[Int64]) -> Int64
  return 0 unless x != nil
  y: Int64 = x + 3
  y
end

def guard_unless_some_q(x: Option[Int64]) -> Int64
  return 0 unless x.some?
  y: Int64 = x + 4
  y
end

def if_narrowing(x: Option[Int64], u: Option[User]) -> Int64
  a = if x != nil
    v: Int64 = x
    v
  else
    0
  end

  b = if x.some?
    v: Int64 = x
    v
  else
    0
  end

  c = if x == nil
    0
  else
    v: Int64 = x
    v
  end

  d = if x.none?
    0
  else
    v: Int64 = x
    v
  end

  e = if u != nil && u.age > 0
    u.age
  else
    0
  end

  a + b + c + d + e
end

def reassign_narrowed_to_none(opt: Option[Int64]) -> Int64
  x: Option[Int64] = opt
  return 0 if x == nil
  v: Int64 = x
  x = None
  x ??= 10
  v
end
"#;
        check_str(src).expect("Option control-flow narrowing and reassignment must pass");

        let unnarrowed = r#"
module UnnarrowedBad
def f(x: Option[Int64]) -> Int64
  y: Int64 = x
  y
end
"#;
        let errs = check_str(unnarrowed).expect_err("Option[Int64] must not coerce to Int64");
        assert!(errs[0].message.contains("type mismatch"));

        let reassigned_none_then_used = r#"
module ReassignedNoneBad
def f(opt: Option[Int64]) -> Int64
  x: Option[Int64] = opt
  return 0 if x == nil
  x = None
  y: Int64 = x
  y
end
"#;
        let errs2 = check_str(reassigned_none_then_used)
            .expect_err("using narrowed var as T after `x = None` must fail");
        assert!(errs2[0].message.contains("type mismatch"));
    }

    #[test]
    fn typechecks_all_stdlib_files() {
        let std_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("std");
        let mut files = Vec::new();
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("read std dir").flatten() {
                let p = entry.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|e| e == "dm") {
                    out.push(p);
                }
            }
        }
        walk(&std_root, &mut files);
        files.sort();
        assert!(!files.is_empty());
        for path in files {
            if let Err(errs) = load_and_check(&path, Some(&std_root)) {
                let src = std::fs::read_to_string(&path).unwrap_or_default();
                let name = path.display().to_string();
                let rendered: Vec<_> = errs.iter().map(|e| e.render(&name, &src)).collect();
                panic!("Typecheck failed for stdlib file {name}:\n{}", rendered.join("\n\n"));
            }
        }
    }

    #[test]
    fn rejects_views_hidden_in_nested_containers_and_refined_types() {
        let refined_view = r#"
module BadRefinedView
type NonEmptyStr = StrView where s.size > 0
struct Holder
  s: NonEmptyStr
end
"#;
        let errs = check_str(refined_view).expect_err("refined StrView inside persistent struct must fail");
        assert!(errs[0].message.contains("second-class view"));

        let fixed_arr_view = r#"
module BadFixedView
struct Holder
  parts: FixedArray[StrView, 4]
end
"#;
        let errs2 = check_str(fixed_arr_view).expect_err("FixedArray[StrView, 4] in persistent struct must fail");
        assert!(errs2[0].message.contains("second-class view"));

        let map_view = r#"
module BadMapView
struct Holder
  m: Map[String, StrView]
end
"#;
        let errs3 = check_str(map_view).expect_err("Map[String, StrView] in persistent struct must fail");
        assert!(errs3[0].message.contains("second-class view"));

        let nested_arr_view = r#"
module BadNestedArrView
struct Holder
  xs: Option[Array[StrView]]
end
"#;
        let errs4 = check_str(nested_arr_view).expect_err("Option[Array[StrView]] in persistent struct must fail");
        assert!(errs4[0].message.contains("second-class view"));
    }

    #[test]
    fn view_escape_in_elsif_rejected_and_param_view_match_allowed() {
        let bad_elsif = r#"
module BadElsifEscape
def leak(x: Int64, s: StrView) -> StrView
  if x == 1
    s
  elsif x == 2
    local_s = "tmp #{x}"
    local_s.as_str
  else
    s
  end
end
"#;
        let errs = check_str(bad_elsif).expect_err("leaking local view in elsif must fail");
        assert!(errs[0].message.contains("view escape"));

        let good_match = r#"
module GoodMatchView
def pick(a: StrView, b: StrView, flag: Bool) -> StrView
  match flag
  when true then a
  when false then b
  end
end
"#;
        check_str(good_match).expect("returning param view from match must pass");
    }

    #[test]
    fn checks_return_types_branch_types_and_missing_return_values() {
        let bad_tail = r#"
module BadTail
def foo -> Int64
  "not an int"
end
"#;
        let errs = check_str(bad_tail).expect_err("returning String from Int64 fn must fail");
        assert!(errs[0].message.contains("return type mismatch"));

        let bad_ret = r#"
module BadRet
def foo(c: Bool) -> Bool
  return "nope" if c
  true
end
"#;
        let errs2 = check_str(bad_ret).expect_err("guarded return of String from Bool fn must fail");
        assert!(errs2[0].message.contains("return type mismatch"));

        let bare_ret = r#"
module BareRet
def foo -> Int64
  return
end
"#;
        let errs3 = check_str(bare_ret).expect_err("bare return in Int64 fn must fail");
        assert!(errs3[0].message.contains("missing return value"));

        let bad_branch = r#"
module BadBranch
def foo(c: Bool) -> Int64
  if c
    1
  else
    "oops"
  end
end
"#;
        let errs4 = check_str(bad_branch).expect_err("mismatched if/else branch types must fail");
        assert!(errs4[0].message.contains("type mismatch"));
    }

    #[test]
    fn mvs_aliasing_receiver_fieldref_take_and_move_propagation() {
        let field_alias = r#"
module FieldAlias
struct Acc
  bal: Int64
end
struct Bank
  a: Acc
end
def swap!(mut x: Acc, mut y: Acc)
  x.bal += y.bal
end
impl Bank
  def bad
    swap!(mut @a, mut @a)
  end
end
"#;
        let errs = check_str(field_alias).expect_err("mut @a aliased twice must fail");
        assert!(errs[0].message.contains("mutable aliasing"));

        let recv_alias = r#"
module RecvAlias
struct Acc
  bal: Int64
end
impl Acc
  def merge!(mut other: Acc)
    @bal += other.bal
  end
end
def bad
  a = Acc.new(bal: 10)
  a.merge!(mut a)
end
"#;
        let errs2 = check_str(recv_alias).expect_err("receiver aliasing mut arg must fail");
        assert!(errs2[0].message.contains("MVS rule"));

        let take_borrow = r#"
module TakeBorrow
struct Boxed
  val: Int64
end
def both(a: Boxed, take b: Boxed) -> Int64 = a.val + b.val
def bad -> Int64
  x = Boxed.new(val: 1)
  both(x, take x)
end
"#;
        let errs3 = check_str(take_borrow).expect_err("borrowing and taking same var in call must fail");
        assert!(errs3[0].message.contains("MVS rule"));

        let moved_in_if = r#"
module MoveInIf
struct Boxed
  val: Int64
end
def consume(take b: Boxed) -> Int64 = b.val
def bad(c: Bool) -> Int64
  x = Boxed.new(val: 1)
  if c
    _ = consume(take x)
  end
  x.val
end
"#;
        let errs4 = check_str(moved_in_if).expect_err("use after conditional move in if must fail");
        assert!(errs4[0].message.contains("use of moved value"));

        let moved_in_loop = r#"
module MoveInLoop
struct Boxed
  val: Int64
end
def consume(take b: Boxed) -> Int64 = b.val
def bad(n: Int64)
  x = Boxed.new(val: 1)
  i = 0
  while i < n
    _ = consume(take x)
    i += 1
  end
end
"#;
        let errs5 = check_str(moved_in_loop).expect_err("moving outer var inside loop must fail");
        assert!(errs5[0].message.contains("use of moved value"));

        // Moving inside a diverging `if` branch is safe after the `if`!
        let safe_diverging_move = r#"
module SafeDivMove
struct Boxed
  val: Int64
end
def consume(take b: Boxed) -> Int64 = b.val
def ok(c: Bool) -> Int64
  x = Boxed.new(val: 1)
  if c
    return consume(take x)
  end
  x.val
end
"#;
        check_str(safe_diverging_move).expect("move in diverging if branch is safe on fallthrough");
    }

    #[test]
    fn option_narrowing_invalidated_across_if_and_uses_read_only_enforced() {
        let bad_narrow = r#"
module BadNarrowIf
def f(opt: Option[Int64], c: Bool) -> Int64
  x: Option[Int64] = opt
  return 0 if x == nil
  if c
    x = None
  end
  y: Int64 = x
  y
end
"#;
        let errs = check_str(bad_narrow).expect_err("unnarrowing inside if must propagate");
        assert!(errs[0].message.contains("type mismatch"));

        let bad_uses_mut = r#"
module BadUsesMut
struct State
  count: Int64
end
def bump!(mut x: Int64)
  x += 1
end
impl State
  def bad(uses(@count))
    bump!(mut @count)
  end
end
"#;
        let errs2 = check_str(bad_uses_mut).expect_err("passing mut @count violates read-only uses(@count)");
        assert!(errs2[0].message.contains("cannot mutate `@count`"));
    }

    #[test]
    fn no_alloc_nested_module_and_allocating_methods_rejected() {
        let nested_no_alloc = r#"
module Outer
module Inner
  no_alloc
  def bad
    _m = Map[String, Int64].new
  end
end
"#;
        let errs = check_str(nested_no_alloc).expect_err("Map.new in nested no_alloc module must fail");
        assert!(errs[0].message.contains("no_alloc"));

        let array_map = r#"
module NoAllocArrMap
  no_alloc
def bad(xs: Array[Int64]) -> Array[Int64]
  xs.select { it > 0 }
end
"#;
        let errs2 = check_str(array_map).expect_err("Array.select in no_alloc must fail");
        assert!(errs2[0].message.contains("no_alloc"));

        let str_upcase = r#"
module NoAllocUpcase
  no_alloc
def bad(s: StrView) -> String
  s.upcase
end
"#;
        let errs3 = check_str(str_upcase).expect_err("StrView.upcase in no_alloc must fail");
        assert!(errs3[0].message.contains("no_alloc"));
    }

    #[test]
    fn generic_substitution_unification_and_trait_bounds() {
        let bad_generic_ret = r#"
module BadGenRet
def identity[T](x: T) -> T
  x
end
def main
  b: Bool = identity(42)
end
"#;
        let errs = check_str(bad_generic_ret).expect_err("identity(42) returns Int64, not Bool");
        assert!(errs[0].message.contains("type mismatch"));

        let bad_unify = r#"
module BadUnify
def same[T](a: T, b: T) -> T
  a
end
def main
  _ = same(1, "hello")
end
"#;
        let errs2 = check_str(bad_unify).expect_err("same(1, \"hello\") must fail generic unification");
        assert!(errs2[0].message.contains("type mismatch"));

        let bad_bound = r#"
module BadBound
trait Show
  def show -> String
end
struct Plain
  x: Int64
end
def display[T: Show](v: T) -> String
  v.show
end
def main -> String
  p = Plain.new(x: 1)
  display(p)
end
"#;
        let errs3 = check_str(bad_bound).expect_err("Plain does not implement Show");
        assert!(errs3[0].message.contains("does not satisfy trait bound `Show`"));
    }

    #[test]
    fn match_exhaustiveness_variant_validation_and_pattern_option_binding() {
        let non_exhaustive_enum = r#"
module NonExEnum
enum Color = Red | Green | Blue
def code(c: Color) -> Int64
  match c
  when Red then 1
  when Green then 2
  end
end
"#;
        let errs = check_str(non_exhaustive_enum).expect_err("missing Blue variant must fail");
        assert!(errs[0].message.contains("non-exhaustive"));
        assert!(errs[0].message.contains("Blue"));

        let refutable_opt = r#"
module RefutableOpt
def f(opt: Option[Int64]) -> Int64
  match opt
  when Some(1) then 10
  when None then 0
  end
end
"#;
        let errs2 = check_str(refutable_opt).expect_err("Some(1) does not cover all Some(_) values");
        assert!(errs2[0].message.contains("non-exhaustive"));

        let unknown_variant = r#"
module BadVar
enum Color = Red | Green
def f -> Color
  Color::Purple
end
"#;
        let errs3 = check_str(unknown_variant).expect_err("unknown variant Purple must fail");
        assert!(errs3[0].message.contains("unknown variant `Purple`"));

        let for_opt_not_unwrapped = r#"
module ForOpt
def f(xs: Array[Option[Int64]])
  for x in xs
    n: Int64 = x
  end
end
"#;
        let errs4 = check_str(for_opt_not_unwrapped)
            .expect_err("for loop over Array[Option[Int64]] must bind Option[Int64], not Int64");
        assert!(errs4[0].message.contains("type mismatch"));
    }

    #[test]
    fn const_typechecking_duplicate_named_arg_and_coalesce_fallback() {
        let bad_const = r#"
module BadConst
const PORT: Int64 = "not a number"
"#;
        let errs = check_str(bad_const).expect_err("const initializer type mismatch must fail");
        assert!(errs[0].message.contains("type mismatch in const `PORT`"));

        let dup_arg = r#"
module DupArg
def add(a: Int64, b: Int64) -> Int64 = a + b
def main -> Int64
  add(a: 1, a: 2)
end
"#;
        let errs2 = check_str(dup_arg).expect_err("duplicate named argument must fail");
        assert!(errs2[0].message.contains("duplicate argument `a`"));

        let bad_coalesce = r#"
module BadCoalesceFallback
def f(opt: Option[Int64]) -> Int64
  opt ?? "wrong"
end
"#;
        let errs3 = check_str(bad_coalesce).expect_err("mismatched ?? fallback type must fail");
        assert!(errs3[0].message.contains("type mismatch in `??`"));

        let nil_coalesce = r#"
module NilCoalesce
def f -> Bool
  x: Int64 = nil ?? 42
  x == 42
end
"#;
        check_str(nil_coalesce).expect("nil ?? 42 must infer Int64");

        let suffixed_lit = r#"
module SuffixedLit
def f
  xs = [1_u8, 2_u8]
  b: Array[Bool] = xs
end
"#;
        let errs4 = check_str(suffixed_lit).expect_err("Array[UInt8] must not coerce to Array[Bool]");
        assert!(errs4[0].message.contains("type mismatch"));
    }

    #[test]
    fn cfg_filtering_in_typeck_ignores_inactive_invalid_code_and_catches_active() {
        let src = r#"
module CfgTypeckTest

#[cfg(os = "windows")]
def platform_val -> Int64
  # Deliberately invalid type error — must only fail on Windows!
  x: Int64 = "not_an_int_on_windows"
  x
end

#[cfg(os = "linux")]
def platform_val -> Int64
  42
end

struct Sock
  #[cfg(unix)]
  fd: Int32
  #[cfg(windows)]
  handle: Int64
end

impl Sock
  #[cfg(unix)]
  def raw -> Int64
    @fd.to_i64
  end

  #[cfg(windows)]
  def raw -> Int64
    @handle
  end
end

def stmt_level -> Int64
  #[cfg(os = "windows")]
  return "bad_stmt_type"
  #[cfg(os = "linux")]
  return 7
end

def main -> Int64
  os_name: StrView = Target.os
  arch_name: StrView = Target.arch
  fam_name: StrView = Target.family
  _u: Bool = Target.is_unix?
  _w: Bool = Target.is_windows?
  _wa: Bool = Target.is_wasm?
  platform_val + stmt_level + os_name.len + arch_name.len + fam_name.len
end
"#;
        let linux_ctx = CfgContext::new(TargetOs::Linux, "x86_64", false);
        let win_ctx = CfgContext::new(TargetOs::Windows, "x86_64", false);

        check_str_with_cfg(src, &linux_ctx).expect("should typecheck cleanly on Linux");
        let win_errs =
            check_str_with_cfg(src, &win_ctx).expect_err("must fail on Windows due to active errors");
        assert!(
            win_errs.iter().any(|e| e.message.contains("type mismatch")),
            "expected type mismatch on Windows, got: {win_errs:?}"
        );
    }

    #[test]
    fn fn_types_lambdas_mem_and_atomic_typecheck_and_reject_captures() {
        let valid = r#"
module LangExtTypeck
no_alloc

#[repr(C)]
struct Pair
  a: UInt8
  b: UInt64
end

struct Route
  handler: Fn(Int64) -> Int64
end

def double(x: Int64) -> Int64 = x * 2

def apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64
  f(x)
end

def main -> Int64
  r = Route.new(handler: |n| n + 1)
  a = apply(double, 10)
  b = apply(|x| x + 5, 10)
  c = r.handler(a + b)
  sz = Mem.size_of[Pair]()
  al = Mem.align_of[Pair]()
  Mem.compiler_fence()
  Mem.memory_fence()
  Atomic.fence_acquire()
  Atomic.fence_release()
  Atomic.fence_seq_cst()
  x: Int64 = 0
  p: RawPtr = Mem.addr_of(mut x)
  Atomic.store_i64(p, 42)
  v = Atomic.load_i64(p)
  _ok: Bool = Atomic.cas_i64(p, 42, 43)
  c + v + sz.to_i64 + al.to_i64
end
"#;
        check_str(valid).expect("valid Fn/Mem/Atomic/no_alloc program should typecheck");

        let capturing = r#"
module BadCapture
def apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64 = f(x)
def main -> Int64
  offset = 10
  apply(|x| x + offset, 5)
end
"#;
        let errs = check_str(capturing).expect_err("capturing local var in Fn lambda must fail");
        assert!(
            errs.iter().any(|e| e.message.contains("cannot capture local variable `offset`")),
            "expected capture diagnostic, got: {errs:?}"
        );
    }

    #[test]
    fn typeck_review_soundness_regressions() {
        // 1. Omitted `mut` at call site still catches MVS aliasing
        let alias_no_mut = r#"
struct Acc
  bal: Int64
end
def swap!(mut a: Acc, mut b: Acc)
  a.bal = b.bal
end
def main
  acc = Acc.new(bal: 10)
  swap!(acc, acc)
end
"#;
        assert!(check_str(alias_no_mut).is_err(), "omitted mut aliasing must be rejected");

        // 2. Omitted `take` at call site still catches use-after-move
        let move_no_take = r#"
struct Boxed
  val: Int64
end
def consume(take b: Boxed) -> Int64 = b.val
def main -> Int64
  x = Boxed.new(val: 1)
  y = consume(x)
  y + x.val
end
"#;
        assert!(check_str(move_no_take).is_err(), "omitted take use-after-move must be rejected");

        // 3. Direct String -> StrView local view escape rejected
        let str_escape = r#"
def leak -> StrView
  local_s = "a #{1}"
  local_s
end
"#;
        assert!(check_str(str_escape).is_err(), "direct String->StrView local escape must be rejected");

        // 4. `??` and `??=` propagate LocalOwned origin
        let coalesce_escape = r#"
def leak(opt: StrView?) -> StrView
  local_s = "a #{1}"
  opt ?? local_s.as_str
end
"#;
        assert!(check_str(coalesce_escape).is_err(), "?? local view escape must be rejected");

        let coalesce_assign_escape = r#"
def leak(opt: StrView?) -> StrView?
  local_s = "a #{1}"
  x = opt
  x ??= local_s.as_str
  x
end
"#;
        assert!(check_str(coalesce_assign_escape).is_err(), "??= local view escape must be rejected");

        // 5. `no_alloc` rejects string `+` concatenation
        let no_alloc_concat = r#"
no_alloc
def bad(a: StrView, b: StrView) -> String
  a + b
end
"#;
        assert!(check_str(no_alloc_concat).is_err(), "no_alloc must reject StrView + StrView");

        // 6. Struct literal constructor rejects unknown field & type mismatch
        let bad_ctor = r#"
struct Config
  port: Int64
end
def main
  _c = Config.new(port: "not_an_int", bogus: 1)
end
"#;
        let cerrs = check_str(bad_ctor).expect_err("bad struct ctor must fail");
        assert!(cerrs.iter().any(|e| e.message.contains("unknown field `bogus`")));
        assert!(cerrs.iter().any(|e| e.message.contains("type mismatch for field `port`")));

        // 7. Loop ending in `next` still catches use-after-move
        let loop_next_uam = r#"
struct Boxed
  val: Int64
end
def consume(take b: Boxed) -> Int64 = b.val
def main(n: Int64)
  x = Boxed.new(val: 1)
  i = 0
  while i < n
    _y = consume(take x)
    i += 1
    next
  end
end
"#;
        assert!(check_str(loop_next_uam).is_err(), "loop with `next` must catch use-after-move");

        // 8. Branchless `if` returns Unit (rejected as Int64 return)
        let branchless_if = r#"
def bad(c: Bool) -> Int64
  if c
    42
  end
end
"#;
        assert!(check_str(branchless_if).is_err(), "branchless if must not satisfy Int64 return");

        // 9. Wrong enum prefix in pattern rejected
        let wrong_enum_pat = r#"
enum Color = Red | Blue
enum Fruit = Red | Green
def bad(c: Color) -> Int64
  match c
  when Fruit::Red
    1
  when _
    0
  end
end
"#;
        assert!(check_str(wrong_enum_pat).is_err(), "wrong enum prefix must be rejected");
    }

    #[test]
    fn option_a_string_and_strview_typeck() {
        // 1. StrView in params, returns, view struct, if/match, extend StrView callable on String
        let ok_strview = r#"
module OptionAStrViewOk

view struct SpanView
  text: StrView
  offset: Int64
end

extend StrView
  def doubled_len -> Int64
    self.byte_len * 2
  end
end

def pick(flag: Bool, a: StrView, b: String) -> StrView
  if flag then a else b end
end

def pick_match(n: Int64, a: StrView, b: String) -> StrView
  match n
  when 0 then a
  when _ then b
  end
end

def inspect_view(v: StrView) -> Int64
  sv = SpanView.new(text: v, offset: 0)
  sv.text.size + sv.text.len + sv.text.byte_len + sv.text.doubled_len
end

def main -> Int64
  s = "hello world"
  sv = SpanView.new(text: s, offset: 1)
  n1 = inspect_view(s)
  n2 = s.doubled_len
  n3 = pick(true, sv.text, s).byte_len
  n4 = pick_match(1, sv.text, s).byte_len
  b: UInt8 = s[0]
  sub: StrView = s[0...5]
  sub2: StrView = s.slice_bytes(0, 5)
  o1: Option[Int64] = s.find("world")
  o2: Option[Int64] = s.rfind("l")
  o3: Option[Int64] = s.find_char('o')
  o4: Option[Int64] = s.rfind_char('l')
  _ = (b, sub, sub2, o1, o2, o3, o4)
  n1 + n2 + n3 + n4
end
"#;
        check_str(ok_strview).expect("StrView positive test must pass");

        // 2. StrView rejected in regular struct (non-view)
        let bad_struct = r#"
struct BadHolder
  v: StrView
end
"#;
        assert!(
            check_str(bad_struct).is_err(),
            "regular struct containing StrView must be rejected"
        );

        // 3. StrView escaping local String (direct, slice_bytes, and s[a...b]) rejected
        let bad_escape_direct = r#"
def leak -> StrView
  s = String.new
  s.push!("local")
  s
end
"#;
        assert!(
            check_str(bad_escape_direct).is_err(),
            "returning StrView from local String must be rejected"
        );

        let bad_escape_index = r#"
def leak -> StrView
  s = "hello #{123}"
  s[0...4]
end
"#;
        assert!(
            check_str(bad_escape_index).is_err(),
            "returning local String range index s[0...4] as StrView must be rejected"
        );

        let bad_escape_slice_bytes = r#"
def leak -> StrView
  s = "hello #{123}"
  s.slice_bytes(0, 4)
end
"#;
        assert!(
            check_str(bad_escape_slice_bytes).is_err(),
            "returning local String.slice_bytes as StrView must be rejected"
        );

        // 4. MVS mutability: mutable locals & mut/take params allowed; immutable String param & StrView rejected
        let ok_mut_string = r#"
def append_all(mut dst: String, suffix: StrView)
  dst << "a" << 42 << true
  dst.push!("b")
  dst.push_str!(suffix)
  dst.push_byte!(65_u8)
  dst.push_char!('!')
  dst.reserve!(32)
  dst.truncate!(4)
  dst.clear!()
end

def consume_mut(take s: String) -> String
  s.push!("_ok")
  s
end

def main -> String
  mut s = String.new
  s2 = String.with_capacity(64)
  append_all(mut s, s2)
  consume_mut(take s)
end
"#;
        check_str(ok_mut_string).expect("mutable String operations must pass");

        // Explicitly verify each immutable String param mutation fails with MVS error
        for (label, body) in [
            ("push!", "s.push!(\"x\")"),
            ("push_str!", "s.push_str!(\"x\")"),
            ("push_byte!", "s.push_byte!(65_u8)"),
            ("push_char!", "s.push_char!('x')"),
            ("clear!", "s.clear!()"),
            ("reserve!", "s.reserve!(16)"),
            ("truncate!", "s.truncate!(1)"),
            ("shl", "s << \"x\""),
        ] {
            let src = format!("def bad(s: String)\n  {body}\nend\n");
            let errs = check_str(&src).expect_err(&format!(
                "immutable String param must reject `{label}`"
            ));
            assert!(
                errs.iter().any(|e| e.message.contains("cannot mutate immutable parameter")),
                "expected immutable param diagnostic for `{label}`, got: {errs:?}"
            );
        }

        // Passing immutable String param as `mut` to another function must fail
        let bad_pass_mut = r#"
def mutator(mut x: String)
  x.push!("!")
end
def bad(s: String)
  mutator(mut s)
end
"#;
        assert!(
            check_str(bad_pass_mut).is_err(),
            "passing immutable String param as mut must be rejected"
        );

        // Passing `String` field of an immutable struct param (`mut h.name` or implicit `h.name`) must fail
        let bad_struct_field_mut_explicit = r#"
struct Holder
  name: String
end
def mutator(mut x: String)
  x.push!("!")
end
def bad(h: Holder)
  mutator(mut h.name)
end
"#;
        assert!(
            check_str(bad_struct_field_mut_explicit).is_err(),
            "passing `mut h.name` on immutable struct param must be rejected"
        );

        let bad_struct_field_mut_implicit = r#"
struct Holder
  name: String
end
def mutator(mut x: String)
  x.push!("!")
end
def bad(h: Holder)
  mutator(h.name)
end
"#;
        assert!(
            check_str(bad_struct_field_mut_implicit).is_err(),
            "passing `h.name` implicitly to mut String param on immutable struct param must be rejected"
        );

        let ok_struct_field_mut = r#"
struct Holder
  name: String
end
def mutator(mut x: String)
  x.push!("!")
end
def good(mut h: Holder)
  mutator(mut h.name)
end
"#;
        check_str(ok_struct_field_mut)
            .expect("passing `mut h.name` on mutable struct param must pass");

        // Mutating StrView must fail
        let bad_strview_push = r#"
def bad(v: StrView)
  v.push!("x")
end
"#;
        assert!(
            check_str(bad_strview_push).is_err(),
            "StrView.push! must be rejected"
        );

        // 5. no_alloc rejects String constructors, mutators, and clone, while allowing StrView
        let ok_no_alloc_strview = r#"
no_alloc
def scan(v: StrView) -> Int64
  sub: StrView = v[0...2]
  b: UInt8 = v[0]
  o = v.find("ab")
  o2 = v.rfind("ab")
  o3 = v.find_char('a')
  o4 = v.rfind_char('a')
  _ = (sub, b, o, o2, o3, o4)
  v.byte_len + v.slice_bytes(0, 1).size
end
"#;
        check_str(ok_no_alloc_strview).expect("no_alloc must allow StrView read-only operations");

        for (label, stmt) in [
            ("String.new", "_s = String.new"),
            ("String.with_capacity", "_s = String.with_capacity(32)"),
            ("push!", "s.push!(\"a\")"),
            ("push_str!", "s.push_str!(\"a\")"),
            ("push_byte!", "s.push_byte!(65_u8)"),
            ("push_char!", "s.push_char!('a')"),
            ("clear!", "s.clear!()"),
            ("reserve!", "s.reserve!(16)"),
            ("truncate!", "s.truncate!(0)"),
            ("shl", "s << \"a\""),
            ("clone", "_c = s.clone"),
        ] {
            let src = format!("no_alloc\ndef bad(mut s: String)\n  {stmt}\nend\n");
            assert!(
                check_str(&src).is_err(),
                "no_alloc must reject `{label}`"
            );
        }

        // 6. Indexing type precision: s[i] is UInt8 (not Unknown!), s[a...b] is StrView (not Int64!)
        let bad_idx_ty = r#"
def bad(s: String) -> String
  s[0]
end
"#;
        assert!(
            check_str(bad_idx_ty).is_err(),
            "s[0] is UInt8 and must not coerce to String"
        );
        let bad_slice_ty = r#"
def bad(s: String) -> Int64
  s[0...2]
end
"#;
        assert!(
            check_str(bad_slice_ty).is_err(),
            "s[0...2] is StrView and must not coerce to Int64"
        );

        // 7. find/rfind/find_char/rfind_char type checking
        let bad_find_arg = r#"
def bad(s: StrView) -> Option[Int64]
  s.find(123)
end
"#;
        assert!(
            check_str(bad_find_arg).is_err(),
            "find(123) must fail type check"
        );
        let bad_find_ret = r#"
def bad(s: StrView) -> Int64
  s.find("x")
end
"#;
        assert!(
            check_str(bad_find_ret).is_err(),
            "find returns Option[Int64], not Int64"
        );

        // 8. Heterogeneous Map[String, V] lookup with StrView
        let ok_map_lookup = r#"
def lookup(m: Map[String, Int64], k: StrView) -> Bool
  a: Option[Int64] = m.get(k)
  b: Option[Int64] = m[k]
  c: Bool = m.has?(k)
  d: Bool = m.contains?(k)
  e: Option[Int64] = m.remove!(k)
  f: Bool = k in m
  _ = (a, b, e)
  c && d && f
end
"#;
        check_str(ok_map_lookup).expect("Map[String, V] lookup with StrView must pass");

        let bad_map_lookup = r#"
def bad(m: Map[String, Int64]) -> Option[Int64]
  m.get(42)
end
"#;
        assert!(
            check_str(bad_map_lookup).is_err(),
            "Map[String, Int64].get(42) must fail type check"
        );

        // 9. ffi.CStr hygiene alongside bare CStr
        let ok_ffi_cstr = r#"
extern_spec("libc")
  def c_strlen(s: ffi.CStr) -> Size as "strlen"
end
def helper(p: ffi.CStr, q: CStr) -> ffi.CStr
  _ = q
  p
end
"#;
        check_str(ok_ffi_cstr).expect("ffi.CStr and bare CStr must typecheck cleanly");

        // 10. Stage 3b removals: clear diagnostics for removed `Str`, `StringBuf`, `StrView.as_cstr`, `take_graphemes`
        let removed_str = "def bad(s: Str) -> Int64 = s.size\n";
        let errs_str = check_str(removed_str).expect_err("bare Str must be rejected");
        assert!(
            errs_str.iter().any(|e| e.message.contains("use `StrView` instead of `Str`")),
            "expected StrView migration diagnostic, got: {errs_str:?}"
        );

        let removed_strbuf_type = "def bad(b: StringBuf) -> Int64 = 0\n";
        let errs_sb1 = check_str(removed_strbuf_type).expect_err("StringBuf type must be rejected");
        assert!(
            errs_sb1.iter().any(|e| e.message.contains("StringBuf has been removed")),
            "expected StringBuf removal diagnostic, got: {errs_sb1:?}"
        );

        let removed_strbuf_ctor = "def bad -> String\n  b = StringBuf.new\n  b\nend\n";
        let errs_sb2 = check_str(removed_strbuf_ctor).expect_err("StringBuf.new must be rejected");
        assert!(
            errs_sb2.iter().any(|e| e.message.contains("StringBuf has been removed")),
            "expected StringBuf.new removal diagnostic, got: {errs_sb2:?}"
        );

        let removed_view_cstr = "def bad(v: StrView) -> ffi.CStr = v.as_cstr\n";
        let errs_cstr = check_str(removed_view_cstr).expect_err("StrView.as_cstr must be rejected");
        assert!(
            errs_cstr.iter().any(|e| e.message.contains("cannot call `.as_cstr` on a `StrView`")),
            "expected StrView.as_cstr diagnostic, got: {errs_cstr:?}"
        );

        let removed_take_g = "def bad(s: String) -> StrView = s.take_graphemes(2)\n";
        let errs_tg = check_str(removed_take_g).expect_err("take_graphemes must be rejected");
        assert!(
            errs_tg.iter().any(|e| e.message.contains("take_graphemes")),
            "expected take_graphemes removal diagnostic, got: {errs_tg:?}"
        );
    }

    #[test]
    fn option_result_methods_rejected_on_non_option_result_types() {
        // Negative: .unwrap / .unwrap_or on Int64 and Array[Int64].pop!
        let bad_int_unwrap = r#"
def bad(x: Int64) -> Int64
  x.unwrap
end
"#;
        let errs = check_str(bad_int_unwrap).expect_err("Int64.unwrap must fail typecheck");
        assert!(
            errs.iter()
                .any(|e| e.message.contains("cannot call `.unwrap` on non-Option/Result type")),
            "expected non-Option/Result diagnostic for Int64.unwrap, got: {errs:?}"
        );

        let bad_int_unwrap_or = r#"
def bad(x: Int64) -> Int64
  x.unwrap_or(0)
end
"#;
        let errs = check_str(bad_int_unwrap_or).expect_err("Int64.unwrap_or must fail typecheck");
        assert!(
            errs.iter()
                .any(|e| e.message.contains("cannot call `.unwrap_or` on non-Option/Result type")),
            "expected non-Option/Result diagnostic for Int64.unwrap_or, got: {errs:?}"
        );

        let bad_pop_unwrap = r#"
def bad(mut stack: Array[Int64]) -> Int64
  stack.pop!.unwrap
end
"#;
        let errs =
            check_str(bad_pop_unwrap).expect_err("Array[Int64].pop!.unwrap must fail typecheck");
        assert!(
            errs.iter()
                .any(|e| e.message.contains("cannot call `.unwrap` on non-Option/Result type")),
            "expected non-Option/Result diagnostic for stack.pop!.unwrap, got: {errs:?}"
        );

        // Negative: Option-only predicates on Int64 and Result
        for (label, code, expected_method) in [
            (
                "Int64.some?",
                "def bad(x: Int64) -> Bool = x.some?\n",
                ".some?",
            ),
            (
                "Int64.is_some?",
                "def bad(x: Int64) -> Bool = x.is_some?\n",
                ".is_some?",
            ),
            (
                "Int64.none?",
                "def bad(x: Int64) -> Bool = x.none?\n",
                ".none?",
            ),
            (
                "Int64.is_none?",
                "def bad(x: Int64) -> Bool = x.is_none?\n",
                ".is_none?",
            ),
            (
                "Result.some?",
                "def bad(r: Result[Int64, String]) -> Bool = r.some?\n",
                ".some?",
            ),
            (
                "Result.none?",
                "def bad(r: Result[Int64, String]) -> Bool = r.none?\n",
                ".none?",
            ),
        ] {
            let errs = check_str(code).expect_err(&format!("{label} must fail typecheck"));
            assert!(
                errs.iter().any(|e| e.message.contains(expected_method)
                    && e.message.contains("non-Option type")),
                "expected non-Option diagnostic for {label}, got: {errs:?}"
            );
        }

        // Negative: Result-only methods on Int64 and Option
        for (label, code, expected_method) in [
            ("Int64.ok?", "def bad(x: Int64) -> Bool = x.ok?\n", ".ok?"),
            (
                "Int64.is_ok?",
                "def bad(x: Int64) -> Bool = x.is_ok?\n",
                ".is_ok?",
            ),
            (
                "Int64.err?",
                "def bad(x: Int64) -> Bool = x.err?\n",
                ".err?",
            ),
            (
                "Int64.is_err?",
                "def bad(x: Int64) -> Bool = x.is_err?\n",
                ".is_err?",
            ),
            (
                "Int64.unwrap_err",
                "def bad(x: Int64) -> Int64 = x.unwrap_err\n",
                ".unwrap_err",
            ),
            (
                "Option.ok?",
                "def bad(o: Option[Int64]) -> Bool = o.ok?\n",
                ".ok?",
            ),
            (
                "Option.err?",
                "def bad(o: Option[Int64]) -> Bool = o.err?\n",
                ".err?",
            ),
            (
                "Option.unwrap_err",
                "def bad(o: Option[Int64]) -> Int64 = o.unwrap_err\n",
                ".unwrap_err",
            ),
        ] {
            let errs = check_str(code).expect_err(&format!("{label} must fail typecheck"));
            assert!(
                errs.iter().any(|e| e.message.contains(expected_method)
                    && e.message.contains("non-Result type")),
                "expected non-Result diagnostic for {label}, got: {errs:?}"
            );
        }

        // Negative: safe navigation unwrapping Option[Int64] then calling .unwrap on Int64
        let bad_safe_nav_unwrap = r#"
def bad(o: Option[Int64]) -> Option[Int64]
  o&.unwrap
end
"#;
        let errs =
            check_str(bad_safe_nav_unwrap).expect_err("Option[Int64]&.unwrap must fail typecheck");
        assert!(
            errs.iter()
                .any(|e| e.message.contains("cannot call `.unwrap` on non-Option/Result type")),
            "expected non-Option/Result diagnostic for o&.unwrap, got: {errs:?}"
        );

        // Positive: Option[T], narrowed Option[T], Result[T, E], Array[T].pop!, Array[T].none?
        let ok_code = r#"
def ok_option(o: Option[Int64]) -> Int64
  a: Bool = o.some?
  b: Bool = o.is_some?
  c: Bool = o.none?
  d: Bool = o.is_none?
  v1: Int64 = o.unwrap_or(0)
  v2: Int64 = if o.some? then o.unwrap else 0 end
  _ = (a, b, c, d)
  v1 + v2
end

def ok_option_guard(o: Option[Int64]) -> Int64
  return 0 if o.none?
  o.unwrap
end

def ok_result(r: Result[Int64, String]) -> Int64
  a: Bool = r.ok?
  b: Bool = r.is_ok?
  c: Bool = r.err?
  d: Bool = r.is_err?
  _ = (a, b, c, d)
  if r.err?
    _e: String = r.unwrap_err
    return r.unwrap_or(0)
  end
  r.unwrap
end

def ok_array_pop_and_none(mut xs: Array[Int64]) -> Int64
  no_neg: Bool = xs.none? { |x| x < 0 }
  top: Int64 = xs.pop!
  if no_neg then top else 0 end
end
"#;
        check_str(ok_code).expect("valid Option, Result, and Array.pop!/none? usage must pass");
    }

    #[test]
    fn test_wave6_array_filled_and_extend_bytes() {
        let ok = r#"
struct Pair
  a: Int64
  b: Int64
end

def ok_filled_and_extend(mut buf: Array[UInt8], sv: StrView, own: String) -> Int64
  z = Array[Int64].filled(16, 0)
  b = Array[UInt8].filled(8_u64, 1_u8)
  f = Array[Float64].filled(4, 0.0)
  p = Array[Pair].filled(3, Pair.new(a: 1, b: 2))
  buf.extend_bytes!(sv)
  buf.extend_bytes!(own)
  buf.extend_bytes!(buf.as_bytes)
  z.len.to_i64 + b.len.to_i64 + f.len.to_i64 + p.len.to_i64
end
"#;
        check_str(ok).expect("valid Array.filled and extend_bytes! must pass");

        // Wrong arg count
        let bad_argc = "def f\n  _a = Array[Int64].filled(10)\nend\n";
        assert!(check_str(bad_argc).is_err(), "filled with 1 arg must fail");

        // Non-integer length
        let bad_len = "def f\n  _a = Array[Int64].filled(\"bad\", 0)\nend\n";
        assert!(check_str(bad_len).is_err(), "filled with Str length must fail");

        // Value type mismatch
        let bad_val = "def f\n  _a = Array[Int64].filled(4, \"nope\")\nend\n";
        assert!(check_str(bad_val).is_err(), "filled with mismatched value must fail");

        // Droppable element type rejected
        let bad_drop = "def f\n  _a = Array[String].filled(4, String.new)\nend\n";
        assert!(check_str(bad_drop).is_err(), "filled with droppable String must fail");

        // extend_bytes! on non-UInt8 array
        let bad_elem = "def f(mut xs: Array[Int64])\n  xs.extend_bytes!(\"hi\")\nend\n";
        assert!(check_str(bad_elem).is_err(), "extend_bytes! on Array[Int64] must fail");

        // extend_bytes! on immutable param
        let bad_mut = "def f(xs: Array[UInt8])\n  xs.extend_bytes!(\"hi\")\nend\n";
        assert!(check_str(bad_mut).is_err(), "extend_bytes! on immutable Array[UInt8] must fail");

        // extend_bytes! with wrong argument type
        let bad_src = "def f(mut xs: Array[UInt8])\n  xs.extend_bytes!(123)\nend\n";
        assert!(check_str(bad_src).is_err(), "extend_bytes! with Int64 arg must fail");

        // extend_bytes! in no_alloc module
        let bad_noalloc = "no_alloc\ndef f(mut xs: Array[UInt8])\n  xs.extend_bytes!(\"hi\")\nend\n";
        assert!(check_str(bad_noalloc).is_err(), "extend_bytes! in no_alloc must fail");
    }
}
