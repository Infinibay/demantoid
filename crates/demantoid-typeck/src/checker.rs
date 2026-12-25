use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use demantoid_ast::*;

use crate::{CheckedProgram, FnSig, StructInfo, TraitInfo, Ty};

pub(crate) const MAX_TYPECK_DEPTH: usize = 64;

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
    pub(crate) cfg: CfgContext,
    pub(crate) factories: HashMap<String, FactoryDecl>,
    pub(crate) mocked_targets: HashSet<String>,
    pub(crate) instance_mocked_structs: HashSet<String>,
    pub(crate) mocked_traits: HashSet<String>,
    pub(crate) local_user_fns: HashSet<String>,
    pub(crate) depth: usize,
    pub(crate) depth_exceeded: bool,
    pub(crate) errors: Vec<Diagnostic>,
    pub(crate) warnings: Vec<Diagnostic>,
}

impl Checker {
    pub(crate) fn new(
        program: Program,
        imported_programs: Vec<Program>,
        imported_paths: Vec<Option<PathBuf>>,
        mut import_aliases: HashMap<String, String>,
        cfg: CfgContext,
    ) -> Self {
        for p in std::iter::once(&program).chain(imported_programs.iter()) {
            for dir in &p.directives {
                if let Directive::Import { path, alias, .. } = dir {
                    if let Some(a) = alias {
                        import_aliases
                            .entry(a.clone())
                            .or_insert_with(|| path.join("."));
                    } else if let Some(last) = path.last() {
                        import_aliases
                            .entry(last.clone())
                            .or_insert_with(|| path.join("."));
                    }
                }
            }
            if let Some(m) = &p.module {
                import_aliases.entry(m.clone()).or_insert_with(|| m.clone());
            }
        }
        let no_alloc = program
            .directives
            .iter()
            .any(|d| matches!(d, Directive::NoAlloc { .. }));
        let is_test = cfg.test;
        let cfg = cfg.with_no_alloc(no_alloc);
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
            cfg,
            factories: HashMap::new(),
            mocked_targets: HashSet::new(),
            instance_mocked_structs: HashSet::new(),
            mocked_traits: HashSet::new(),
            local_user_fns: HashSet::new(),
            depth: 0,
            depth_exceeded: false,
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub(crate) fn run(mut self) -> Result<CheckedProgram, Vec<Diagnostic>> {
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
                cfg: self.cfg,
                factories: self.factories,
                mocked_targets: self.mocked_targets,
                instance_mocked_structs: self.instance_mocked_structs,
                mocked_traits: self.mocked_traits,
                local_user_fns: self.local_user_fns,
                warnings: self.warnings,
            })
        } else {
            Err(self.errors)
        }
    }
}
