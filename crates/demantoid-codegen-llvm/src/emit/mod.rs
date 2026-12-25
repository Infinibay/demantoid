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

pub fn emit_llvm_ir_with_stats(
    checked: &CheckedProgram,
    opts: &CodegenOptions,
) -> Result<(String, OptStats), Vec<Diagnostic>> {
    let opt_cfg = opts.to_opt_config();
    let (opt_checked, analysis, stats) = demantoid_opt::optimize_program(checked, &opt_cfg);
    let mut cg = LlvmCodegen::new(&opt_checked, opts.clone(), analysis, stats);
    let ir = cg.generate()?;
    Ok((ir, cg.stats))
}

pub fn compile_to_native_full(
    checked: &CheckedProgram,
    opts: &CodegenOptions,
    runtime_c_path: &Path,
    emit: &EmitTargets<'_>,
) -> Result<OptStats, Vec<Diagnostic>> {
    let (raw_ir, mut stats) = emit_llvm_ir_with_stats(checked, opts)?;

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

    let link_cfg = LinkConfig {
        runtime_c_path: runtime_c_path.to_path_buf(),
        c_sources: opts.c_sources.clone(),
        link_libs: opts.link_libs.clone(),
        link_dirs: opts.link_dirs.clone(),
        auto_libs,
    };

    pipeline::run_llvm_pipeline(&raw_ir, &opts.to_opt_config(), &link_cfg, emit, &mut stats)?;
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
                    || m.directives
                        .iter()
                        .any(|d| matches!(d, Directive::NoAlloc { attrs, .. } if attrs_active(attrs, cfg)));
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
    pub(crate) consts: HashMap<String, i64>,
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
    pub(crate) next_md_id: usize,
    pub(crate) str_counter: usize,
    pub(crate) tmp_counter: usize,
    pub(crate) lbl_counter: usize,
    pub(crate) task_counter: usize,
    pub(crate) par_counter: usize,
    pub(crate) lambda_counter: usize,
    pub(crate) in_fast_math: bool,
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
        Self {
            opts,
            analysis,
            stats,
            all_items,
            all_modules,
            import_aliases: checked.import_aliases.clone(),
            current_module: main_mod,
            consts: HashMap::new(),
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
            next_md_id: 1,
            str_counter: 0,
            tmp_counter: 0,
            lbl_counter: 0,
            task_counter: 0,
            par_counter: 0,
            lambda_counter: 0,
            in_fast_math: false,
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
        let id = self.str_counter;
        self.str_counter += 1;
        let name = format!("@.str.{id}");
        let bytes = s.as_bytes();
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

    pub(crate) fn generate(&mut self) -> Result<String, Vec<Diagnostic>> {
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

        // Emit C `main(argc, argv)` wrapper if Demantoid defines `def main`
        if let Some(main_meta) = self.fn_metas.get("main").cloned() {
            writeln!(
                self.body_ir,
                "\ndefine i32 @main(i32 %argc, ptr %argv) #0 {{"
            )
            .unwrap();
            writeln!(self.body_ir, "entry:").unwrap();
            writeln!(
                self.body_ir,
                "  call void @dm_rt_init_args(i32 %argc, ptr %argv)"
            )
            .unwrap();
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
            writeln!(self.body_ir, "}}").unwrap();
        }

        if !self.errors.is_empty() {
            return Err(self.errors.clone());
        }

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
            writeln!(full, "%struct.{name} = type {{ {body} }}").unwrap();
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
                self.opts.target,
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

        Ok(full)
    }

}
