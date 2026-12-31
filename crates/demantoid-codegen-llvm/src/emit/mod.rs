pub(crate) mod ctx;
pub(crate) mod metadata;

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use demantoid_ast::*;
use demantoid_opt::{
    AllocProfile, LtoMode, OptConfig, OptLevel, OptStats, ProgramAnalysis, TargetAbi, TargetArch,
    TargetOs, TargetSpec,
};
use demantoid_typeck::CheckedProgram;

use crate::pipeline::{self, EmitTargets, LinkConfig};
use crate::*;

/// Controls runtime enforcement of `requires`/`ensures` contracts in non-`verified` functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContractMode {
    /// Enforce `requires`/`ensures` at runtime in non-`verified` functions (default).
    #[default]
    Always,
    /// Enforce `requires`/`ensures` at runtime only in `-O0` / debug builds.
    Debug,
    /// Disable runtime contract checks in non-`verified` functions.
    Off,
}

#[derive(Debug, Clone)]
pub struct CodegenOptions {
    pub target: TargetArch,
    pub target_os: TargetOs,
    pub target_abi: TargetAbi,
    pub runtime_contracts: bool,
    pub retain_guards: bool,
    pub contract_mode: ContractMode,
    pub debug_info: bool,
    pub opt_level: OptLevel,
    pub cpu: Option<String>,
    pub features: Vec<String>,
    pub lto: LtoMode,
    pub fast_math: bool,
    pub auto_parallel: bool,
    pub parallel_threshold: i64,
    pub emit_opt_report: bool,
    pub alloc_profile: AllocProfile,
    pub link_libs: Vec<String>,
    pub link_dirs: Vec<String>,
    pub c_sources: Vec<PathBuf>,
    pub freestanding: bool,
    pub shared: bool,
    pub dm_abi: bool,
    pub emit_dmh: Option<PathBuf>,
    pub dm_meta_specs_hash: String,
    pub dm_meta_capabilities: u64,
    pub dm_meta_verified_all: bool,
    pub linker_script: Option<PathBuf>,
    pub source_file: Option<PathBuf>,
}

impl CodegenOptions {
    pub fn for_level(level: OptLevel, target: TargetArch) -> Self {
        Self::for_target(level, TargetSpec::from_arch(target))
    }

    pub fn for_target(level: OptLevel, spec: TargetSpec) -> Self {
        let cfg = OptConfig::for_target(level, spec);
        Self {
            target: cfg.target,
            target_os: cfg.target_os,
            target_abi: cfg.target_abi,
            runtime_contracts: cfg.runtime_contracts,
            retain_guards: false,
            contract_mode: ContractMode::Always,
            debug_info: level == OptLevel::O0,
            opt_level: cfg.level,
            cpu: cfg.cpu,
            features: cfg.features,
            lto: cfg.lto,
            fast_math: cfg.fast_math,
            auto_parallel: cfg.auto_parallel,
            parallel_threshold: cfg.parallel_threshold,
            emit_opt_report: cfg.emit_opt_report,
            alloc_profile: cfg.alloc_profile,
            link_libs: Vec::new(),
            link_dirs: Vec::new(),
            c_sources: Vec::new(),
            freestanding: spec.is_bare_metal(),
            shared: false,
            dm_abi: false,
            emit_dmh: None,
            dm_meta_specs_hash: String::new(),
            dm_meta_capabilities: 0,
            dm_meta_verified_all: false,
            linker_script: None,
            source_file: None,
        }
    }

    pub fn target_spec(&self) -> TargetSpec {
        TargetSpec {
            arch: self.target,
            os: self.target_os,
            abi: self.target_abi,
        }
    }

    pub fn to_opt_config(&self) -> OptConfig {
        let spec = self.target_spec();
        OptConfig {
            level: self.opt_level,
            target: self.target,
            target_os: self.target_os,
            target_abi: self.target_abi,
            cpu: self.cpu.clone(),
            features: self.features.clone(),
            lto: self.lto,
            fast_math: self.fast_math || self.opt_level.is_fast_math(),
            auto_parallel: self.auto_parallel && spec.supports_threads(),
            parallel_threshold: self.parallel_threshold,
            runtime_contracts: self.runtime_contracts,
            emit_opt_report: self.emit_opt_report,
            alloc_profile: self.alloc_profile,
        }
    }
}

impl Default for CodegenOptions {
    fn default() -> Self {
        Self::for_target(OptLevel::O2, TargetSpec::host())
    }
}


pub fn emit_llvm_ir(
    checked: &CheckedProgram,
    opts: &CodegenOptions,
) -> Result<String, Vec<Diagnostic>> {
    emit_llvm_ir_with_stats(checked, opts).map(|(ir, _)| ir)
}

struct EmittedProgramIr {
    ir: String,
    stats: OptStats,
    exported_syms: Vec<String>,
    root_fn_syms: HashSet<String>,
    sym_to_module: HashMap<String, String>,
    dm_meta_module: Option<demantoid_ast::dm_meta::DmMetaModule>,
}

fn emit_llvm_ir_with_exports(
    checked: &CheckedProgram,
    opts: &CodegenOptions,
) -> Result<EmittedProgramIr, Vec<Diagnostic>> {
    let opt_cfg = opts.to_opt_config();
    let (opt_checked, analysis, stats) = demantoid_opt::optimize_program(checked, &opt_cfg);
    let mut cg = LlvmCodegen::new(&opt_checked, opts.clone(), analysis, stats);
    let ir = cg.generate(checked)?;
    let mut exported_syms: Vec<String> = cg.exported_fn_syms.into_iter().collect();
    exported_syms.sort();
    Ok(EmittedProgramIr {
        ir,
        stats: cg.stats,
        exported_syms,
        root_fn_syms: cg.root_fn_syms,
        sym_to_module: cg.sym_to_module,
        dm_meta_module: cg.dm_meta_module,
    })
}

pub fn emit_llvm_ir_with_stats(
    checked: &CheckedProgram,
    opts: &CodegenOptions,
) -> Result<(String, OptStats), Vec<Diagnostic>> {
    let emitted = emit_llvm_ir_with_exports(checked, opts)?;
    Ok((emitted.ir, emitted.stats))
}

