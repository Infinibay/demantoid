use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use demantoid_ast::*;
use demantoid_parser::parse_str;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    Int64,
    Int32,
    Int16,
    Int8,
    UInt64,
    UInt32,
    UInt16,
    UInt8,
    Float64,
    Float32,
    Bool,
    Char,
    Unit,
    String,
    Str,
    StringBuf,
    Bytes,
    Path,
    CStr,
    RawPtr,
    Region,
    Array(Box<Ty>),
    FixedArray(Box<Ty>, Option<usize>),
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
    TypeParam(String),
    Unknown,
}

impl Ty {
    pub fn is_view(&self) -> bool {
        match self {
            Ty::Str | Ty::Bytes => true,
            Ty::Struct { is_view, .. } => *is_view,
            Ty::Option(inner) => inner.is_view(),
            Ty::Result(ok, err) => ok.is_view() || err.is_view(),
            Ty::Tuple(elems) => elems.iter().any(|t| t.is_view()),
            _ => false,
        }
    }

    pub fn is_copy(&self) -> bool {
        match self {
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
            | Ty::Str
            | Ty::Bytes
            | Ty::CStr
            | Ty::RawPtr
            | Ty::Handle(_)
            | Ty::Enum(_)
            | Ty::Refined { .. } => true,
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

    pub fn is_numeric(&self) -> bool {
        matches!(
            self.base_ty(),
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
        // Automatic String / StringBuf -> Str coercion (ergonomics!)
        if matches!(self, Ty::String | Ty::StringBuf) && matches!(target, Ty::Str) {
            return true;
        }
        // C FFI pointer coercions: CStr <-> RawPtr, Bytes -> RawPtr
        if matches!(self, Ty::CStr | Ty::RawPtr) && matches!(target, Ty::CStr | Ty::RawPtr) {
            return true;
        }
        if matches!(self, Ty::Bytes) && matches!(target, Ty::RawPtr) {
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
            (Ty::FixedArray(a, n1), Ty::FixedArray(b, n2)) => {
                a.can_coerce_to(b) && (n1.is_none() || n2.is_none() || n1 == n2)
            }
            (Ty::Pool(a), Ty::Pool(b)) => a.can_coerce_to(b),
            (Ty::Handle(a), Ty::Handle(b)) => a.can_coerce_to(b),
            (Ty::Option(a), Ty::Option(b)) => a.can_coerce_to(b),
            (Ty::Result(ok1, e1), Ty::Result(ok2, e2)) => {
                ok1.can_coerce_to(ok2) && e1.can_coerce_to(e2)
            }
            (Ty::Tuple(a), Ty::Tuple(b)) if a.len() == b.len() => {
                a.iter().zip(b.iter()).all(|(x, y)| x.can_coerce_to(y))
            }
            _ => false,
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
    pub required_methods: Vec<String>,
    pub all_methods: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct FnSig {
    pub name: String,
    pub params: Vec<(ParamMode, String, Ty)>,
    pub ret: Ty,
    pub is_verified: bool,
    pub is_total: bool,
    pub is_view: bool,
    pub is_trusted: bool,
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
    origin: Origin,
    moved: bool,
    moved_span: Option<Span>,
}

pub fn load_and_check(
    source_path: &Path,
    std_root: Option<&Path>,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    let src = std::fs::read_to_string(source_path).map_err(|e| {
        vec![Diagnostic::new(
            format!("failed to read `{}`: {e}", source_path.display()),
            Span::default(),
        )]
    })?;
    let program = parse_str(&src)?;

    let mut imported_programs = Vec::new();
    let mut import_aliases = HashMap::new();
    let mut visited = HashSet::new();
    let base_dir = source_path.parent().unwrap_or_else(|| Path::new("."));

    collect_imports(
        &program,
        base_dir,
        std_root,
        &mut visited,
        &mut imported_programs,
        &mut import_aliases,
    )?;

    check_with_imports_and_aliases(program, imported_programs, import_aliases)
}

fn collect_imports(
    program: &Program,
    base_dir: &Path,
    std_root: Option<&Path>,
    visited: &mut HashSet<PathBuf>,
    out: &mut Vec<Program>,
    aliases: &mut HashMap<String, String>,
) -> Result<(), Vec<Diagnostic>> {
    for dir in &program.directives {
        if let Directive::Import { path, alias, span } = dir {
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
                let parsed = parse_str(&src)?;
                let mod_name = parsed
                    .module
                    .clone()
                    .unwrap_or_else(|| default_alias.clone());
                aliases.insert(eff_alias, mod_name.clone());
                aliases.entry(default_alias).or_insert(mod_name);
                let sub_dir = file_path.parent().unwrap_or(base_dir);
                collect_imports(&parsed, sub_dir, std_root, visited, out, aliases)?;
                out.push(parsed);
            } else if let Some(existing) = out.iter().find(|p| {
                p.module
                    .as_deref()
                    .is_some_and(|m| aliases.get(&default_alias).map(|s| s.as_str()) == Some(m))
            }) {
                let mod_name = existing
                    .module
                    .clone()
                    .unwrap_or_else(|| default_alias.clone());
                aliases.insert(eff_alias, mod_name);
            } else if let Some(mod_name) = aliases.get(&default_alias).cloned() {
                aliases.insert(eff_alias, mod_name);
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
    let program = parse_str(src)?;
    check_with_imports(program, Vec::new())
}

pub fn check_with_imports(
    program: Program,
    imported_programs: Vec<Program>,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    check_with_imports_and_aliases(program, imported_programs, HashMap::new())
}

pub fn check_with_imports_and_aliases(
    program: Program,
    imported_programs: Vec<Program>,
    import_aliases: HashMap<String, String>,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    let checker = Checker::new(program, imported_programs, import_aliases);
    checker.run()
}

struct Checker {
    program: Program,
    imported_programs: Vec<Program>,
    import_aliases: HashMap<String, String>,
    module_pub_fns: HashMap<(String, String), FnSig>,
    structs: HashMap<String, StructInfo>,
    enums: HashMap<String, Vec<String>>,
    enum_variants: HashMap<(String, String), Vec<Ty>>,
    traits: HashMap<String, TraitInfo>,
    trait_impls: HashMap<String, HashSet<String>>,
    methods: HashMap<(String, String), FnSig>,
    functions: HashMap<String, FnSig>,
    type_aliases: HashMap<String, Ty>,
    active_type_params: HashSet<String>,
    no_alloc: bool,
    errors: Vec<Diagnostic>,
}

impl Checker {
    fn new(
        program: Program,
        imported_programs: Vec<Program>,
        import_aliases: HashMap<String, String>,
    ) -> Self {
        let no_alloc = program
            .directives
            .iter()
            .any(|d| matches!(d, Directive::NoAlloc(_)));
        Self {
            program,
            imported_programs,
            import_aliases,
            module_pub_fns: HashMap::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            enum_variants: HashMap::new(),
            traits: HashMap::new(),
            trait_impls: HashMap::new(),
            methods: HashMap::new(),
            functions: HashMap::new(),
            type_aliases: HashMap::new(),
            active_type_params: HashSet::new(),
            no_alloc,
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
        self.collect_definitions_in(&main_items_def, main_mname.as_deref(), false);

        // Pass 2: check MVS Rule 1 (no view fields inside persistent structs)
        self.check_struct_view_rules(&all_items);

        // Pass 3: check traits, impls, `via`, `delegate`
        self.check_impl_rules(&all_items);

        // Pass 4: check function bodies (MVS ownership, mut aliasing, view escape, `uses`, `no_alloc`)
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
                    let mut req = Vec::new();
                    let mut all = HashSet::new();
                    for m in &tr.methods {
                        all.insert(m.name.clone());
                        if m.body.is_none() {
                            req.push(m.name.clone());
                        }
                    }
                    self.traits.insert(
                        tr.name.clone(),
                        TraitInfo {
                            name: tr.name.clone(),
                            required_methods: req,
                            all_methods: all,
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
                ItemKind::Fn(f) => {
                    let prev_tp = self.push_generic_params(&f.generics);
                    let sig = self.fn_to_sig(f);
                    self.active_type_params = prev_tp;
                    if let Some(m) = mod_name {
                        if !is_imported || f.modifiers.is_pub {
                            self.module_pub_fns
                                .insert((m.to_string(), f.name.clone()), sig.clone());
                        }
                    }
                    if !is_imported || f.modifiers.is_pub {
                        self.functions.insert(f.name.clone(), sig);
                    }
                }
                ItemKind::Impl(im) => {
                    let prev_tp = self.push_generic_params(&im.generics);
                    let target_name = self.type_name(&im.target_ty);
                    if let Some(tr) = &im.trait_ty {
                        let tr_name = self.type_name(tr);
                        self.trait_impls
                            .entry(target_name.clone())
                            .or_default()
                            .insert(tr_name);
                    }
                    for m in &im.methods {
                        let m_prev = self.push_generic_params(&m.generics);
                        let sig = self.fn_to_sig(m);
                        self.active_type_params = m_prev;
                        self.methods
                            .insert((target_name.clone(), m.name.clone()), sig);
                    }
                    self.active_type_params = prev_tp;
                    for d in &im.delegates {
                        for mname in &d.methods {
                            self.methods.insert(
                                (target_name.clone(), mname.clone()),
                                FnSig {
                                    name: mname.clone(),
                                    params: Vec::new(),
                                    ret: Ty::Unknown,
                                    is_verified: false,
                                    is_total: false,
                                    is_view: false,
                                    is_trusted: false,
                                },
                            );
                        }
                    }
                }
                ItemKind::Extend(ex) => {
                    let target_name = self.type_name(&ex.target_ty);
                    for m in &ex.methods {
                        let sig = self.fn_to_sig(m);
                        self.methods
                            .insert((target_name.clone(), m.name.clone()), sig);
                    }
                }
                ItemKind::ExternSpec(es) => {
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
        let params = f
            .params
            .iter()
            .filter_map(|p| match p {
                Param::Regular { mode, name, ty, .. } => {
                    Some((*mode, name.clone(), self.resolve_type(ty)))
                }
                Param::Uses { .. } => None,
            })
            .collect();
        let ret = f
            .ret
            .as_ref()
            .map(|r| self.resolve_type(&r.ty))
            .unwrap_or(Ty::Unit);
        FnSig {
            name: f.name.clone(),
            params,
            ret,
            is_verified: f.modifiers.is_verified,
            is_total: f.modifiers.is_total,
            is_view: f.modifiers.is_view,
            is_trusted: f.modifiers.trusted_reason.is_some(),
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
                    "Str" => Ty::Str,
                    "StringBuf" => Ty::StringBuf,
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
                            }) => s.replace('_', "").parse::<usize>().ok(),
                            _ => None,
                        });
                        Ty::FixedArray(Box::new(inner), len)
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
        }
    }

    // ==================== MVS Rule 1: Struct View Safety ====================

    fn check_struct_view_rules(&mut self, items: &[Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => self.check_struct_view_rules(&m.items),
                ItemKind::Struct(st) if !st.is_view => {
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
                        }
                        if let Ty::Array(elem) = &fty {
                            if elem.is_view() {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "persistent struct `{}` field `{}` cannot hold an Array of second-class views",
                                        st.name, f.name
                                    ),
                                    f.span,
                                ));
                            }
                        }
                    }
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
                                            let ok = self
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
                                if !provided.contains(req) {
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
                ItemKind::Module(m) => self.check_items_bodies(&m.items, None),
                ItemKind::Fn(f) => self.check_fn_body(f, self_struct),
                ItemKind::Impl(im) => {
                    let prev_tp = self.push_generic_params(&im.generics);
                    let target = self.type_name(&im.target_ty);
                    for m in &im.methods {
                        self.check_fn_body(m, Some(&target));
                    }
                    self.active_type_params = prev_tp;
                }
                ItemKind::Extend(ex) => {
                    let target = self.type_name(&ex.target_ty);
                    for m in &ex.methods {
                        self.check_fn_body(m, Some(&target));
                    }
                }
                _ => {}
            }
        }
    }

    fn check_fn_body(&mut self, f: &FnDecl, self_struct: Option<&str>) {
        let Some(body) = &f.body else {
            return;
        };
        let prev_tp = self.push_generic_params(&f.generics);

        let mut env: HashMap<String, VarInfo> = HashMap::new();
        let mut uses_clause: Option<HashMap<String, bool>> = None; // field -> is_mut

        if let Some(sname) = self_struct {
            let self_ty = match sname {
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
                "String" => Ty::String,
                "Str" => Ty::Str,
                "Bytes" => Ty::Bytes,
                _ => {
                    let is_view = self.structs.get(sname).is_some_and(|st| st.is_view);
                    Ty::Struct {
                        name: sname.to_string(),
                        is_view,
                    }
                }
            };
            env.insert(
                "self".to_string(),
                VarInfo {
                    ty: self_ty,
                    origin: Origin::Param,
                    moved: false,
                    moved_span: None,
                },
            );
        }

        for p in &f.params {
            match p {
                Param::Regular { name, ty, .. } => {
                    let rty = self.resolve_type(ty);
                    env.insert(
                        name.clone(),
                        VarInfo {
                            ty: rty,
                            origin: Origin::Param,
                            moved: false,
                            moved_span: None,
                        },
                    );
                }
                Param::Uses { items, .. } => {
                    let mut map = HashMap::new();
                    for u in items {
                        map.insert(u.field.clone(), u.is_mut);
                    }
                    uses_clause = Some(map);
                }
            }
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
        };

        match body {
            FnBody::Expr(expr) => {
                let (ty, origin) = self.check_expr(expr, &mut env, &ctx);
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
    }

    fn check_return_safety(&mut self, ty: &Ty, origin: Origin, span: Span, ctx: &FnCtx) {
        if ctx.ret_ty.is_view()
            && origin == Origin::LocalOwned
            && (ty.is_view() || matches!(ty, Ty::Unknown))
        {
            self.errors.push(Diagnostic::new(
                "cannot return second-class view derived from a local variable dropped at end of scope (MVS view escape rule); return owned `String`/struct or borrow from a parameter",
                span,
            ));
        }
    }

    fn check_stmt(&mut self, stmt: &Stmt, env: &mut HashMap<String, VarInfo>, ctx: &FnCtx, is_tail: bool) {
        match &stmt.kind {
            StmtKind::Expr(expr) => {
                let (ty, origin) = self.check_expr(expr, env, ctx);
                if is_tail && !matches!(ctx.ret_ty, Ty::Unit) {
                    self.check_return_safety(&ty, origin, expr.span, ctx);
                }
            }
            StmtKind::TypedLet { name, ty, value } => {
                let declared = self.resolve_type(ty);
                let (val_ty, origin) = self.check_expr(value, env, ctx);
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
                env.insert(
                    name.clone(),
                    VarInfo {
                        ty: declared,
                        origin: final_origin,
                        moved: false,
                        moved_span: None,
                    },
                );
            }
            StmtKind::Assign { target, op, value } => {
                let (val_ty, origin) = self.check_expr(value, env, ctx);
                match target {
                    AssignTarget::Tuple(names) => {
                        for (idx, name) in names.iter().enumerate() {
                            if name == "_" {
                                continue;
                            }
                            let elem_ty = match &val_ty {
                                Ty::Tuple(ts) => ts.get(idx).cloned().unwrap_or(Ty::Unknown),
                                _ => Ty::Unknown,
                            };
                            env.insert(
                                name.clone(),
                                VarInfo {
                                    ty: elem_ty,
                                    origin,
                                    moved: false,
                                    moved_span: None,
                                },
                            );
                        }
                    }
                    AssignTarget::Expr(lhs) => {
                        match (&lhs.kind, op) {
                            (ExprKind::Ident(name), AssignOp::Assign) => {
                                // New binding or re-assignment (clears moved state!)
                                let var_origin = if val_ty.is_copy() && !val_ty.is_view() {
                                    Origin::StaticLit
                                } else if val_ty.is_view() || matches!(val_ty, Ty::Unknown) {
                                    origin
                                } else {
                                    Origin::LocalOwned
                                };
                                env.insert(
                                    name.clone(),
                                    VarInfo {
                                        ty: val_ty,
                                        origin: var_origin,
                                        moved: false,
                                        moved_span: None,
                                    },
                                );
                            }
                            (ExprKind::FieldRef(field), _) => {
                                self.check_field_access_uses(field, true, lhs.span, ctx);
                            }
                            _ => {
                                self.check_expr(lhs, env, ctx);
                            }
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        // TODO(swarm-sugar): full typechecking for multi-assign / parallel swap
                        for t in targets {
                            self.check_expr(t, env, ctx);
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        // TODO(swarm-sugar): full struct field destructuring typechecking
                        for (_, binding) in fields {
                            env.insert(
                                binding.clone(),
                                VarInfo {
                                    ty: Ty::Unknown,
                                    origin: Origin::LocalOwned,
                                    moved: false,
                                    moved_span: None,
                                },
                            );
                        }
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(g) = guard {
                    match g {
                        PostfixGuard::If(c) | PostfixGuard::Unless(c) => {
                            self.check_expr(c, env, ctx);
                        }
                    }
                }
                if let Some(v) = value {
                    let (ty, origin) = self.check_expr(v, env, ctx);
                    self.check_return_safety(&ty, origin, v.span, ctx);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(g) = guard {
                    match g {
                        PostfixGuard::If(c) | PostfixGuard::Unless(c) => {
                            self.check_expr(c, env, ctx);
                        }
                    }
                }
            }
            StmtKind::While { cond, body, .. } => {
                self.check_expr(cond, env, ctx);
                let mut inner = env.clone();
                for s in body {
                    self.check_stmt(s, &mut inner, ctx, false);
                }
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                // TODO(swarm-sugar): full element-type inference for `for pat in iter`
                self.check_expr(iter, env, ctx);
                let mut inner = env.clone();
                self.bind_pattern(pattern, &Ty::Unknown, Origin::LocalOwned, &mut inner);
                for s in body {
                    self.check_stmt(s, &mut inner, ctx, false);
                }
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                let mut inner = env.clone();
                for s in body {
                    self.check_stmt(s, &mut inner, ctx, false);
                }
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

    fn check_expr(
        &mut self,
        expr: &Expr,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> (Ty, Origin) {
        match &expr.kind {
            ExprKind::IntLit(_) => (Ty::Int64, Origin::StaticLit),
            ExprKind::FloatLit(_) => (Ty::Float64, Origin::StaticLit),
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
                    let (t, _) = self.check_expr(e, env, ctx);
                    if t.is_view() {
                        self.errors.push(Diagnostic::new(
                            "cannot store second-class view inside dynamic `Array` (MVS rule: views never escape into heap containers)",
                            e.span,
                        ));
                    }
                    if matches!(elem_ty, Ty::Unknown) {
                        elem_ty = t;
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
                    UnaryOp::Mut => self.check_expr(inner, env, ctx),
                    UnaryOp::Not => {
                        self.check_expr(inner, env, ctx);
                        (Ty::Bool, Origin::StaticLit)
                    }
                    UnaryOp::Neg => {
                        let (ty, _) = self.check_expr(inner, env, ctx);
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
                let (lt, _) = self.check_expr(left, env, ctx);
                let (_rt, _) = self.check_expr(right, env, ctx);
                let ty = match op {
                    BinOp::Eq
                    | BinOp::Ne
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge
                    | BinOp::And
                    | BinOp::Or
                    | BinOp::Implies => Ty::Bool,
                    BinOp::Coalesce => match lt {
                        Ty::Option(inner) => *inner,
                        other => other,
                    },
                    _ => lt,
                };
                (ty, Origin::StaticLit)
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.check_expr(s, env, ctx);
                }
                if let Some(e) = end {
                    self.check_expr(e, env, ctx);
                }
                (Ty::Unknown, Origin::StaticLit)
            }
            ExprKind::Path { base, .. } => {
                let (bty, _) = self.check_expr(base, env, ctx);
                (bty, Origin::StaticLit)
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav,
            } => {
                if let ExprKind::Ident(bname) = &base.kind {
                    if self.no_alloc {
                        if matches!(
                            bname.as_str(),
                            "Array" | "StringBuf" | "Hash" | "Pool" | "Shared"
                        ) && matches!(field.as_str(), "new" | "with_capacity")
                        {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "`{bname}.{field}` allocates on the heap, which is forbidden in a `no_alloc` module"
                                ),
                                expr.span,
                            ));
                        } else if (bname == "Math" && field == "fmt_f64")
                            || (bname == "Env" && matches!(field.as_str(), "arg" | "get"))
                            || (bname == "Ffi"
                                && matches!(
                                    field.as_str(),
                                    "from_cstr" | "string_from_ptr" | "alloc"
                                ))
                            || (bname == "File"
                                && matches!(
                                    field.as_str(),
                                    "read" | "write" | "exists?" | "append" | "remove" | "size"
                                ))
                        {
                            self.errors.push(Diagnostic::new(
                                format!(
                                    "`{bname}.{field}` may allocate on the heap, which is forbidden in a `no_alloc` module"
                                ),
                                expr.span,
                            ));
                        }
                    }
                    let static_builtin_ty = match (bname.as_str(), field.as_str()) {
                        (
                            "Math",
                            "sqrt" | "cbrt" | "sin" | "cos" | "tan" | "atan2" | "exp" | "ln"
                            | "log2" | "log10" | "pow" | "floor" | "ceil" | "round" | "abs"
                            | "fmod",
                        ) => Some(Ty::Float64),
                        ("Math", "nan?" | "is_nan?" | "finite?" | "is_finite?") => Some(Ty::Bool),
                        ("Math", "fmt_f64") => Some(Ty::String),
                        ("Bits", "popcount" | "clz" | "ctz" | "bswap64") => Some(Ty::UInt64),
                        ("Bits", "bswap32") => Some(Ty::UInt32),
                        ("Simd", "add_f64x4" | "sub_f64x4" | "mul_f64x4" | "fma_f64x4" | "min_f64x4" | "max_f64x4") => {
                            Some(Ty::FixedArray(Box::new(Ty::Float64), Some(4)))
                        }
                        ("Simd", "dot_f64x4" | "hsum_f64x4") => Some(Ty::Float64),
                        ("Simd", "add_f32x4" | "sub_f32x4" | "mul_f32x4" | "fma_f32x4") => {
                            Some(Ty::FixedArray(Box::new(Ty::Float32), Some(4)))
                        }
                        ("Simd", "dot_f32x4" | "hsum_f32x4") => Some(Ty::Float32),
                        ("Simd", "add_i32x4" | "sub_i32x4" | "mul_i32x4") => {
                            Some(Ty::FixedArray(Box::new(Ty::Int32), Some(4)))
                        }
                        ("Simd", "hsum_i32x4") => Some(Ty::Int32),
                        ("Simd", "add_u8x16" | "xor_u8x16" | "min_u8x16" | "max_u8x16") => {
                            Some(Ty::FixedArray(Box::new(Ty::UInt8), Some(16)))
                        }
                        ("Clock", "now_ms" | "monotonic_ns") => Some(Ty::Int64),
                        ("Clock", "sleep_ms" | "sleep_ns") => Some(Ty::Unit),
                        ("Env", "args_count") => Some(Ty::Int64),
                        ("Env", "arg" | "get") => Some(Ty::String),
                        ("Env", "has?") => Some(Ty::Bool),
                        ("File", "read") => Some(Ty::String),
                        ("File", "write" | "exists?" | "append" | "remove") => Some(Ty::Bool),
                        ("File", "size") => Some(Ty::Int64),
                        ("Ffi", "null" | "alloc") => Some(Ty::RawPtr),
                        ("Ffi", "null?") => Some(Ty::Bool),
                        ("Ffi", "from_cstr" | "string_from_ptr") => Some(Ty::String),
                        ("Ffi", "bytes_from_ptr") => Some(Ty::Bytes),
                        ("Ffi", "cstr_len") => Some(Ty::UInt64),
                        ("Ffi", "free") => Some(Ty::Unit),
                        _ => self
                            .import_aliases
                            .get(bname)
                            .and_then(|m| self.module_pub_fns.get(&(m.clone(), field.clone())))
                            .map(|sig| sig.ret.clone())
                            .or_else(|| {
                                self.methods
                                    .get(&(bname.clone(), field.clone()))
                                    .map(|sig| sig.ret.clone())
                            })
                            .or_else(|| self.resolve_constructor_type(base, field)),
                    };
                    if let Some(ty) = static_builtin_ty {
                        let origin = if ty.is_copy() || ty.is_view() {
                            Origin::StaticLit
                        } else {
                            Origin::LocalOwned
                        };
                        return (ty, origin);
                    }
                } else {
                    if self.no_alloc {
                        if let Some(root) = Self::extract_root_ident(base) {
                            if matches!(
                                root,
                                "Array" | "StringBuf" | "Hash" | "Pool" | "Shared"
                            ) && matches!(field.as_str(), "new" | "with_capacity")
                            {
                                self.errors.push(Diagnostic::new(
                                    format!(
                                        "`{root}.{field}` allocates on the heap, which is forbidden in a `no_alloc` module"
                                    ),
                                    expr.span,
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
                            if let ExprKind::Ident(bname) = &callee.kind {
                                let static_ty = self
                                    .methods
                                    .get(&(bname.clone(), field.clone()))
                                    .map(|sig| sig.ret.clone())
                                    .or_else(|| self.resolve_constructor_type(base, field));
                                if let Some(ty) = static_ty {
                                    let origin = if ty.is_copy() || ty.is_view() {
                                        Origin::StaticLit
                                    } else {
                                        Origin::LocalOwned
                                    };
                                    return (ty, origin);
                                }
                            }
                        }
                    }
                }
                let (bty, borigin) = self.check_expr(base, env, ctx);
                if self.no_alloc
                    && matches!(field.as_str(), "to_string" | "clone" | "push!" | "resize!")
                {
                    if matches!(bty, Ty::Str | Ty::String | Ty::Array(_)) {
                        self.errors.push(Diagnostic::new(
                            format!("method `.{field}` may allocate on the heap, which is forbidden in a `no_alloc` module"),
                            expr.span,
                        ));
                    }
                }
                let inner_ty = match bty.base_ty() {
                    Ty::Struct { name, .. } => self
                        .structs
                        .get(name)
                        .and_then(|st| st.field_map.get(field))
                        .cloned()
                        .or_else(|| {
                            self.methods
                                .get(&(name.clone(), field.clone()))
                                .map(|s| s.ret.clone())
                        })
                        .unwrap_or(Ty::Unknown),
                    Ty::Option(inner) if *safe_nav => {
                        match inner.base_ty() {
                            Ty::Struct { name, .. } => self
                                .structs
                                .get(name)
                                .and_then(|st| st.field_map.get(field))
                                .cloned()
                                .or_else(|| {
                                    self.methods
                                        .get(&(name.clone(), field.clone()))
                                        .map(|s| s.ret.clone())
                                })
                                .unwrap_or(Ty::Unknown),
                            Ty::String | Ty::Str => match field.as_str() {
                                "size" | "len" | "byte_len" => Ty::UInt64,
                                "empty?" | "blank?" => Ty::Bool,
                                "trim" | "as_str" => Ty::Str,
                                _ => Ty::Unknown,
                            },
                            _ => Ty::Unknown,
                        }
                    }
                    Ty::Option(inner) => match field.as_str() {
                        "some?" | "is_some?" | "none?" | "is_none?" => Ty::Bool,
                        "unwrap" | "unwrap_or" => inner.as_ref().clone(),
                        _ => Ty::Unknown,
                    },
                    Ty::Result(ok, err) => match field.as_str() {
                        "ok?" | "is_ok?" | "err?" | "is_err?" => Ty::Bool,
                        "unwrap" | "unwrap_or" => ok.as_ref().clone(),
                        "unwrap_err" => err.as_ref().clone(),
                        _ => Ty::Unknown,
                    },
                    Ty::Float64 | Ty::Float32 => match field.as_str() {
                        "abs" | "floor" | "ceil" | "round" | "sqrt" | "cbrt" | "to_f64" => {
                            Ty::Float64
                        }
                        "to_f32" => Ty::Float32,
                        "to_i8" => Ty::Int8,
                        "to_i16" => Ty::Int16,
                        "to_i32" => Ty::Int32,
                        "to_i64" | "to_int" => Ty::Int64,
                        "to_u8" => Ty::UInt8,
                        "to_u16" => Ty::UInt16,
                        "to_u32" => Ty::UInt32,
                        "to_u64" | "to_size" => Ty::UInt64,
                        "nan?" | "is_nan?" | "finite?" | "is_finite?" => Ty::Bool,
                        _ => {
                            let tn = if matches!(bty.base_ty(), Ty::Float32) { "Float32" } else { "Float64" };
                            self.methods
                                .get(&(tn.to_string(), field.clone()))
                                .map(|s| s.ret.clone())
                                .unwrap_or(Ty::Unknown)
                        }
                    },
                    Ty::Int64
                    | Ty::Int32
                    | Ty::Int16
                    | Ty::Int8
                    | Ty::UInt64
                    | Ty::UInt32
                    | Ty::UInt16
                    | Ty::UInt8 => match field.as_str() {
                        "to_i8" => Ty::Int8,
                        "to_i16" => Ty::Int16,
                        "to_i32" => Ty::Int32,
                        "to_i64" | "to_int" | "abs" => Ty::Int64,
                        "to_u8" => Ty::UInt8,
                        "to_u16" => Ty::UInt16,
                        "to_u32" => Ty::UInt32,
                        "to_u64" | "to_size" => Ty::UInt64,
                        "to_f32" => Ty::Float32,
                        "to_f64" => Ty::Float64,
                        _ => {
                            let tn = match bty.base_ty() {
                                Ty::Int64 => "Int64",
                                Ty::Int32 => "Int32",
                                Ty::Int16 => "Int16",
                                Ty::Int8 => "Int8",
                                Ty::UInt64 => "UInt64",
                                Ty::UInt32 => "UInt32",
                                Ty::UInt16 => "UInt16",
                                Ty::UInt8 => "UInt8",
                                _ => "Int64",
                            };
                            self.methods
                                .get(&(tn.to_string(), field.clone()))
                                .map(|s| s.ret.clone())
                                .unwrap_or(Ty::Unknown)
                        }
                    },
                    Ty::Bool => self
                        .methods
                        .get(&("Bool".to_string(), field.clone()))
                        .map(|s| s.ret.clone())
                        .unwrap_or(Ty::Unknown),
                    Ty::Char => self
                        .methods
                        .get(&("Char".to_string(), field.clone()))
                        .map(|s| s.ret.clone())
                        .unwrap_or(Ty::Unknown),
                    Ty::String | Ty::Str => match field.as_str() {
                        "size" | "len" | "byte_len" => Ty::UInt64,
                        "empty?" | "blank?" | "casecmp?" | "starts_with?" | "ends_with?"
                        | "contains?" => Ty::Bool,
                        "trim" | "as_str" | "take_chars" | "take_graphemes" | "strip_prefix"
                        | "strip_suffix" | "slice" => Ty::Str,
                        "to_string" | "upcase" | "downcase" => Ty::String,
                        "bytes" | "as_bytes" => Ty::Bytes,
                        "to_array" => Ty::Array(Box::new(Ty::UInt8)),
                        "as_cstr" => Ty::CStr,
                        "as_ptr" => Ty::RawPtr,
                        "index_of" | "index_of_str" | "rindex_of" | "to_i64" | "to_int"
                        | "parse_i64" => Ty::Int64,
                        "to_f64" | "parse_f64" => Ty::Float64,
                        "byte_at" => Ty::UInt8,
                        _ => {
                            let tn = if matches!(bty.base_ty(), Ty::String) { "String" } else { "Str" };
                            self.methods
                                .get(&(tn.to_string(), field.clone()))
                                .or_else(|| self.methods.get(&("Str".to_string(), field.clone())))
                                .map(|s| s.ret.clone())
                                .unwrap_or(Ty::Unknown)
                        }
                    },
                    Ty::StringBuf => match field.as_str() {
                        "freeze" => Ty::String,
                        "size" | "len" => Ty::UInt64,
                        "empty?" => Ty::Bool,
                        "as_str" => Ty::Str,
                        "clear!" | "push!" | "push_byte!" => Ty::Unit,
                        _ => Ty::Unknown,
                    },
                    Ty::Bytes => match field.as_str() {
                        "size" | "len" => Ty::UInt64,
                        "empty?" => Ty::Bool,
                        "byte_at" => Ty::UInt8,
                        "slice" | "as_bytes" => Ty::Bytes,
                        "to_array" => Ty::Array(Box::new(Ty::UInt8)),
                        "as_ptr" => Ty::RawPtr,
                        "as_cstr" => Ty::CStr,
                        _ => self
                            .methods
                            .get(&("Bytes".to_string(), field.clone()))
                            .map(|s| s.ret.clone())
                            .unwrap_or(Ty::Unknown),
                    },
                    Ty::RawPtr | Ty::CStr => match field.as_str() {
                        "null?" | "is_null?" => Ty::Bool,
                        _ => Ty::Unknown,
                    },
                    Ty::Array(_) => match field.as_str() {
                        "size" | "len" => Ty::UInt64,
                        "empty?" => Ty::Bool,
                        "as_ptr" | "as_mut_ptr" => Ty::RawPtr,
                        "as_bytes" => Ty::Bytes,
                        "clear!" | "push!" | "reverse!" | "resize!" => Ty::Unit,
                        _ => Ty::Unknown,
                    },
                    Ty::FixedArray(_, _) => match field.as_str() {
                        "size" | "len" => Ty::UInt64,
                        "empty?" => Ty::Bool,
                        "as_ptr" | "as_mut_ptr" => Ty::RawPtr,
                        _ => Ty::Unknown,
                    },
                    _ => Ty::Unknown,
                };
                let res_ty = if *safe_nav {
                    Ty::Option(Box::new(inner_ty))
                } else {
                    inner_ty
                };
                (res_ty, borigin)
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                // MVS Rule 3: Exclusive mutability — check no two `mut` args alias the same root var,
                // and no var is passed both `mut` and borrowed in the same call!
                let mut mut_roots: HashMap<String, Span> = HashMap::new();
                let mut borrow_roots: HashMap<String, Span> = HashMap::new();

                for arg in args {
                    match &arg.value.kind {
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            expr: inner,
                        } => {
                            if let Some(root) = Self::extract_root_ident(inner) {
                                if mut_roots.contains_key(root) {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "cannot pass `mut {root}` more than once in the same call (mutable aliasing violates MVS exclusive mutability)"
                                        ),
                                        arg.span,
                                    ));
                                } else if borrow_roots.contains_key(root) {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "cannot pass `mut {root}` while `{root}` is also borrowed in the same call (MVS rule)"
                                        ),
                                        arg.span,
                                    ));
                                }
                                mut_roots.insert(root.to_string(), arg.span);
                            }
                        }
                        ExprKind::Unary {
                            op: UnaryOp::Take, ..
                        } => {}
                        _ => {
                            if let Some(root) = Self::extract_root_ident(&arg.value) {
                                if mut_roots.contains_key(root) {
                                    self.errors.push(Diagnostic::new(
                                        format!(
                                            "cannot borrow `{root}` while it is also passed as `mut {root}` in the same call (MVS rule)"
                                        ),
                                        arg.span,
                                    ));
                                }
                                borrow_roots.insert(root.to_string(), arg.span);
                            }
                        }
                    }
                }

                let (callee_ty, callee_origin) = self.check_expr(callee, env, ctx);
                let mut arg_origin = callee_origin;
                let mut first_arg_ty = Ty::Unknown;
                for (i, arg) in args.iter().enumerate() {
                    let (t, o) = self.check_expr(&arg.value, env, ctx);
                    if i == 0 {
                        first_arg_ty = t;
                    }
                    if o == Origin::LocalOwned {
                        arg_origin = Origin::LocalOwned;
                    } else if o == Origin::Param && arg_origin == Origin::StaticLit {
                        arg_origin = Origin::Param;
                    }
                }
                if let Some(blk) = block {
                    let mut inner = env.clone();
                    for p in &blk.params {
                        inner.insert(
                            p.clone(),
                            VarInfo {
                                ty: Ty::Unknown,
                                origin: Origin::Param,
                                moved: false,
                                moved_span: None,
                            },
                        );
                    }
                    for s in &blk.body {
                        self.check_stmt(s, &mut inner, ctx, false);
                    }
                }

                let ret_ty = match &callee.kind {
                    ExprKind::Ident(name) => {
                        if let Some(sig) = self.functions.get(name) {
                            sig.ret.clone()
                        } else if let Some(st) = self.structs.get(name) {
                            Ty::Struct {
                                name: st.name.clone(),
                                is_view: st.is_view,
                            }
                        } else if matches!(
                            name.as_str(),
                            "puts" | "print" | "eputs" | "eprint" | "assert"
                        ) {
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
                    ExprKind::FieldAccess { base, field, .. }
                        if matches!(field.as_str(), "new" | "with_capacity" | "filled") =>
                    {
                        if !matches!(callee_ty, Ty::Unknown) {
                            callee_ty
                        } else {
                            self.resolve_constructor_type(base, field)
                                .unwrap_or(callee_ty)
                        }
                    }
                    _ => callee_ty,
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
                self.check_expr(index, env, ctx);
                let is_range = matches!(index.kind, ExprKind::Range { .. });
                let ty = match bty {
                    Ty::Bytes if is_range => Ty::Bytes,
                    Ty::Bytes => Ty::UInt8,
                    Ty::Array(elem) | Ty::FixedArray(elem, _) | Ty::Pool(elem) => *elem,
                    _ => Ty::Unknown,
                };
                (ty, borigin)
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let mut then_env;
                match cond.as_ref() {
                    IfCond::Expr(e) => {
                        self.check_expr(e, env, ctx);
                        then_env = env.clone();
                    }
                    IfCond::Binding { pattern, value } => {
                        let (vty, vorig) = self.check_expr(value, env, ctx);
                        then_env = env.clone();
                        self.bind_pattern(pattern, &vty, vorig, &mut then_env);
                    }
                }
                let mut res_ty = Ty::Unit;
                let mut res_orig = Origin::StaticLit;
                for (idx, s) in then_branch.iter().enumerate() {
                    let last = idx + 1 == then_branch.len();
                    if last {
                        if let StmtKind::Expr(e) = &s.kind {
                            let (t, o) = self.check_expr(e, &mut then_env, ctx);
                            res_ty = t;
                            res_orig = o;
                            continue;
                        }
                    }
                    self.check_stmt(s, &mut then_env, ctx, false);
                }
                for (c, b) in elsifs {
                    let mut e_env = env.clone();
                    match c {
                        IfCond::Expr(e) => {
                            self.check_expr(e, &mut e_env, ctx);
                        }
                        IfCond::Binding { pattern, value } => {
                            let (vty, vorig) = self.check_expr(value, &mut e_env, ctx);
                            self.bind_pattern(pattern, &vty, vorig, &mut e_env);
                        }
                    }
                    for s in b {
                        self.check_stmt(s, &mut e_env, ctx, false);
                    }
                }
                if let Some(eb) = else_branch {
                    let mut e_env = env.clone();
                    for (idx, s) in eb.iter().enumerate() {
                        let last = idx + 1 == eb.len();
                        if last {
                            if let StmtKind::Expr(e) = &s.kind {
                                let (t, o) = self.check_expr(e, &mut e_env, ctx);
                                if matches!(res_ty, Ty::Unit | Ty::Unknown) {
                                    res_ty = t;
                                }
                                if o == Origin::LocalOwned {
                                    res_orig = Origin::LocalOwned;
                                }
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut e_env, ctx, false);
                    }
                }
                (res_ty, res_orig)
            }
            ExprKind::Match { scrutinee, arms } => {
                let (sty, sorig) = self.check_expr(scrutinee, env, ctx);
                let mut res_ty = Ty::Unknown;
                for arm in arms {
                    let mut a_env = env.clone();
                    self.bind_pattern(&arm.pattern, &sty, sorig, &mut a_env);
                    for (idx, s) in arm.body.iter().enumerate() {
                        if idx + 1 == arm.body.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                let (t, _) = self.check_expr(e, &mut a_env, ctx);
                                res_ty = t;
                                continue;
                            }
                        }
                        self.check_stmt(s, &mut a_env, ctx, false);
                    }
                }
                (res_ty, Origin::LocalOwned)
            }
            ExprKind::OrControl { expr: inner, fallback } => {
                let (ty, orig) = self.check_expr(inner, env, ctx);
                match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                        self.check_expr(e, env, ctx);
                    }
                    OrFallback::Block(stmts) => {
                        // TODO(swarm-sugar): check `or do ... end` fallback block result type
                        let mut inner = env.clone();
                        for s in stmts {
                            self.check_stmt(s, &mut inner, ctx, false);
                        }
                    }
                    OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
                }
                let unwrapped = match ty {
                    Ty::Option(v) => *v,
                    Ty::Result(ok, _) => *ok,
                    other => other,
                };
                (unwrapped, orig)
            }
            ExprKind::Lambda { params, body } => {
                let mut inner = env.clone();
                for p in params {
                    inner.insert(
                        p.clone(),
                        VarInfo {
                            ty: Ty::Unknown,
                            origin: Origin::Param,
                            moved: false,
                            moved_span: None,
                        },
                    );
                }
                self.check_expr(body, &mut inner, ctx);
                (Ty::Unknown, Origin::LocalOwned)
            }
            ExprKind::TrustedBlock { body, .. } => {
                let mut inner = env.clone();
                let mut res = (Ty::Unit, Origin::StaticLit);
                for (idx, s) in body.iter().enumerate() {
                    if idx + 1 == body.len() {
                        if let StmtKind::Expr(e) = &s.kind {
                            res = self.check_expr(e, &mut inner, ctx);
                            continue;
                        }
                    }
                    self.check_stmt(s, &mut inner, ctx, false);
                }
                res
            }
            ExprKind::Forall { var, domain, body } => {
                self.check_expr(domain, env, ctx);
                let mut inner = env.clone();
                inner.insert(
                    var.clone(),
                    VarInfo {
                        ty: Ty::UInt64,
                        origin: Origin::Param,
                        moved: false,
                        moved_span: None,
                    },
                );
                self.check_expr(body, &mut inner, ctx);
                (Ty::Bool, Origin::StaticLit)
            }
            ExprKind::StructUpdate { base, updates } => {
                // TODO(swarm-sugar): full field-type validation for `cfg with { ... }`
                let (bty, borig) = self.check_expr(base, env, ctx);
                for (_, v) in updates {
                    self.check_expr(v, env, ctx);
                }
                (bty, borig)
            }
            ExprKind::MapLit(entries) => {
                // TODO(swarm-sugar): infer `Map[K, V]` type for map literals
                for (k, v) in entries {
                    self.check_expr(k, env, ctx);
                    self.check_expr(v, env, ctx);
                }
                (Ty::Unknown, Origin::LocalOwned)
            }
            ExprKind::Yield(args) => {
                // TODO(swarm-sugar): full block-yield signature checking
                for a in args {
                    self.check_expr(a, env, ctx);
                }
                (Ty::Unknown, Origin::LocalOwned)
            }
            ExprKind::Spread(inner) => {
                // TODO(swarm-sugar): unwrap spread element type in array literals
                self.check_expr(inner, env, ctx);
                (Ty::Unknown, Origin::LocalOwned)
            }
        }
    }

    fn bind_pattern(
        &self,
        pattern: &Pattern,
        ty: &Ty,
        origin: Origin,
        env: &mut HashMap<String, VarInfo>,
    ) {
        match pattern {
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
            Pattern::Or(pats) => {
                // TODO(swarm-sugar): validate consistent bindings across `Pattern::Or`
                for p in pats {
                    self.bind_pattern(p, ty, origin, env);
                }
            }
            Pattern::Ident(name) => {
                let inner = match ty {
                    Ty::Option(v) => v.as_ref().clone(),
                    Ty::Result(ok, _) => ok.as_ref().clone(),
                    other => other.clone(),
                };
                env.insert(
                    name.clone(),
                    VarInfo {
                        ty: inner,
                        origin,
                        moved: false,
                        moved_span: None,
                    },
                );
            }
            Pattern::Tuple(pats) => {
                for (i, p) in pats.iter().enumerate() {
                    let elem = match ty {
                        Ty::Tuple(ts) => ts.get(i).cloned().unwrap_or(Ty::Unknown),
                        _ => Ty::Unknown,
                    };
                    self.bind_pattern(p, &elem, origin, env);
                }
            }
            Pattern::Variant { path, args } => {
                let vname = path.last().map(|s| s.as_str()).unwrap_or("");
                match ty {
                    Ty::Option(inner) if vname == "Some" => {
                        if let Some(p0) = args.first() {
                            self.bind_pattern(p0, inner, origin, env);
                        }
                    }
                    Ty::Result(ok, err) => {
                        if vname == "Ok" {
                            if let Some(p0) = args.first() {
                                self.bind_pattern(p0, ok, origin, env);
                            }
                        } else if vname == "Err" {
                            if let Some(p0) = args.first() {
                                self.bind_pattern(p0, err, origin, env);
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
                            self.bind_pattern(p, &fty, origin, env);
                        }
                    }
                    _ => {
                        for p in args {
                            self.bind_pattern(p, &Ty::Unknown, origin, env);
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
            ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } if !type_args.is_empty() && args.is_empty() && block.is_none() => {
                match &callee.kind {
                    ExprKind::Ident(name) => (name.as_str(), type_args.as_slice()),
                    _ => return None,
                }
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
            "StringBuf" => Some(Ty::StringBuf),
            "Array" => Some(Ty::Array(Box::new(first_ty))),
            "Pool" => Some(Ty::Pool(Box::new(first_ty))),
            "FixedArray" => {
                let len = type_args.get(1).and_then(|a| match a {
                    TypeArg::ConstExpr(Expr {
                        kind: ExprKind::IntLit(s),
                        ..
                    }) => s.replace('_', "").parse::<usize>().ok(),
                    _ => None,
                });
                Some(Ty::FixedArray(Box::new(first_ty), len))
            }
            _ => self.structs.get(root).map(|st| Ty::Struct {
                name: st.name.clone(),
                is_view: st.is_view,
            }),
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
}

struct FnCtx {
    self_struct: Option<String>,
    ret_ty: Ty,
    uses_clause: Option<HashMap<String, bool>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_view_field_inside_persistent_struct() {
        let src = r#"
module BadStruct
struct User
  name: Str
end
"#;
        let errs = check_str(src).expect_err("persistent struct storing Str must fail MVS check");
        assert!(errs[0].message.contains("second-class view"));
    }

    #[test]
    fn allows_view_field_inside_view_struct() {
        let src = r#"
module GoodView
view struct Packet
  header: Str
  payload: Bytes
end
"#;
        check_str(src).expect("view struct holding Str/Bytes must pass");
    }

    #[test]
    fn rejects_returning_view_derived_from_local() {
        let src = r#"
module BadEscape
def leaked -> Str
  local_s = "hola #{1 + 2}"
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
  buf = StringBuf.new
  buf.freeze
end
"#;
        let errs = check_str(src).expect_err("StringBuf.new in no_alloc must fail");
        assert!(errs[0].message.contains("no_alloc"));
    }

    #[test]
    fn allows_no_alloc_safe_builtins_and_rejects_allocating_ones() {
        let good = r#"
module EmbeddedOk
  no_alloc
def compute(s: Str, x: Float64, bits: UInt64) -> Float64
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
        assert_eq!(entries.len(), 6);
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
    mut view: Str,
    mut ptr: RawPtr
  ) -> Int32 as "sys_fill_all"
end

def run -> Int32
  a: Int32 = 1
  b: Int64 = 2
  s: String = "hello"
  arr = Array[UInt8].new
  view: Str = "world"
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
  pub def open(path: Str) -> Result[File, Str]
    Ok(File.new(fd: 3))
  end

  pub def create(path: Str) -> Result[File, Str]
    Ok(File.new(fd: 4))
  end

  pub def open_with(path: Str, flags: Int32) -> Result[File, Str]
    Ok(File.new(fd: 5))
  end

  pub def read!(mut buf: Array[UInt8]) -> Int64
    @fd.to_i64
  end

  pub def write!(data: Str) -> Int64
    data.size.to_i64
  end
end

def main
  # Legacy 6 File.* builtins continue to work
  s: String = File.read("a.txt")
  ok: Bool = File.exists?("a.txt")
  sz: Int64 = File.size("a.txt")

  # Struct File constructors, static methods, and instance methods work without conflict
  f0: File = File.new(fd: 1)
  r1: Result[File, Str] = File.open("a.txt")
  r2: Result[File, Str] = File.create("b.txt")
  r3: Result[File, Str] = File.open_with("c.txt", 0)
  f1: File = r1.unwrap
  buf = Array[UInt8].new
  n1: Int64 = f1.read!(mut buf)
  n2: Int64 = f0.write!("hi")
  _all = (s, ok, sz, r2, r3, n1, n2)
end
"#;
        check_str(src).expect("struct File and legacy File.* builtins must coexist cleanly");
    }
}
