use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use demantoid_ast::*;

use crate::{CheckedProgram, FnSig, StructInfo, TraitInfo, Ty};

pub(crate) const MAX_TYPECK_DEPTH: usize = 64;

pub(crate) struct Checker {
    pub(crate) program: Program,
    pub(crate) imported_programs: Vec<Program>,
    pub(crate) imported_paths: Vec<Option<PathBuf>>,
    pub(crate) imported_is_stdlib: Vec<bool>,
    pub(crate) imported_local_aliases: Vec<HashMap<String, String>>,
    pub(crate) import_aliases: HashMap<String, String>,
    pub(crate) loaded_modules: HashSet<String>,
    pub(crate) module_pub_fns: HashMap<(String, String), FnSig>,
    pub(crate) module_pub_consts: HashMap<(String, String), Ty>,
    pub(crate) structs: HashMap<String, StructInfo>,
    pub(crate) enums: HashMap<String, Vec<String>>,
    pub(crate) enum_variants: HashMap<(String, String), Vec<Ty>>,
    pub(crate) traits: HashMap<String, TraitInfo>,
    pub(crate) trait_impls: HashMap<String, HashSet<String>>,
    pub(crate) trait_impl_args: HashMap<(String, String), Vec<Ty>>,
    pub(crate) methods: HashMap<(String, String), FnSig>,
    pub(crate) mutating_methods: HashSet<(String, String)>,
    pub(crate) functions: HashMap<String, FnSig>,
    pub(crate) consts: HashMap<String, Ty>,
    pub(crate) statics: HashMap<String, (Ty, bool)>,
    pub(crate) extern_libs: HashSet<String>,
    pub(crate) fn_generics: HashMap<String, Vec<GenericParam>>,
    pub(crate) module_fn_generics: HashMap<(String, String), Vec<GenericParam>>,
    pub(crate) method_generics: HashMap<(String, String), Vec<GenericParam>>,
    pub(crate) struct_generics: HashMap<String, Vec<GenericParam>>,
    pub(crate) type_aliases: HashMap<String, Ty>,
    pub(crate) active_type_params: HashSet<String>,
    pub(crate) active_type_param_bounds: HashMap<String, HashSet<String>>,
    pub(crate) no_alloc: bool,
    pub(crate) freestanding: bool,
    pub(crate) has_alloc_hooks: bool,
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
        imported_is_stdlib: Vec<bool>,
        imported_local_aliases: Vec<HashMap<String, String>>,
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
        let freestanding = cfg.freestanding
            || program
                .directives
                .iter()
                .any(|d| matches!(d, Directive::Freestanding { .. }));
        let no_alloc = freestanding
            || program
                .directives
                .iter()
                .any(|d| matches!(d, Directive::NoAlloc { .. }));
        let is_test = cfg.test;
        let cfg = cfg
            .with_no_alloc(no_alloc)
            .with_freestanding(freestanding);
        let mut loaded_modules = HashSet::new();
        for p in std::iter::once(&program).chain(imported_programs.iter()) {
            if let Some(m) = &p.module {
                loaded_modules.insert(m.clone());
            }
        }
        Self {
            program,
            imported_programs,
            imported_paths,
            imported_is_stdlib,
            imported_local_aliases,
            import_aliases,
            loaded_modules,
            module_pub_fns: HashMap::new(),
            module_pub_consts: HashMap::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            enum_variants: HashMap::new(),
            traits: HashMap::new(),
            trait_impls: HashMap::new(),
            trait_impl_args: HashMap::new(),
            methods: HashMap::new(),
            mutating_methods: HashSet::new(),
            functions: HashMap::new(),
            consts: HashMap::new(),
            statics: HashMap::new(),
            extern_libs: HashSet::new(),
            fn_generics: HashMap::new(),
            module_fn_generics: HashMap::new(),
            method_generics: HashMap::new(),
            struct_generics: HashMap::new(),
            type_aliases: HashMap::new(),
            active_type_params: HashSet::new(),
            active_type_param_bounds: HashMap::new(),
            no_alloc,
            freestanding,
            has_alloc_hooks: false,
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

        // Pass 2b: reject infinite-size direct value recursion (suggest `indirect` / `Box[T]` or `Pool[T]`)
        self.check_recursive_value_types(&all_items);

        // Pass 3: check traits, impls, `via`, `delegate`, and `factory` declarations
        self.check_impl_rules(&all_items);
        self.collect_factories_in(&all_items);
        self.check_all_factories();

        // Pass 3b: validate freestanding lifecycle & memory hooks (`#[entry]`, `#[panic_handler]`,
        // `#[alloc]`/`#[free]`/`#[realloc]`/`#[oom_handler]`, `#[section]`, `#[export]`, `#[interrupt]`, `#[naked]`).
        self.check_freestanding_hooks(&all_items);

        // Pass 4: check function bodies (MVS ownership, mut aliasing, view escape, `uses`, `no_alloc`)
        // Check imported modules first so type/ownership errors in imported modules are reported
        // when checking the importing module (tagged with the imported file path when known).
        let saved_no_alloc = self.no_alloc;
        let saved_functions = self.functions.clone();
        let saved_consts = self.consts.clone();
        let saved_statics = self.statics.clone();
        let saved_fn_generics = self.fn_generics.clone();
        for (idx, imp) in imported_clones.iter().enumerate() {
            let imp_no_alloc = imp.directives.iter().any(|d| {
                matches!(d, Directive::NoAlloc { .. } | Directive::Freestanding { .. })
            });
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
        self.statics = saved_statics;
        self.fn_generics = saved_fn_generics;

        let main_items = self.program.items.clone();
        self.check_items_bodies(&main_items, None);

        if self.errors.is_empty() {
            Ok(CheckedProgram {
                program: self.program,
                imported_programs: self.imported_programs,
                imported_paths: self.imported_paths,
                imported_is_stdlib: self.imported_is_stdlib,
                imported_local_aliases: self.imported_local_aliases,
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
                freestanding: self.freestanding,
                has_alloc_hooks: self.has_alloc_hooks,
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

    fn check_freestanding_hooks(&mut self, items: &[Item]) {
        #[derive(Default)]
        struct HookSpans {
            entry: Vec<Span>,
            panic: Vec<Span>,
            alloc: Vec<Span>,
            free: Vec<Span>,
            realloc: Vec<Span>,
            oom: Vec<Span>,
        }

        fn visit_items(checker: &mut Checker, items: &[Item], hooks: &mut HookSpans) {
            for item in items {
                match &item.kind {
                    ItemKind::Module(m) => visit_items(checker, &m.items, hooks),
                    ItemKind::Fn(f) => {
                        let attrs: Vec<Attribute> = item
                            .attrs
                            .iter()
                            .chain(f.attrs.iter())
                            .cloned()
                            .collect();
                        let param_tys: Vec<Ty> = f
                            .params
                            .iter()
                            .filter_map(|p| match p {
                                Param::Regular { ty, .. } => Some(checker.resolve_type(ty)),
                                _ => None,
                            })
                            .collect();
                        let ret_ty = f
                            .ret
                            .as_ref()
                            .map(|r| checker.resolve_type(&r.ty))
                            .unwrap_or(Ty::Unit);

                        for attr in &attrs {
                            match attr.name.as_str() {
                                "entry" => {
                                    hooks.entry.push(attr.span);
                                }
                                "export" => {
                                    if attr.args.first().is_none_or(|s| s.trim().is_empty()) {
                                        checker.errors.push(
                                            Diagnostic::new(
                                                "`#[export(\"...\")]` requires a non-empty symbol name",
                                                attr.span,
                                            )
                                            .with_code("K0004"),
                                        );
                                    }
                                    if !f.generics.is_empty() {
                                        checker.errors.push(
                                            Diagnostic::new(
                                                "`#[export]` cannot be applied to a generic function",
                                                attr.span,
                                            )
                                            .with_code("K0004"),
                                        );
                                    }
                                }
                                "section" => {
                                    if attr.args.first().is_none_or(|s| s.trim().is_empty()) {
                                        checker.errors.push(
                                            Diagnostic::new(
                                                "`#[section(\"...\")]` requires a non-empty section name (e.g. `#[section(\".boot\")]`)",
                                                attr.span,
                                            )
                                            .with_code("K0004"),
                                        );
                                    }
                                }
                                "panic_handler" => {
                                    hooks.panic.push(attr.span);
                                    let valid_sig = param_tys.len() == 3
                                        && matches!(param_tys[0], Ty::Str)
                                        && matches!(param_tys[1], Ty::Str)
                                        && matches!(param_tys[2], Ty::Int32)
                                        && matches!(ret_ty, Ty::Never);
                                    if !valid_sig {
                                        checker.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "`#[panic_handler]` `{}` must have signature `(msg: StrView, file: StrView, line: Int32) -> Never`",
                                                    f.name
                                                ),
                                                f.span,
                                            )
                                            .with_code("K0005"),
                                        );
                                    }
                                }
                                "alloc" => {
                                    hooks.alloc.push(attr.span);
                                    let valid_sig = param_tys.len() == 2
                                        && matches!(param_tys[0], Ty::UInt64)
                                        && matches!(param_tys[1], Ty::UInt64)
                                        && matches!(ret_ty, Ty::RawPtr);
                                    if !valid_sig {
                                        checker.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "`#[alloc]` `{}` must have signature `(size: UInt64, align: UInt64) -> RawPtr`",
                                                    f.name
                                                ),
                                                f.span,
                                            )
                                            .with_code("K0005"),
                                        );
                                    }
                                }
                                "free" => {
                                    hooks.free.push(attr.span);
                                    let valid_sig = param_tys.len() == 3
                                        && matches!(param_tys[0], Ty::RawPtr)
                                        && matches!(param_tys[1], Ty::UInt64)
                                        && matches!(param_tys[2], Ty::UInt64)
                                        && matches!(ret_ty, Ty::Unit);
                                    if !valid_sig {
                                        checker.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "`#[free]` `{}` must have signature `(ptr: RawPtr, size: UInt64, align: UInt64)`",
                                                    f.name
                                                ),
                                                f.span,
                                            )
                                            .with_code("K0005"),
                                        );
                                    }
                                }
                                "realloc" => {
                                    hooks.realloc.push(attr.span);
                                    let valid_sig = param_tys.len() == 4
                                        && matches!(param_tys[0], Ty::RawPtr)
                                        && matches!(param_tys[1], Ty::UInt64)
                                        && matches!(param_tys[2], Ty::UInt64)
                                        && matches!(param_tys[3], Ty::UInt64)
                                        && matches!(ret_ty, Ty::RawPtr);
                                    if !valid_sig {
                                        checker.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "`#[realloc]` `{}` must have signature `(ptr: RawPtr, old_size: UInt64, new_size: UInt64, align: UInt64) -> RawPtr`",
                                                    f.name
                                                ),
                                                f.span,
                                            )
                                            .with_code("K0005"),
                                        );
                                    }
                                }
                                "oom_handler" => {
                                    hooks.oom.push(attr.span);
                                    let valid_sig = param_tys.len() == 2
                                        && matches!(param_tys[0], Ty::UInt64)
                                        && matches!(param_tys[1], Ty::UInt64)
                                        && matches!(ret_ty, Ty::Never);
                                    if !valid_sig {
                                        checker.errors.push(
                                            Diagnostic::new(
                                                format!(
                                                    "`#[oom_handler]` `{}` must have signature `(size: UInt64, align: UInt64) -> Never`",
                                                    f.name
                                                ),
                                                f.span,
                                            )
                                            .with_code("K0005"),
                                        );
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        let mut hooks = HookSpans::default();
        visit_items(self, items, &mut hooks);

        for (label, spans) in [
            ("#[entry]", &hooks.entry),
            ("#[panic_handler]", &hooks.panic),
            ("#[alloc]", &hooks.alloc),
            ("#[free]", &hooks.free),
            ("#[realloc]", &hooks.realloc),
            ("#[oom_handler]", &hooks.oom),
        ] {
            if spans.len() > 1 {
                self.errors.push(
                    Diagnostic::new(
                        format!("duplicate `{label}` definition (at most one is allowed per program)"),
                        spans[1],
                    )
                    .with_code("K0003"),
                );
            }
        }

        let has_alloc = !hooks.alloc.is_empty();
        let has_free = !hooks.free.is_empty();
        if has_alloc != has_free {
            let sp = hooks.alloc.first().or(hooks.free.first()).copied().unwrap();
            self.errors.push(
                Diagnostic::new(
                    "`#[alloc]` and `#[free]` must always be defined as a pair",
                    sp,
                )
                .with_code("K0001")
                .with_help("define both `#[alloc]` and `#[free]` to enable heap allocation in `freestanding` mode"),
            );
        }

        if (!hooks.realloc.is_empty() || !hooks.oom.is_empty()) && !(has_alloc && has_free) {
            let sp = hooks.realloc.first().or(hooks.oom.first()).copied().unwrap();
            self.errors.push(
                Diagnostic::new(
                    "`#[realloc]` and `#[oom_handler]` require both `#[alloc]` and `#[free]` to be defined",
                    sp,
                )
                .with_code("K0002"),
            );
        }

        if has_alloc && has_free {
            self.has_alloc_hooks = true;
            // Progressive heap unlock: if the program is `freestanding` without an explicit
            // `no_alloc` directive, defining `#[alloc]` + `#[free]` unlocks heap types
            // (`Array`, `String`, `Map`, `Pool`) outside of allocator/panic hook bodies.
            let explicit_no_alloc = self
                .program
                .directives
                .iter()
                .any(|d| matches!(d, Directive::NoAlloc { .. }));
            if self.freestanding && !explicit_no_alloc {
                self.no_alloc = false;
            }
        }
    }
}