pub fn compile_to_native_full(
    checked: &CheckedProgram,
    opts: &CodegenOptions,
    runtime_c_path: &Path,
    emit: &EmitTargets<'_>,
) -> Result<OptStats, Vec<Diagnostic>> {
    let EmittedProgramIr {
        ir: raw_ir,
        mut stats,
        exported_syms,
        root_fn_syms,
        sym_to_module,
        dm_meta_module,
    } = emit_llvm_ir_with_exports(checked, opts)?;

    let cfg_ctx = opts
        .target_spec()
        .cfg_context(checked.no_alloc)
        .with_test(checked.cfg.test)
        .with_bench(checked.cfg.bench)
        .with_bench_name(checked.cfg.bench_name.clone());
    let mut auto_libs: Vec<String> = Vec::new();
    for p in &checked.imported_programs {
        collect_extern_link_libs(&p.items, &cfg_ctx, &mut auto_libs);
    }
    collect_extern_link_libs(&checked.program.items, &cfg_ctx, &mut auto_libs);

    let mut dmh_libs: Vec<PathBuf> = Vec::new();
    for imp_path in checked.imported_paths.iter().flatten() {
        if imp_path.extension().and_then(|e| e.to_str()) == Some("dmh") {
            if let Ok(src) = std::fs::read_to_string(imp_path) {
                let hdrs = demantoid_ast::dm_meta::parse_dmh_headers(&src);
                if let Some(lib_name) = hdrs.get("lib") {
                    let dir = imp_path.parent().unwrap_or_else(|| Path::new("."));
                    let cand = dir.join(lib_name);
                    if cand.is_file() && !dmh_libs.contains(&cand) {
                        dmh_libs.push(cand);
                    }
                }
            }
        }
    }

    let is_freestanding = checked.freestanding || opts.freestanding || opts.target_spec().is_bare_metal();
    let link_cfg = LinkConfig {
        runtime_c_path: runtime_c_path.to_path_buf(),
        c_sources: opts.c_sources.clone(),
        link_libs: opts.link_libs.clone(),
        link_dirs: opts.link_dirs.clone(),
        auto_libs,
        dmh_libs,
        freestanding: is_freestanding,
        shared: opts.shared,
        exported_syms,
        linker_script: opts.linker_script.clone(),
        debug_info: opts.debug_info,
        root_fn_syms,
        sym_to_module,
    };

    pipeline::run_llvm_pipeline(&raw_ir, &opts.to_opt_config(), &link_cfg, emit, &mut stats)?;
    if let (Some(dmh_path), Some(meta)) = (&opts.emit_dmh, &dm_meta_module) {
        let bin_sha = std::fs::read(emit.output_path)
            .ok()
            .map(|bytes| demantoid_ast::dm_meta::sha256_hex(&bytes));
        let lib_file_name = emit
            .output_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("libdemantoid.so");
        let dmh_src = meta.render_dmh(lib_file_name, bin_sha.as_deref());
        if let Some(parent) = dmh_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        std::fs::write(dmh_path, dmh_src).map_err(|e| {
            vec![Diagnostic::new(
                format!("failed to write .dmh header `{}`: {e}", dmh_path.display()),
                Span::default(),
            )
            .with_code("C0009")]
        })?;
    }
    Ok(stats)
}

pub fn compile_to_native(
    checked: &CheckedProgram,
    opts: &CodegenOptions,
    runtime_c_path: &Path,
    output_path: &Path,
    emit_llvm: Option<&Path>,
    emit_asm: Option<&Path>,
) -> Result<(), Vec<Diagnostic>> {
    let emit = EmitTargets {
        output_path,
        emit_llvm,
        emit_llvm_unopt: None,
        emit_bc: None,
        emit_asm,
    };
    compile_to_native_full(checked, opts, runtime_c_path, &emit)?;
    Ok(())
}

pub(crate) fn collect_extern_link_libs(items: &[Item], cfg: &CfgContext, out: &mut Vec<String>) {
    for item in items {
        if !attrs_active(&item.attrs, cfg) {
            continue;
        }
        match &item.kind {
            ItemKind::Module(m) => {
                let mod_no_alloc = cfg.no_alloc
                    || m.directives.iter().any(|d| {
                        matches!(
                            d,
                            Directive::NoAlloc { attrs, .. } | Directive::Freestanding { attrs, .. }
                                if attrs_active(attrs, cfg)
                        )
                    });
                let mod_cfg = cfg.with_no_alloc(mod_no_alloc);
                collect_extern_link_libs(&m.items, &mod_cfg, out);
            }
            ItemKind::ExternSpec(es) => {
                if let Some(ref lib) = es.link_lib {
                    if !out.contains(lib) {
                        out.push(lib.clone());
                    }
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn flatten_items(items: &[Item], out: &mut Vec<Item>) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => flatten_items(&m.items, out),
            _ => out.push(item.clone()),
        }
    }
}

pub(crate) struct LlvmCodegen {
    pub(crate) opts: CodegenOptions,
    pub(crate) analysis: ProgramAnalysis,
    pub(crate) stats: OptStats,
    pub(crate) all_items: Vec<Item>,
    pub(crate) all_modules: Vec<(String, bool, Vec<Item>)>, // (mod_name, is_imported, items)
    pub(crate) import_aliases: HashMap<String, String>,     // alias -> mod_name
    pub(crate) current_module: String,
    pub(crate) root_module: String,
    pub(crate) root_fn_syms: HashSet<String>,
    pub(crate) sym_to_module: HashMap<String, String>,
    pub(crate) consts: HashMap<String, i64>,
    pub(crate) statics: HashMap<String, (String, CgTy, bool)>,
    pub(crate) const_decls: HashMap<String, (TypeExpr, Expr)>,
    pub(crate) module_consts: HashMap<(String, String), i64>,
    pub(crate) module_const_decls: HashMap<(String, String), (TypeExpr, Expr)>,
    pub(crate) known_module_names: HashSet<String>,
    pub(crate) type_aliases: HashMap<String, CgTy>,
    pub(crate) structs: HashMap<String, StructLayout>,
    pub(crate) generic_structs: HashMap<String, StructDecl>,
    pub(crate) generic_struct_repr_c: HashSet<String>,
    pub(crate) struct_generics_origin: HashMap<String, (String, HashMap<String, CgTy>)>,
    pub(crate) enums: HashMap<String, HashMap<String, i32>>,
    pub(crate) payload_enums: HashMap<String, EnumLayout>,
    pub(crate) result_types: HashMap<String, (CgTy, CgTy)>,
    pub(crate) traits: HashMap<String, TraitDecl>,
    pub(crate) trait_modules: HashMap<String, String>,
    pub(crate) struct_trait_impls: HashMap<String, Vec<(String, TypeExpr, String)>>,
    pub(crate) fn_metas: HashMap<String, FnMeta>,
    pub(crate) module_fn_metas: HashMap<(String, String), FnMeta>,
    pub(crate) method_metas: HashMap<(String, String), FnMeta>,
    pub(crate) spec_fn_names: HashSet<String>,
    pub(crate) block_fns: HashMap<String, (String, FnDecl)>,
    pub(crate) module_block_fns: HashMap<(String, String), FnDecl>,
    pub(crate) block_methods: HashMap<(String, String), (String, FnDecl)>,
    pub(crate) extern_fns: HashMap<(String, String), ExternFnMeta>,
    pub(crate) generic_fns: HashMap<String, (String, FnDecl)>,
    pub(crate) module_generic_fns: HashMap<(String, String), FnDecl>,
    pub(crate) generic_impls: HashMap<String, Vec<(String, ImplDecl)>>,
    pub(crate) drop_impls: HashSet<String>,
    pub(crate) generic_drop_impls: HashSet<String>,
    pub(crate) monomorphized: HashSet<String>,
    #[allow(clippy::type_complexity)]
    pub(crate) pending_monos: Vec<(String, FnDecl, Option<String>, HashMap<String, CgTy>, String)>,
    pub(crate) extra_types: Vec<String>,
    pub(crate) extra_decls: std::collections::BTreeSet<String>,
    pub(crate) extra_attr_groups: Vec<String>,
    pub(crate) extra_attr_map: HashMap<String, usize>,
    pub(crate) nontemporal_md_id: Option<usize>,
    pub(crate) likely_branch_md_id: Option<usize>,
    pub(crate) tbaa_md_ids: Option<(usize, usize)>,
    pub(crate) nonneg_size_range_md_id: Option<usize>,
    pub(crate) int_range_md_cache: HashMap<(u32, i128, i128), usize>,
    pub(crate) address_taken_fn_names: HashSet<String>,
    pub(crate) no_direct_reg_fns: HashSet<String>,
    pub(crate) outlined_fns: String,
    pub(crate) globals: String,
    pub(crate) body_ir: String,
    pub(crate) entry_allocas: String,
    pub(crate) str_cache: HashMap<String, (String, usize)>,
    pub(crate) loop_md_nodes: Vec<String>,
    pub(crate) di_cu_id: Option<usize>,
    pub(crate) di_file_id: Option<usize>,
    pub(crate) di_subr_ty_id: Option<usize>,
    pub(crate) di_loc_cache: HashMap<(usize, u32, u32), usize>,
    pub(crate) di_md_nodes: Vec<String>,
    pub(crate) source_line_starts: Vec<usize>,
    pub(crate) next_md_id: usize,
    pub(crate) str_counter: usize,
    pub(crate) tmp_counter: usize,
    pub(crate) lbl_counter: usize,
    pub(crate) task_counter: usize,
    pub(crate) par_counter: usize,
    pub(crate) lambda_counter: usize,
    pub(crate) in_fast_math: bool,
    pub(crate) freestanding: bool,
    pub(crate) exported_fn_syms: HashSet<String>,
    pub(crate) c_abi_fn_syms: HashSet<String>,
    pub(crate) dm_exported_syms: HashSet<String>,
    pub(crate) dm_meta_module: Option<demantoid_ast::dm_meta::DmMetaModule>,
    pub(crate) entry_sym: Option<String>,
    pub(crate) panic_handler_sym: Option<String>,
    pub(crate) alloc_handler_sym: Option<String>,
    pub(crate) free_handler_sym: Option<String>,
    pub(crate) realloc_handler_sym: Option<String>,
    pub(crate) oom_handler_sym: Option<String>,
    pub(crate) gpu_kernels: HashMap<String, gpu_codegen::CompiledGpuKernel>,
    pub(crate) is_test: bool,
    pub(crate) factories: HashMap<String, FactoryDecl>,
    pub(crate) mocked_targets: HashSet<String>,
    pub(crate) instance_mocked_structs: HashSet<String>,
    pub(crate) mocked_traits: HashSet<String>,
    pub(crate) local_user_fns: HashSet<String>,
    pub(crate) mock_helper_counter: usize,
    pub(crate) mock_clone_fns: HashMap<String, String>,
    pub(crate) mock_drop_fns: HashMap<String, String>,
    pub(crate) shared_drop_fns: HashMap<String, String>,
    pub(crate) box_drop_fns: HashMap<String, String>,
    pub(crate) box_clone_fns: HashMap<String, String>,
    pub(crate) mock_eq_fns: HashMap<String, String>,
    pub(crate) errors: Vec<Diagnostic>,
}


impl LlvmCodegen {
    pub(crate) fn new(
        checked: &CheckedProgram,
        opts: CodegenOptions,
        analysis: ProgramAnalysis,
        stats: OptStats,
    ) -> Self {
        let mut all_items = Vec::new();
        let mut all_modules = Vec::new();
        let mut module_const_decls = HashMap::new();
        let mut const_decls = HashMap::new();
        let mut known_module_names = HashSet::new();
        fn collect_const_decls_rec(
            items: &[Item],
            mod_name: &str,
            is_imported: bool,
            module_const_decls: &mut HashMap<(String, String), (TypeExpr, Expr)>,
            const_decls: &mut HashMap<String, (TypeExpr, Expr)>,
            known_module_names: &mut HashSet<String>,
        ) {
            known_module_names.insert(mod_name.to_string());
            for item in items {
                match &item.kind {
                    ItemKind::Module(m) => {
                        collect_const_decls_rec(
                            &m.items,
                            &m.name,
                            is_imported,
                            module_const_decls,
                            const_decls,
                            known_module_names,
                        );
                    }
                    ItemKind::Const(c) => {
                        module_const_decls.insert(
                            (mod_name.to_string(), c.name.clone()),
                            (c.ty.clone(), c.value.clone()),
                        );
                        if !is_imported || c.is_pub {
                            const_decls.insert(c.name.clone(), (c.ty.clone(), c.value.clone()));
                        }
                    }
                    _ => {}
                }
            }
        }
        for (idx, p) in checked.imported_programs.iter().enumerate() {
            let mut mod_items = Vec::new();
            flatten_items(&p.items, &mut mod_items);
            all_items.extend(mod_items.iter().cloned());
            let mname = p
                .module
                .clone()
                .unwrap_or_else(|| format!("__imp_{idx}"));
            collect_const_decls_rec(
                &p.items,
                &mname,
                true,
                &mut module_const_decls,
                &mut const_decls,
                &mut known_module_names,
            );
            all_modules.push((mname, true, mod_items));
        }
        let mut main_items = Vec::new();
        flatten_items(&checked.program.items, &mut main_items);
        all_items.extend(main_items.iter().cloned());
        let main_mod = checked
            .program
            .module
            .clone()
            .unwrap_or_else(|| "__main".to_string());
        collect_const_decls_rec(
            &checked.program.items,
            &main_mod,
            false,
            &mut module_const_decls,
            &mut const_decls,
            &mut known_module_names,
        );
        all_modules.push((main_mod.clone(), false, main_items));
        let is_freestanding =
            checked.freestanding || opts.freestanding || opts.target_spec().is_bare_metal();
        let source_line_starts = opts
            .source_file
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|src| {
                let mut v = vec![0usize];
                for (idx, b) in src.bytes().enumerate() {
                    if b == b'\n' {
                        v.push(idx + 1);
                    }
                }
                v
            })
            .unwrap_or_else(|| vec![0usize]);

        Self {
            opts,
            analysis,
            stats,
            all_items,
            all_modules,
            import_aliases: checked.import_aliases.clone(),
            current_module: main_mod.clone(),
            root_module: main_mod,
            root_fn_syms: HashSet::new(),
            sym_to_module: HashMap::new(),
            consts: HashMap::new(),
            statics: HashMap::new(),
            const_decls,
            module_consts: HashMap::new(),
            module_const_decls,
            known_module_names,
            type_aliases: HashMap::new(),
            structs: HashMap::new(),
            generic_structs: HashMap::new(),
            generic_struct_repr_c: HashSet::new(),
            struct_generics_origin: HashMap::new(),
            enums: HashMap::new(),
            payload_enums: HashMap::new(),
            result_types: HashMap::new(),
            traits: HashMap::new(),
            trait_modules: HashMap::new(),
            struct_trait_impls: HashMap::new(),
            fn_metas: HashMap::new(),
            module_fn_metas: HashMap::new(),
            method_metas: HashMap::new(),
            spec_fn_names: HashSet::new(),
            block_fns: HashMap::new(),
            module_block_fns: HashMap::new(),
            block_methods: HashMap::new(),
            extern_fns: HashMap::new(),
            generic_fns: HashMap::new(),
            module_generic_fns: HashMap::new(),
            generic_impls: HashMap::new(),
            drop_impls: HashSet::new(),
            generic_drop_impls: HashSet::new(),
            monomorphized: HashSet::new(),
            pending_monos: Vec::new(),
            extra_types: Vec::new(),
            extra_decls: std::collections::BTreeSet::new(),
            extra_attr_groups: Vec::new(),
            extra_attr_map: HashMap::new(),
            nontemporal_md_id: None,
            likely_branch_md_id: None,
            tbaa_md_ids: None,
            nonneg_size_range_md_id: None,
            int_range_md_cache: HashMap::new(),
            address_taken_fn_names: HashSet::new(),
            no_direct_reg_fns: HashSet::new(),
            outlined_fns: String::new(),
            globals: String::new(),
            body_ir: String::new(),
            entry_allocas: String::new(),
            str_cache: HashMap::new(),
            loop_md_nodes: Vec::new(),
            di_cu_id: None,
            di_file_id: None,
            di_subr_ty_id: None,
            di_loc_cache: HashMap::new(),
            di_md_nodes: Vec::new(),
            source_line_starts,
            next_md_id: 1,
            str_counter: 0,
            tmp_counter: 0,
            lbl_counter: 0,
            task_counter: 0,
            par_counter: 0,
            lambda_counter: 0,
            in_fast_math: false,
            freestanding: is_freestanding,
            exported_fn_syms: HashSet::new(),
            c_abi_fn_syms: HashSet::new(),
            dm_exported_syms: HashSet::new(),
            dm_meta_module: None,
            entry_sym: None,
            panic_handler_sym: None,
            alloc_handler_sym: None,
            free_handler_sym: None,
            realloc_handler_sym: None,
            oom_handler_sym: None,
            gpu_kernels: HashMap::new(),
            is_test: checked.is_test,
            factories: checked.factories.clone(),
            mocked_targets: checked.mocked_targets.clone(),
            instance_mocked_structs: checked.instance_mocked_structs.clone(),
            mocked_traits: checked.mocked_traits.clone(),
            local_user_fns: checked.local_user_fns.clone(),
            mock_helper_counter: 0,
            mock_clone_fns: HashMap::new(),
            mock_drop_fns: HashMap::new(),
            shared_drop_fns: HashMap::new(),
            box_drop_fns: HashMap::new(),
            box_clone_fns: HashMap::new(),
            mock_eq_fns: HashMap::new(),
            errors: Vec::new(),
        }
    }

    pub(crate) fn fmf(&self) -> &'static str {
        if self.in_fast_math || self.opts.fast_math || self.opts.opt_level.is_fast_math() {
            "fast "
        } else if self.opts.opt_level.is_aggressive() {
            "contract "
        } else {
            ""
        }
    }

    pub(crate) fn alloc_loop_vectorize_md(&mut self) -> String {
        if self.opts.opt_level.llvm_numeric() < 2 || self.opts.opt_level.is_size() {
            return String::new();
        }
        let loop_id = self.next_md_id;
        let vec_id = loop_id + 1;
        self.next_md_id += 2;
        self.loop_md_nodes.push(format!(
            "!{loop_id} = distinct !{{!{loop_id}, !{vec_id}}}"
        ));
        self.loop_md_nodes.push(format!(
            "!{vec_id} = !{{!\"llvm.loop.vectorize.enable\", i1 true}}"
        ));
        format!(", !llvm.loop !{loop_id}")
    }

    pub(crate) fn fresh_tmp(&mut self) -> String {
        let id = self.tmp_counter;
        self.tmp_counter += 1;
        format!("%t{id}")
    }

    pub(crate) fn fresh_lbl(&mut self, prefix: &str) -> String {
        let id = self.lbl_counter;
        self.lbl_counter += 1;
        format!("{prefix}_{id}")
    }

    pub(crate) fn intern_cstring(&mut self, s: &str) -> (String, usize) {
        if let Some(cached) = self.str_cache.get(s) {
            return cached.clone();
        }
        // Deterministic 128-bit FNV-1a content hash so editing strings in one function
        // never renumbers string constants referenced by any other function.
        let bytes = s.as_bytes();
        let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
        let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
        for &b in bytes {
            h1 ^= b as u64;
            h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
            h2 = h2.wrapping_mul(0x0000_0100_0000_01b3);
            h2 ^= b as u64;
        }
        h1 ^= bytes.len() as u64;
        h2 ^= (bytes.len() as u64).rotate_left(17);
        self.str_counter += 1;
        let name = format!("@.str.{h1:016x}{h2:016x}");
        let mut escaped = String::new();
        for &b in bytes {
            if b.is_ascii_graphic() && b != b'"' && b != b'\\' {
                escaped.push(b as char);
            } else if b == b' ' {
                escaped.push(' ');
            } else {
                write!(escaped, "\\{:02X}", b).unwrap();
            }
        }
        escaped.push_str("\\00");
        writeln!(
            self.globals,
            "{name} = private unnamed_addr constant [{} x i8] c\"{escaped}\", align 1",
            bytes.len() + 1
        )
        .unwrap();
        let entry = (name, bytes.len());
        self.str_cache.insert(s.to_string(), entry.clone());
        entry
    }

    pub(crate) fn generate(&mut self, orig_checked: &CheckedProgram) -> Result<String, Vec<Diagnostic>> {
        self.collect_metadata();

        // Emit functions & methods per module so module-local lookups & mangling stay isolated
        let modules = self.all_modules.clone();
        for (mod_name, is_imported, mod_items) in &modules {
            self.current_module = mod_name.clone();
            for item in mod_items {
                self.emit_item_in_module(item, mod_name, *is_imported)?;
            }
        }

        // Emit synthesized trait double methods (`mock(Trait)`) in test mode
        self.emit_trait_mock_methods();

        // Emit any generic or trait-polymorphic monomorphized functions/methods requested by call sites
        while let Some((mono_name, fdecl, owner, subst, mod_ctx)) = self.pending_monos.pop() {
            self.current_module = mod_ctx;
            self.emit_fn_decl(&fdecl, owner.as_deref(), Some(&mono_name), &subst)?;
        }

        // Emit C `main(argc, argv)` wrapper if Demantoid defines `def main` (hosted executable mode only;
        // shared libraries never export a `main` symbol even if the source also defines a CLI self-test `main`).
        if self.freestanding {
            self.emit_freestanding_builtins();
            self.emit_freestanding_hooks();
        } else if !self.opts.shared {
            if let Some(main_meta) = self.fn_metas.get("main").cloned() {
            let main_dbg_sp = if self.opts.debug_info {
                Some(self.create_di_subprogram("main", "main", 1))
            } else {
                None
            };
            let main_dbg_clause = match main_dbg_sp {
                Some(sp_id) => format!(" !dbg !{sp_id}"),
                None => String::new(),
            };
            writeln!(
                self.body_ir,
                "\ndefine i32 @main(i32 %argc, ptr %argv) #0{main_dbg_clause} {{"
            )
            .unwrap();
            writeln!(self.body_ir, "entry:").unwrap();
            let main_body_start = self.body_ir.len();
            if self.body_ir.contains("@dm_rt_args_") || self.outlined_fns.contains("@dm_rt_args_") {
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_init_args(i32 %argc, ptr %argv)"
                )
                .unwrap();
            }
            match main_meta.ret {
                CgTy::Void => {
                    writeln!(self.body_ir, "  call void @{}()", main_meta.llvm_name).unwrap();
                    writeln!(self.body_ir, "  ret i32 0").unwrap();
                }
                CgTy::I64 | CgTy::U64 => {
                    writeln!(
                        self.body_ir,
                        "  %r = call i64 @{}()",
                        main_meta.llvm_name
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  %rc = trunc i64 %r to i32").unwrap();
                    writeln!(self.body_ir, "  ret i32 %rc").unwrap();
                }
                CgTy::I32 | CgTy::U32 => {
                    writeln!(
                        self.body_ir,
                        "  %r = call i32 @{}()",
                        main_meta.llvm_name
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  ret i32 %r").unwrap();
                }
                CgTy::I8 | CgTy::I16 => {
                    let lt = main_meta.ret.llvm_name(self.opts.target);
                    writeln!(
                        self.body_ir,
                        "  %r = call {lt} @{}()",
                        main_meta.llvm_name
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  %rc = sext {lt} %r to i32").unwrap();
                    writeln!(self.body_ir, "  ret i32 %rc").unwrap();
                }
                CgTy::U8 | CgTy::U16 | CgTy::I1 => {
                    let lt = main_meta.ret.llvm_name(self.opts.target);
                    writeln!(
                        self.body_ir,
                        "  %r = call {lt} @{}()",
                        main_meta.llvm_name
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  %rc = zext {lt} %r to i32").unwrap();
                    writeln!(self.body_ir, "  ret i32 %rc").unwrap();
                }
                _ => {
                    if main_meta.ret.is_aggregate() {
                        let rlt = main_meta.ret.llvm_name(self.opts.target);
                        writeln!(self.body_ir, "  %_main_ret = alloca {rlt}").unwrap();
                        writeln!(
                            self.body_ir,
                            "  call void @{}(ptr %_main_ret)",
                            main_meta.llvm_name
                        )
                        .unwrap();
                    } else {
                        let rlt = main_meta.ret.llvm_name(self.opts.target);
                        writeln!(
                            self.body_ir,
                            "  %_main_r = call {rlt} @{}()",
                            main_meta.llvm_name
                        )
                        .unwrap();
                    }
                    writeln!(self.body_ir, "  ret i32 0").unwrap();
                }
            }
            if let Some(sp_id) = main_dbg_sp {
                let loc = self.get_or_create_di_loc(sp_id, 1, 1);
                self.stamp_ir_slice_with_dbg(main_body_start, loc);
            }
            writeln!(self.body_ir, "}}").unwrap();
            self.root_fn_syms.insert("main".to_string());
            self.sym_to_module.insert("main".to_string(), self.root_module.clone());
            }
        }

        if !self.errors.is_empty() {
            return Err(self.errors.clone());
        }

        self.dm_meta_module = self.emit_dm_meta_section(orig_checked);

        let spec = self.opts.target_spec();
        let mut full = String::new();
        writeln!(full, "; Demantoid LLVM 23 IR (target: {})", spec.triple()).unwrap();
        writeln!(full, "target datalayout = \"{}\"", spec.datalayout()).unwrap();
        writeln!(full, "target triple = \"{}\"", spec.triple()).unwrap();
        writeln!(full).unwrap();

        let sz = self.opts.target.size_ty();
        writeln!(full, "%DmString = type {{ [3 x {sz}] }}").unwrap();
        writeln!(full, "%DmStr = type {{ ptr, {sz} }}").unwrap();
        writeln!(full, "%DmArray = type {{ ptr, {sz}, {sz}, {sz} }}").unwrap();
        writeln!(full, "%DmPool = type {{ ptr, {sz}, {sz}, {sz}, {sz} }}").unwrap();
        writeln!(full, "%DmHandle = type {{ i32, i32 }}").unwrap();
        writeln!(full, "%DmPoolCursor = type {{ ptr, %DmHandle }}").unwrap();
        writeln!(full).unwrap();

        // Struct type declarations
        let mut struct_names: Vec<_> = self.structs.keys().cloned().collect();
        struct_names.sort();
        for name in struct_names {
            let layout = &self.structs[&name];
            let body = if layout.llvm_fields.is_empty() {
                "i8".to_string()
            } else {
                layout.llvm_fields.join(", ")
            };
            if layout.packed {
                writeln!(full, "%struct.{name} = type <{{ {body} }}>").unwrap();
            } else {
                writeln!(full, "%struct.{name} = type {{ {body} }}").unwrap();
            }
        }
        // Payload enum type declarations
        let mut penum_names: Vec<_> = self.payload_enums.keys().cloned().collect();
        penum_names.sort();
        for name in penum_names {
            let layout = &self.payload_enums[&name];
            writeln!(
                full,
                "%enum.{name} = type {{ [{} x {}] }}",
                layout.unit_count, layout.unit_ty
            )
            .unwrap();
        }
        // Result[T, E] overlapping tagged-union type declarations
        let mut all_tys_to_scan: Vec<CgTy> = Vec::new();
        for layout in self.structs.values() {
            for (_, t) in &layout.fields {
                all_tys_to_scan.push(t.clone());
            }
        }
        for elayout in self.payload_enums.values() {
            for vl in elayout.variants.values() {
                all_tys_to_scan.extend(vl.field_tys.iter().cloned());
            }
        }
        for m in self
            .fn_metas
            .values()
            .chain(self.module_fn_metas.values())
            .chain(self.method_metas.values())
        {
            for (_, _, t) in &m.params {
                all_tys_to_scan.push(t.clone());
            }
            all_tys_to_scan.push(m.ret.clone());
        }
        for t in all_tys_to_scan {
            self.register_nested_result_types(&t);
        }
        let mut res_names: Vec<_> = self.result_types.keys().cloned().collect();
        res_names.sort();
        for key in res_names {
            let (ok, err) = &self.result_types[&key];
            let (_, _, unit_ty, unit_count, _, _) = CgTy::result_union_layout(
                ok,
                err,
                self.opts.target_spec(),
                &self.structs,
                &self.payload_enums,
            );
            writeln!(
                full,
                "%res.{key} = type {{ i8, [{unit_count} x {unit_ty}] }}"
            )
            .unwrap();
        }
        // Extra task environment types
        for td in &self.extra_types {
            writeln!(full, "{td}").unwrap();
        }
        writeln!(full).unwrap();

        // Runtime & extern_spec C FFI declarations
        let mut runtime_decls = self.write_runtime_decls(&mut full);
        self.write_testing_runtime_decls(&mut full, &mut runtime_decls);
        self.write_extern_decls(&mut full, &runtime_decls);
        for decl in &self.extra_decls {
            if let Some(sym) = decl.split('@').nth(1).and_then(|s| s.split('(').next()) {
                if runtime_decls.contains(sym) {
                    continue;
                }
            }
            writeln!(full, "{decl}").unwrap();
        }
        writeln!(full).unwrap();

        full.push_str(&self.globals);
        writeln!(full).unwrap();
        full.push_str(&self.outlined_fns);
        full.push_str(&self.body_ir);

        writeln!(full).unwrap();
        self.write_attribute_groups(&mut full);
        if !self.loop_md_nodes.is_empty() {
            writeln!(full).unwrap();
            for node in &self.loop_md_nodes {
                writeln!(full, "{node}").unwrap();
            }
        }
        if let Some(cu_id) = self.di_cu_id {
            let dwarf_ver_id = self.next_md_id;
            self.next_md_id += 1;
            let dbg_ver_id = self.next_md_id;
            self.next_md_id += 1;
            writeln!(full).unwrap();
            writeln!(full, "!llvm.dbg.cu = !{{!{cu_id}}}").unwrap();
            writeln!(full, "!llvm.module.flags = !{{!{dwarf_ver_id}, !{dbg_ver_id}}}").unwrap();
            writeln!(full, "!{dwarf_ver_id} = !{{i32 7, !\"Dwarf Version\", i32 4}}").unwrap();
            writeln!(full, "!{dbg_ver_id} = !{{i32 2, !\"Debug Info Version\", i32 3}}").unwrap();
            for node in &self.di_md_nodes {
                writeln!(full, "{node}").unwrap();
            }
        }

        Ok(full)
    }

    pub(crate) fn emit_freestanding_builtins(&mut self) {
        let sz = if matches!(
            self.opts.target,
            TargetArch::X86 | TargetArch::Arm32 | TargetArch::Wasm32
        ) {
            "i32"
        } else {
            "i64"
        };

        // Weak freestanding `memcpy`, `memset`, `memmove`, `memcmp` with `nobuiltin` (#14)
        // so LLVM satisfies implicit aggregate-copy/zero-init lowering without libc while
        // letting user kernels override any symbol via `#[export("memcpy")]`.
        let user_syms: HashSet<String> = self
            .fn_metas
            .values()
            .map(|m| m.llvm_name.clone())
            .collect();

        if !user_syms.contains("memcpy") {
            let _ = write!(
                self.body_ir,
                r#"
define weak ptr @memcpy(ptr %dst, ptr %src, {sz} %n) #14 {{
entry:
  br label %loop
loop:
  %i = phi {sz} [ 0, %entry ], [ %next, %body ]
  %cond = icmp ult {sz} %i, %n
  br i1 %cond, label %body, label %done
body:
  %sp = getelementptr inbounds i8, ptr %src, {sz} %i
  %dp = getelementptr inbounds i8, ptr %dst, {sz} %i
  %b = load i8, ptr %sp, align 1
  store i8 %b, ptr %dp, align 1
  %next = add {sz} %i, 1
  br label %loop
done:
  ret ptr %dst
}}
"#
            );
        }

        if !user_syms.contains("memset") {
            let _ = write!(
                self.body_ir,
                r#"
define weak ptr @memset(ptr %dst, i32 %val, {sz} %n) #14 {{
entry:
  %b = trunc i32 %val to i8
  br label %loop
loop:
  %i = phi {sz} [ 0, %entry ], [ %next, %body ]
  %cond = icmp ult {sz} %i, %n
  br i1 %cond, label %body, label %done
body:
  %dp = getelementptr inbounds i8, ptr %dst, {sz} %i
  store i8 %b, ptr %dp, align 1
  %next = add {sz} %i, 1
  br label %loop
done:
  ret ptr %dst
}}
"#
            );
        }

        if !user_syms.contains("memmove") {
            let _ = write!(
                self.body_ir,
                r#"
define weak ptr @memmove(ptr %dst, ptr %src, {sz} %n) #14 {{
entry:
  %d_int = ptrtoint ptr %dst to {sz}
  %s_int = ptrtoint ptr %src to {sz}
  %fwd = icmp ule {sz} %d_int, %s_int
  br i1 %fwd, label %fwd_loop, label %bwd_loop
fwd_loop:
  %fi = phi {sz} [ 0, %entry ], [ %fnext, %fwd_body ]
  %fcond = icmp ult {sz} %fi, %n
  br i1 %fcond, label %fwd_body, label %done
fwd_body:
  %fsp = getelementptr inbounds i8, ptr %src, {sz} %fi
  %fdp = getelementptr inbounds i8, ptr %dst, {sz} %fi
  %fb = load i8, ptr %fsp, align 1
  store i8 %fb, ptr %fdp, align 1
  %fnext = add {sz} %fi, 1
  br label %fwd_loop
bwd_loop:
  %bi = phi {sz} [ %n, %entry ], [ %bprev, %bwd_body ]
  %bcond = icmp ugt {sz} %bi, 0
  br i1 %bcond, label %bwd_body, label %done
bwd_body:
  %bprev = sub {sz} %bi, 1
  %bsp = getelementptr inbounds i8, ptr %src, {sz} %bprev
  %bdp = getelementptr inbounds i8, ptr %dst, {sz} %bprev
  %bb = load i8, ptr %bsp, align 1
  store i8 %bb, ptr %bdp, align 1
  br label %bwd_loop
done:
  ret ptr %dst
}}
"#
            );
        }

        if !user_syms.contains("memcmp") {
            let _ = write!(
                self.body_ir,
                r#"
define weak i32 @memcmp(ptr %a, ptr %b, {sz} %n) #14 {{
entry:
  br label %loop
loop:
  %i = phi {sz} [ 0, %entry ], [ %next, %cont ]
  %cond = icmp ult {sz} %i, %n
  br i1 %cond, label %body, label %eq
body:
  %ap = getelementptr inbounds i8, ptr %a, {sz} %i
  %bp = getelementptr inbounds i8, ptr %b, {sz} %i
  %av = load i8, ptr %ap, align 1
  %bv = load i8, ptr %bp, align 1
  %same = icmp eq i8 %av, %bv
  br i1 %same, label %cont, label %diff
cont:
  %next = add {sz} %i, 1
  br label %loop
diff:
  %az = zext i8 %av to i32
  %bz = zext i8 %bv to i32
  %res = sub i32 %az, %bz
  ret i32 %res
eq:
  ret i32 0
}}
"#
            );
        }
    }

    pub(crate) fn emit_freestanding_hooks(&mut self) {
        let sz = self.opts.target.size_ty();
        if let Some(ref panic_sym) = self.panic_handler_sym.clone() {
            // Emit a small internal C-string -> %DmStr helper + panic/OOB/contract bridges
            // so all runtime failure paths forward directly to the user's `#[panic_handler]`.
            let _ = write!(
                self.body_ir,
                r#"
define internal %DmStr @__dm_fs_cstr_to_view(ptr %s) #14 {{
entry:
  %is_null = icmp eq ptr %s, null
  br i1 %is_null, label %empty, label %loop
empty:
  ret %DmStr zeroinitializer
loop:
  %i = phi {sz} [ 0, %entry ], [ %next, %cont ]
  %p = getelementptr inbounds i8, ptr %s, {sz} %i
  %c = load i8, ptr %p, align 1
  %z = icmp eq i8 %c, 0
  br i1 %z, label %done, label %cont
cont:
  %next = add {sz} %i, 1
  br label %loop
done:
  %v0 = insertvalue %DmStr undef, ptr %s, 0
  %v1 = insertvalue %DmStr %v0, {sz} %i, 1
  ret %DmStr %v1
}}

define internal void @dm_rt_panic_at(ptr %msg, ptr %file, i32 %line) #11 {{
entry:
  %m = call %DmStr @__dm_fs_cstr_to_view(ptr %msg)
  %f = call %DmStr @__dm_fs_cstr_to_view(ptr %file)
  %ma = alloca %DmStr
  %fa = alloca %DmStr
  store %DmStr %m, ptr %ma
  store %DmStr %f, ptr %fa
  call void @{panic_sym}(ptr %ma, ptr %fa, i32 %line)
  unreachable
}}

@.dm_fs_oob_msg = private unnamed_addr constant [20 x i8] c"index out of bounds\00", align 1

define internal void @dm_rt_array_oob_abort({sz} %idx, {sz} %len) #11 {{
entry:
  %m0 = insertvalue %DmStr undef, ptr @.dm_fs_oob_msg, 0
  %m1 = insertvalue %DmStr %m0, {sz} 19, 1
  %ma = alloca %DmStr
  %fa = alloca %DmStr
  store %DmStr %m1, ptr %ma
  store %DmStr zeroinitializer, ptr %fa
  call void @{panic_sym}(ptr %ma, ptr %fa, i32 0)
  unreachable
}}

define internal void @dm_rt_oob_abort_at(i64 %idx, i64 %len, ptr %fn_name, i32 %line) #11 {{
entry:
  %m0 = insertvalue %DmStr undef, ptr @.dm_fs_oob_msg, 0
  %m1 = insertvalue %DmStr %m0, {sz} 19, 1
  %f = call %DmStr @__dm_fs_cstr_to_view(ptr %fn_name)
  %ma = alloca %DmStr
  %fa = alloca %DmStr
  store %DmStr %m1, ptr %ma
  store %DmStr %f, ptr %fa
  call void @{panic_sym}(ptr %ma, ptr %fa, i32 %line)
  unreachable
}}

define internal void @dm_contract_fail(ptr %kind, ptr %fn_name, ptr %msg) #11 {{
entry:
  %m = call %DmStr @__dm_fs_cstr_to_view(ptr %msg)
  %f = call %DmStr @__dm_fs_cstr_to_view(ptr %fn_name)
  %ma = alloca %DmStr
  %fa = alloca %DmStr
  store %DmStr %m, ptr %ma
  store %DmStr %f, ptr %fa
  call void @{panic_sym}(ptr %ma, ptr %fa, i32 0)
  unreachable
}}

define internal void @dm_rt_contract_fail_at(ptr %kind, ptr %msg, ptr %fn_name, i32 %line) #11 {{
entry:
  %m = call %DmStr @__dm_fs_cstr_to_view(ptr %msg)
  %f = call %DmStr @__dm_fs_cstr_to_view(ptr %fn_name)
  %ma = alloca %DmStr
  %fa = alloca %DmStr
  store %DmStr %m, ptr %ma
  store %DmStr %f, ptr %fa
  call void @{panic_sym}(ptr %ma, ptr %fa, i32 %line)
  unreachable
}}
"#
            );
        }

        if let (Some(alloc_sym), Some(free_sym)) = (
            self.alloc_handler_sym.clone(),
            self.free_handler_sym.clone(),
        ) {
            let sz = if matches!(
                self.opts.target,
                TargetArch::X86 | TargetArch::Arm32 | TargetArch::Wasm32
            ) {
                "i32"
            } else {
                "i64"
            };
            let oom_body = if let Some(ref oom_sym) = self.oom_handler_sym {
                format!("  call void @{oom_sym}(i64 %size, i64 %align)\n  unreachable")
            } else if let Some(ref panic_sym) = self.panic_handler_sym {
                format!(
                    "  %m0 = insertvalue %DmStr undef, ptr @.dm_fs_oom_msg, 0\n  \
                     %m1 = insertvalue %DmStr %m0, {sz} 13, 1\n  \
                     %ma = alloca %DmStr\n  \
                     %fa = alloca %DmStr\n  \
                     store %DmStr %m1, ptr %ma\n  \
                     store %DmStr zeroinitializer, ptr %fa\n  \
                     call void @{panic_sym}(ptr %ma, ptr %fa, i32 0)\n  \
                     unreachable"
                )
            } else {
                "  call void @llvm.trap()\n  unreachable".to_string()
            };

            if self.oom_handler_sym.is_none() && self.panic_handler_sym.is_some() {
                let _ = writeln!(
                    self.globals,
                    "@.dm_fs_oom_msg = private unnamed_addr constant [14 x i8] c\"out of memory\\00\", align 1"
                );
            } else if self.oom_handler_sym.is_none() && self.panic_handler_sym.is_none() {
                self.declare_intrinsic("declare void @llvm.trap()");
            }

            let _ = write!(
                self.body_ir,
                r#"
define internal ptr @dm_kernel_alloc(i64 %size, i64 %align) #0 {{
entry:
  %p = call ptr @{alloc_sym}(i64 %size, i64 %align)
  %is_null = icmp eq ptr %p, null
  br i1 %is_null, label %oom, label %ok
oom:
{oom_body}
ok:
  ret ptr %p
}}

define internal void @dm_kernel_free(ptr %p, i64 %size, i64 %align) #0 {{
entry:
  %is_null = icmp eq ptr %p, null
  br i1 %is_null, label %done, label %do_free
do_free:
  call void @{free_sym}(ptr %p, i64 %size, i64 %align)
  br label %done
done:
  ret void
}}
"#
            );

            if let Some(ref realloc_sym) = self.realloc_handler_sym {
                let _ = write!(
                    self.body_ir,
                    r#"
define internal ptr @dm_kernel_realloc(ptr %p, i64 %old_sz, i64 %new_sz, i64 %align) #0 {{
entry:
  %np = call ptr @{realloc_sym}(ptr %p, i64 %old_sz, i64 %new_sz, i64 %align)
  %is_null = icmp eq ptr %np, null
  br i1 %is_null, label %oom, label %ok
oom:
  %size = add i64 %new_sz, 0
{oom_body}
ok:
  ret ptr %np
}}
"#
                );
            } else {
                // Synthesize `alloc + memcpy + free` when user didn't define `#[realloc]`
                let copy_len = if sz == "i32" {
                    "%min_sz = trunc i64 %min64 to i32"
                } else {
                    "%min_sz = add i64 %min64, 0"
                };
                let _ = write!(
                    self.body_ir,
                    r#"
define internal ptr @dm_kernel_realloc(ptr %p, i64 %old_sz, i64 %new_sz, i64 %align) #0 {{
entry:
  %np = call ptr @dm_kernel_alloc(i64 %new_sz, i64 %align)
  %old_is_null = icmp eq ptr %p, null
  br i1 %old_is_null, label %done, label %copy
copy:
  %lt = icmp ult i64 %old_sz, %new_sz
  %min64 = select i1 %lt, i64 %old_sz, i64 %new_sz
  {copy_len}
  call ptr @memcpy(ptr %np, ptr %p, {sz} %min_sz)
  call void @dm_kernel_free(ptr %p, i64 %old_sz, i64 %align)
  br label %done
done:
  ret ptr %np
}}
"#
                );
            }
        }
    }

}
