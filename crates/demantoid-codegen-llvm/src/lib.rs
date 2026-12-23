use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use demantoid_ast::*;
use demantoid_opt::{
    is_safe_assume_expr, rewrite_self_to_ident, split_conjunctions, AssumeBaseTy,
    CalleeEnsuresFact, FnOptInfo, InlineHint, IntRangeBound, ParallelLoopInfo, ProgramAnalysis,
    Purity, ReductionOp,
};
use demantoid_typeck::CheckedProgram;

pub mod pipeline;
pub use demantoid_opt::{
    LtoMode, OptConfig, OptLevel, OptStats, TargetAbi, TargetArch, TargetOs, TargetSpec,
};
pub use pipeline::{resolve_rust_runtime_lib, EmitTargets, LinkConfig};

#[derive(Debug, Clone)]
pub struct CodegenOptions {
    pub target: TargetArch,
    pub target_os: TargetOs,
    pub target_abi: TargetAbi,
    pub runtime_contracts: bool,
    pub opt_level: OptLevel,
    pub cpu: Option<String>,
    pub features: Vec<String>,
    pub lto: LtoMode,
    pub fast_math: bool,
    pub auto_parallel: bool,
    pub parallel_threshold: i64,
    pub emit_opt_report: bool,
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
            opt_level: cfg.level,
            cpu: cfg.cpu,
            features: cfg.features,
            lto: cfg.lto,
            fast_math: cfg.fast_math,
            auto_parallel: cfg.auto_parallel,
            parallel_threshold: cfg.parallel_threshold,
            emit_opt_report: cfg.emit_opt_report,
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
        }
    }
}

impl Default for CodegenOptions {
    fn default() -> Self {
        Self::for_target(OptLevel::O2, TargetSpec::host())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CgTy {
    Void,
    I1,
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    Char,
    F32,
    F64,
    RawPtr,
    DmString,
    DmStr,
    DmStringBuf,
    DmBytes,
    DmRegion,
    DmArray(Box<CgTy>),
    DmPool(Box<CgTy>),
    DmHandle(Box<CgTy>),
    FixedArray(Box<CgTy>, usize),
    Struct(String),
    Enum(String),
    PayloadEnum(String),
    Option(Box<CgTy>),
    Result(Box<CgTy>, Box<CgTy>),
    Tuple(Vec<CgTy>),
    Fn {
        params: Vec<CgTy>,
        ret: Box<CgTy>,
    },
    TaskScope,
    TaskHandle(Box<CgTy>),
}

impl CgTy {
    fn is_aggregate(&self) -> bool {
        matches!(
            self,
            CgTy::DmString
                | CgTy::DmStr
                | CgTy::DmStringBuf
                | CgTy::DmBytes
                | CgTy::DmArray(_)
                | CgTy::DmPool(_)
                | CgTy::DmHandle(_)
                | CgTy::FixedArray(_, _)
                | CgTy::Struct(_)
                | CgTy::PayloadEnum(_)
                | CgTy::Option(_)
                | CgTy::Result(_, _)
                | CgTy::Tuple(_)
                | CgTy::TaskHandle(_)
        )
    }

    fn is_unsigned(&self) -> bool {
        matches!(self, CgTy::U8 | CgTy::U16 | CgTy::U32 | CgTy::U64 | CgTy::Char)
    }

    fn is_float(&self) -> bool {
        matches!(self, CgTy::F32 | CgTy::F64)
    }

    fn is_int(&self) -> bool {
        matches!(
            self,
            CgTy::I1
                | CgTy::I8
                | CgTy::I16
                | CgTy::I32
                | CgTy::I64
                | CgTy::U8
                | CgTy::U16
                | CgTy::U32
                | CgTy::U64
                | CgTy::Char
                | CgTy::Enum(_)
        )
    }

    fn int_bits(&self) -> u32 {
        match self {
            CgTy::I1 => 1,
            CgTy::I8 | CgTy::U8 => 8,
            CgTy::I16 | CgTy::U16 => 16,
            CgTy::I32 | CgTy::U32 | CgTy::Char | CgTy::Enum(_) => 32,
            CgTy::I64 | CgTy::U64 => 64,
            _ => 64,
        }
    }

    fn llvm_slot_name(&self, arch: TargetArch) -> String {
        if matches!(self, CgTy::Void) {
            "i8".to_string()
        } else {
            self.llvm_name(arch)
        }
    }

    fn llvm_name(&self, arch: TargetArch) -> String {
        match self {
            CgTy::Void => "void".to_string(),
            CgTy::I1 => "i1".to_string(),
            CgTy::I8 | CgTy::U8 => "i8".to_string(),
            CgTy::I16 | CgTy::U16 => "i16".to_string(),
            CgTy::I32 | CgTy::U32 | CgTy::Char | CgTy::Enum(_) => "i32".to_string(),
            CgTy::I64 | CgTy::U64 => "i64".to_string(),
            CgTy::F32 => "float".to_string(),
            CgTy::F64 => "double".to_string(),
            CgTy::RawPtr | CgTy::TaskScope | CgTy::Fn { .. } => "ptr".to_string(),
            CgTy::DmString => "%DmString".to_string(),
            CgTy::DmStr | CgTy::DmBytes => "%DmStr".to_string(),
            CgTy::DmStringBuf => "%DmStringBuf".to_string(),
            CgTy::DmRegion => "ptr".to_string(),
            CgTy::DmArray(_) => "%DmArray".to_string(),
            CgTy::DmPool(_) => "%DmPool".to_string(),
            CgTy::DmHandle(_) => "%DmHandle".to_string(),
            CgTy::FixedArray(elem, n) => format!("[{n} x {}]", elem.llvm_slot_name(arch)),
            CgTy::Struct(name) => format!("%struct.{name}"),
            CgTy::PayloadEnum(name) => format!("%enum.{name}"),
            CgTy::Option(inner) => format!("{{ i8, {} }}", inner.llvm_slot_name(arch)),
            CgTy::Result(ok, err) => format!(
                "{{ i8, {}, {} }}",
                ok.llvm_slot_name(arch),
                err.llvm_slot_name(arch)
            ),
            CgTy::Tuple(elems) => {
                if elems.is_empty() {
                    "{ i8 }".to_string()
                } else {
                    let parts: Vec<_> = elems.iter().map(|e| e.llvm_slot_name(arch)).collect();
                    format!("{{ {} }}", parts.join(", "))
                }
            }
            CgTy::TaskHandle(_) => "{ ptr, ptr }".to_string(),
        }
    }

    fn align_of(
        &self,
        arch: TargetArch,
        structs: &HashMap<String, StructLayout>,
        payload_enums: &HashMap<String, EnumLayout>,
    ) -> usize {
        let p = arch.ptr_bytes();
        match self {
            CgTy::Void => 1,
            CgTy::I1 | CgTy::I8 | CgTy::U8 => 1,
            CgTy::I16 | CgTy::U16 => 2,
            CgTy::I32 | CgTy::U32 | CgTy::Char | CgTy::F32 | CgTy::Enum(_) => 4,
            CgTy::I64 | CgTy::U64 | CgTy::F64 => {
                if arch == TargetArch::X86 {
                    4
                } else {
                    8
                }
            }
            CgTy::RawPtr
            | CgTy::Fn { .. }
            | CgTy::DmRegion
            | CgTy::DmString
            | CgTy::DmStr
            | CgTy::DmBytes
            | CgTy::DmStringBuf
            | CgTy::DmArray(_)
            | CgTy::DmPool(_)
            | CgTy::TaskScope
            | CgTy::TaskHandle(_) => p,
            CgTy::DmHandle(_) => 4,
            CgTy::FixedArray(elem, _) => elem.align_of(arch, structs, payload_enums),
            CgTy::Struct(name) => structs.get(name).map(|s| s.align).unwrap_or(1),
            CgTy::PayloadEnum(name) => payload_enums.get(name).map(|e| e.total_align).unwrap_or(4),
            CgTy::Option(inner) => inner.align_of(arch, structs, payload_enums).max(1),
            CgTy::Result(ok, err) => ok
                .align_of(arch, structs, payload_enums)
                .max(err.align_of(arch, structs, payload_enums))
                .max(1),
            CgTy::Tuple(elems) => elems
                .iter()
                .map(|e| e.align_of(arch, structs, payload_enums))
                .max()
                .unwrap_or(1),
        }
    }

    fn slot_size(
        &self,
        arch: TargetArch,
        structs: &HashMap<String, StructLayout>,
        payload_enums: &HashMap<String, EnumLayout>,
    ) -> usize {
        if matches!(self, CgTy::Void) {
            1
        } else {
            self.byte_size(arch, structs, payload_enums)
        }
    }

    fn byte_size(
        &self,
        arch: TargetArch,
        structs: &HashMap<String, StructLayout>,
        payload_enums: &HashMap<String, EnumLayout>,
    ) -> usize {
        let p = arch.ptr_bytes();
        match self {
            CgTy::Void => 0,
            CgTy::I1 | CgTy::I8 | CgTy::U8 => 1,
            CgTy::I16 | CgTy::U16 => 2,
            CgTy::I32 | CgTy::U32 | CgTy::Char | CgTy::F32 | CgTy::Enum(_) => 4,
            CgTy::I64 | CgTy::U64 | CgTy::F64 => 8,
            CgTy::RawPtr | CgTy::Fn { .. } | CgTy::DmRegion | CgTy::TaskScope => p,
            CgTy::TaskHandle(_) => p * 2,
            CgTy::DmString => p * 3,
            CgTy::DmStr | CgTy::DmBytes => p * 2,
            CgTy::DmStringBuf => p * 3,
            CgTy::DmArray(_) => p * 4,
            CgTy::DmPool(_) => p * 5,
            CgTy::DmHandle(_) => 8,
            CgTy::FixedArray(elem, n) => elem.slot_size(arch, structs, payload_enums) * n,
            CgTy::Struct(name) => structs.get(name).map(|s| s.size).unwrap_or(8),
            CgTy::PayloadEnum(name) => payload_enums.get(name).map(|e| e.total_size).unwrap_or(8),
            CgTy::Option(inner) => {
                let s = inner.slot_size(arch, structs, payload_enums);
                let a = inner.align_of(arch, structs, payload_enums).max(1);
                let off = (1 + a - 1) & !(a - 1);
                ((off + s) + a - 1) & !(a - 1)
            }
            CgTy::Result(ok, err) => {
                let ok_s = ok.slot_size(arch, structs, payload_enums);
                let ok_a = ok.align_of(arch, structs, payload_enums).max(1);
                let err_s = err.slot_size(arch, structs, payload_enums);
                let err_a = err.align_of(arch, structs, payload_enums).max(1);
                let max_a = ok_a.max(err_a).max(1);
                let off1 = (1 + ok_a - 1) & !(ok_a - 1);
                let off2 = (off1 + ok_s + err_a - 1) & !(err_a - 1);
                ((off2 + err_s) + max_a - 1) & !(max_a - 1)
            }
            CgTy::Tuple(elems) => {
                let mut offset = 0usize;
                let mut max_align = 1usize;
                for e in elems {
                    let a = e.align_of(arch, structs, payload_enums).max(1);
                    let s = e.slot_size(arch, structs, payload_enums);
                    offset = (offset + a - 1) & !(a - 1);
                    offset += s;
                    max_align = max_align.max(a);
                }
                if offset == 0 {
                    1
                } else {
                    (offset + max_align - 1) & !(max_align - 1)
                }
            }
        }
    }

    fn mangle(&self) -> String {
        match self {
            CgTy::Void => "void".to_string(),
            CgTy::I1 => "i1".to_string(),
            CgTy::I8 => "i8".to_string(),
            CgTy::I16 => "i16".to_string(),
            CgTy::I32 => "i32".to_string(),
            CgTy::I64 => "i64".to_string(),
            CgTy::U8 => "u8".to_string(),
            CgTy::U16 => "u16".to_string(),
            CgTy::U32 => "u32".to_string(),
            CgTy::U64 => "u64".to_string(),
            CgTy::Char => "char".to_string(),
            CgTy::F32 => "f32".to_string(),
            CgTy::F64 => "f64".to_string(),
            CgTy::RawPtr => "ptr".to_string(),
            CgTy::DmString => "DmString".to_string(),
            CgTy::DmStr => "DmStr".to_string(),
            CgTy::DmStringBuf => "DmStringBuf".to_string(),
            CgTy::DmBytes => "DmBytes".to_string(),
            CgTy::DmRegion => "DmRegion".to_string(),
            CgTy::DmArray(t) => format!("Arr_{}", t.mangle()),
            CgTy::DmPool(t) => format!("Pool_{}", t.mangle()),
            CgTy::DmHandle(t) => format!("Handle_{}", t.mangle()),
            CgTy::FixedArray(t, n) => format!("FA{n}_{}", t.mangle()),
            CgTy::Struct(s) => s.clone(),
            CgTy::Enum(e) | CgTy::PayloadEnum(e) => e.clone(),
            CgTy::Option(t) => format!("Opt_{}", t.mangle()),
            CgTy::Result(ok, err) => format!("Res_{}_{}", ok.mangle(), err.mangle()),
            CgTy::Tuple(ts) => {
                let parts: Vec<_> = ts.iter().map(|t| t.mangle()).collect();
                format!("Tup_{}", parts.join("_"))
            }
            CgTy::Fn { params, ret } => {
                let parts: Vec<_> = params.iter().map(|t| t.mangle()).collect();
                format!("Fn_{}_R_{}", parts.join("_"), ret.mangle())
            }
            CgTy::TaskScope => "TaskScope".to_string(),
            CgTy::TaskHandle(t) => format!("Task_{}", t.mangle()),
        }
    }
}

#[derive(Debug, Clone)]
struct StructLayout {
    fields: Vec<(String, CgTy)>,
    size: usize,
    align: usize,
    repr_c: bool,
}

#[derive(Debug, Clone)]
struct EnumLayout {
    variants: HashMap<String, (i32, Vec<CgTy>)>,
    payload_bytes: usize,
    total_size: usize,
    total_align: usize,
}

#[derive(Debug, Clone)]
struct ExternFnMeta {
    lib_name: String,
    method_name: String,
    c_name: String,
    params: Vec<(ParamMode, String, CgTy)>,
    ret: CgTy,
}

#[derive(Debug, Clone)]
struct FnMeta {
    llvm_name: String,
    analysis_key: String,
    params: Vec<(ParamMode, String, CgTy)>,
    param_defaults: Vec<Option<Expr>>,
    ret: CgTy,
    is_method_of: Option<String>,
}

#[derive(Debug, Clone)]
struct Val {
    /// For scalars: SSA value (e.g. `%t3`, `42`). For aggregates: `ptr` to stack storage!
    reg: String,
    ty: CgTy,
}

#[derive(Debug, Clone)]
struct LocalSlot {
    ptr: String,
    ty: CgTy,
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

    let cfg_ctx = opts.target_spec().cfg_context(checked.no_alloc);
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

fn collect_extern_link_libs(items: &[Item], cfg: &CfgContext, out: &mut Vec<String>) {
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

fn flatten_items(items: &[Item], out: &mut Vec<Item>) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => flatten_items(&m.items, out),
            _ => out.push(item.clone()),
        }
    }
}

struct LlvmCodegen {
    opts: CodegenOptions,
    analysis: ProgramAnalysis,
    stats: OptStats,
    all_items: Vec<Item>,
    all_modules: Vec<(String, bool, Vec<Item>)>, // (mod_name, is_imported, items)
    import_aliases: HashMap<String, String>,     // alias -> mod_name
    current_module: String,
    consts: HashMap<String, i64>,
    const_decls: HashMap<String, (TypeExpr, Expr)>,
    module_consts: HashMap<(String, String), i64>,
    module_const_decls: HashMap<(String, String), (TypeExpr, Expr)>,
    known_module_names: HashSet<String>,
    type_aliases: HashMap<String, CgTy>,
    structs: HashMap<String, StructLayout>,
    generic_structs: HashMap<String, StructDecl>,
    struct_generics_origin: HashMap<String, (String, HashMap<String, CgTy>)>,
    enums: HashMap<String, HashMap<String, i32>>,
    payload_enums: HashMap<String, EnumLayout>,
    traits: HashMap<String, TraitDecl>,
    trait_modules: HashMap<String, String>,
    struct_trait_impls: HashMap<String, Vec<(String, TypeExpr, String)>>,
    fn_metas: HashMap<String, FnMeta>,
    module_fn_metas: HashMap<(String, String), FnMeta>,
    method_metas: HashMap<(String, String), FnMeta>,
    block_fns: HashMap<String, (String, FnDecl)>,
    module_block_fns: HashMap<(String, String), FnDecl>,
    block_methods: HashMap<(String, String), (String, FnDecl)>,
    extern_fns: HashMap<(String, String), ExternFnMeta>,
    generic_fns: HashMap<String, (String, FnDecl)>,
    module_generic_fns: HashMap<(String, String), FnDecl>,
    generic_impls: HashMap<String, Vec<(String, ImplDecl)>>,
    drop_impls: HashSet<String>,
    generic_drop_impls: HashSet<String>,
    monomorphized: HashSet<String>,
    pending_monos: Vec<(String, FnDecl, Option<String>, HashMap<String, CgTy>, String)>,
    extra_types: Vec<String>,
    outlined_fns: String,
    globals: String,
    body_ir: String,
    entry_allocas: String,
    str_cache: HashMap<String, (String, usize)>,
    loop_md_nodes: Vec<String>,
    next_md_id: usize,
    str_counter: usize,
    tmp_counter: usize,
    lbl_counter: usize,
    task_counter: usize,
    par_counter: usize,
    lambda_counter: usize,
    errors: Vec<Diagnostic>,
}

impl LlvmCodegen {
    fn new(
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
            struct_generics_origin: HashMap::new(),
            enums: HashMap::new(),
            payload_enums: HashMap::new(),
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
            errors: Vec::new(),
        }
    }

    fn fmf(&self) -> &'static str {
        if self.opts.fast_math || self.opts.opt_level.is_fast_math() {
            "fast "
        } else if self.opts.opt_level.is_aggressive() {
            "contract "
        } else {
            ""
        }
    }

    fn alloc_loop_vectorize_md(&mut self) -> String {
        if self.opts.opt_level.llvm_numeric() < 2 || self.opts.opt_level.is_size() {
            return String::new();
        }
        let loop_id = self.next_md_id;
        let vec_id = loop_id + 1;
        let interleave_id = loop_id + 2;
        let interleave = self.opts.target.interleave_count_hint(self.opts.opt_level);
        self.next_md_id += 3;
        self.loop_md_nodes.push(format!(
            "!{loop_id} = distinct !{{!{loop_id}, !{vec_id}, !{interleave_id}}}"
        ));
        self.loop_md_nodes.push(format!(
            "!{vec_id} = !{{!\"llvm.loop.vectorize.enable\", i1 true}}"
        ));
        self.loop_md_nodes.push(format!(
            "!{interleave_id} = !{{!\"llvm.loop.interleave.count\", i32 {interleave}}}"
        ));
        format!(", !llvm.loop !{loop_id}")
    }

    fn fresh_tmp(&mut self) -> String {
        let id = self.tmp_counter;
        self.tmp_counter += 1;
        format!("%t{id}")
    }

    fn fresh_lbl(&mut self, prefix: &str) -> String {
        let id = self.lbl_counter;
        self.lbl_counter += 1;
        format!("{prefix}_{id}")
    }

    fn intern_cstring(&mut self, s: &str) -> (String, usize) {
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

    fn generate(&mut self) -> Result<String, Vec<Diagnostic>> {
        self.collect_metadata();

        // Emit functions & methods per module so module-local lookups & mangling stay isolated
        let modules = self.all_modules.clone();
        for (mod_name, is_imported, mod_items) in &modules {
            self.current_module = mod_name.clone();
            for item in mod_items {
                self.emit_item_in_module(item, mod_name, *is_imported)?;
            }
        }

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
        writeln!(full, "%DmStringBuf = type {{ ptr, {sz}, {sz} }}").unwrap();
        writeln!(full, "%DmArray = type {{ ptr, {sz}, {sz}, {sz} }}").unwrap();
        writeln!(full, "%DmPool = type {{ ptr, {sz}, {sz}, {sz}, {sz} }}").unwrap();
        writeln!(full, "%DmHandle = type {{ i32, i32 }}").unwrap();
        writeln!(full).unwrap();

        // Struct type declarations
        let mut struct_names: Vec<_> = self.structs.keys().cloned().collect();
        struct_names.sort();
        for name in struct_names {
            let layout = &self.structs[&name];
            let fields_str: Vec<_> = layout
                .fields
                .iter()
                .map(|(_, t)| t.llvm_slot_name(self.opts.target))
                .collect();
            let body = if fields_str.is_empty() {
                "i8".to_string()
            } else {
                fields_str.join(", ")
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
                "%enum.{name} = type {{ i32, [{} x i8] }}",
                layout.payload_bytes
            )
            .unwrap();
        }
        // Extra task environment types
        for td in &self.extra_types {
            writeln!(full, "{td}").unwrap();
        }
        writeln!(full).unwrap();

        // Runtime & extern_spec C FFI declarations
        let runtime_decls = self.write_runtime_decls(&mut full);
        self.write_extern_decls(&mut full, &runtime_decls);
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

    fn write_attribute_groups(&self, out: &mut String) {
        let mut attr0 = vec!["nounwind"];
        if self.opts.opt_level.is_minsize() {
            attr0.push("minsize");
            attr0.push("optsize");
        } else if self.opts.opt_level.is_size() {
            attr0.push("optsize");
        }
        if self.opts.opt_level.llvm_numeric() >= 2 {
            attr0.push("\"no-trapping-math\"=\"true\"");
        }
        writeln!(out, "attributes #0 = {{ {} }}", attr0.join(" ")).unwrap();
        writeln!(
            out,
            "attributes #1 = {{ nounwind nofree nosync willreturn memory(none) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #2 = {{ nounwind nofree nosync willreturn memory(argmem: read) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #3 = {{ nounwind nofree nosync willreturn memory(argmem: write) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #4 = {{ nounwind nofree nosync willreturn memory(argmem: readwrite) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #5 = {{ nounwind nofree nosync willreturn memory(read) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #6 = {{ nounwind nofree nosync willreturn memory(read, argmem: readwrite) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #7 = {{ nounwind nofree nosync willreturn memory(readwrite) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #8 = {{ nounwind nofree willreturn memory(readwrite) }}"
        )
        .unwrap();
        writeln!(out, "attributes #9 = {{ nounwind willreturn }}").unwrap();
        writeln!(out, "attributes #10 = {{ nounwind nofree }}").unwrap();
        writeln!(out, "attributes #11 = {{ cold noreturn nounwind }}").unwrap();
    }

    fn write_runtime_decls(&self, out: &mut String) -> HashSet<String> {
        let sz = self.opts.target.size_ty();
        let decls = format!(
            r#"declare void @dm_rt_string_from_static(ptr, ptr, {sz}) #4
declare void @dm_rt_string_from_bytes(ptr, ptr, {sz}) #10
declare void @dm_rt_string_as_str(ptr, ptr) #4
declare void @dm_rt_string_clone(ptr, ptr) #10
declare void @dm_rt_string_drop(ptr) #9
declare {sz} @dm_rt_str_len(ptr) #2
declare i1 @dm_rt_str_is_empty(ptr) #2
declare i1 @dm_rt_str_is_blank(ptr) #5
declare i1 @dm_rt_str_eq(ptr, ptr) #5
declare void @dm_rt_str_trim(ptr, ptr) #6
declare i1 @dm_rt_str_starts_with(ptr, ptr) #5
declare i1 @dm_rt_str_ends_with(ptr, ptr) #5
declare i1 @dm_rt_str_contains(ptr, ptr) #5
declare i64 @dm_rt_str_index_of_char(ptr, i32) #5
declare i64 @dm_rt_str_index_of_str(ptr, ptr) #5
declare void @dm_rt_str_strip_prefix(ptr, ptr, ptr) #6
declare void @dm_rt_str_strip_suffix(ptr, ptr, ptr) #6
declare void @dm_rt_str_slice(ptr, ptr, {sz}, {sz}) #4
declare void @dm_rt_str_take_chars(ptr, ptr, {sz}) #6
declare i8 @dm_rt_str_byte_at(ptr, {sz}) #10
declare void @dm_rt_str_to_string(ptr, ptr) #10
declare void @dm_rt_str_upcase(ptr, ptr) #10
declare void @dm_rt_str_downcase(ptr, ptr) #10
declare i64 @dm_rt_str_parse_i64(ptr) #5
declare void @dm_rt_str_concat(ptr, ptr, ptr) #10
declare void @dm_rt_strbuf_new(ptr) #3
declare void @dm_rt_strbuf_with_capacity(ptr, {sz}) #10
declare void @dm_rt_strbuf_push_str(ptr, ptr) #0
declare void @dm_strbuf_push_i64(ptr, i64) #0
declare void @dm_strbuf_push_u64(ptr, i64) #0
declare void @dm_strbuf_push_f64(ptr, double) #0
declare void @dm_strbuf_push_bool(ptr, i32) #0
declare void @dm_strbuf_push_char(ptr, i32) #0
declare void @dm_rt_strbuf_push_byte(ptr, i8) #0
declare void @dm_rt_strbuf_as_str(ptr, ptr) #4
declare void @dm_rt_strbuf_freeze(ptr, ptr) #9
declare void @dm_strbuf_clear(ptr) #4
declare void @dm_strbuf_drop(ptr) #9
declare void @dm_rt_array_new(ptr, {sz}) #3
declare void @dm_rt_array_with_capacity(ptr, {sz}, {sz}) #10
declare void @dm_array_push(ptr, ptr) #0
declare i1 @dm_array_pop(ptr, ptr) #7
declare ptr @dm_array_get_ptr(ptr, {sz}) #10
declare {sz} @dm_array_len(ptr) #2
declare void @dm_array_reverse(ptr) #7
declare void @dm_array_free(ptr) #9
declare ptr @dm_rt_array_data_ptr(ptr) #2
declare void @dm_rt_array_resize_u8(ptr, {sz}) #0
declare void @dm_rt_bytes_to_array(ptr, ptr) #10
declare void @dm_rt_pool_new(ptr, {sz}) #3
declare void @dm_rt_pool_insert(ptr, ptr, ptr) #0
declare i1 @dm_rt_pool_contains(ptr, ptr) #5
declare ptr @dm_rt_pool_get_ptr(ptr, ptr) #10
declare i1 @dm_rt_pool_remove(ptr, ptr) #7
declare {sz} @dm_pool_len(ptr) #2
declare void @dm_pool_free(ptr) #9
declare ptr @dm_region_new({sz}) #10
declare ptr @dm_region_alloc(ptr, {sz}, {sz}) #10
declare void @dm_rt_region_alloc_string(ptr, ptr, ptr) #10
declare {sz} @dm_region_used(ptr) #2
declare void @dm_region_free(ptr) #9
declare void @dm_rt_puts_str(ptr) #8
declare void @dm_rt_print_str(ptr) #8
declare void @dm_rt_eputs_str(ptr) #8
declare void @dm_rt_eprint_str(ptr) #10
declare void @dm_puts_i64(i64) #8
declare void @dm_puts_u64(i64) #8
declare void @dm_puts_f64(double) #8
declare void @dm_puts_bool(i32) #8
declare void @dm_rt_file_read(ptr, ptr) #0
declare i32 @dm_rt_file_write(ptr, ptr) #0
declare i32 @dm_rt_file_exists(ptr) #0
declare i32 @dm_rt_file_append(ptr, ptr) #0
declare i32 @dm_rt_file_remove(ptr) #0
declare i64 @dm_rt_file_size(ptr) #0
declare double @dm_f64_sqrt(double) #1
declare double @dm_f64_cbrt(double) #1
declare double @dm_f64_sin(double) #1
declare double @dm_f64_cos(double) #1
declare double @dm_f64_tan(double) #1
declare double @dm_f64_atan2(double, double) #1
declare double @dm_f64_exp(double) #1
declare double @dm_f64_ln(double) #1
declare double @dm_f64_log2(double) #1
declare double @dm_f64_log10(double) #1
declare double @dm_f64_pow(double, double) #1
declare double @dm_f64_floor(double) #1
declare double @dm_f64_ceil(double) #1
declare double @dm_f64_round(double) #1
declare double @dm_f64_abs(double) #1
declare double @dm_f64_fmod(double, double) #1
declare i1 @dm_f64_is_nan(double) #1
declare i1 @dm_f64_is_finite(double) #1
declare double @dm_rt_str_parse_f64(ptr) #7
declare void @dm_rt_f64_format(ptr, double, i32) #10
declare i64 @dm_u64_popcount(i64) #1
declare i64 @dm_u64_clz(i64) #1
declare i64 @dm_u64_ctz(i64) #1
declare i64 @dm_u64_bswap(i64) #1
declare i32 @dm_u32_bswap(i32) #1
declare i64 @dm_rt_time_now_ms() #8
declare i64 @dm_rt_time_monotonic_ns() #8
declare void @dm_rt_sleep_ns(i64) #0
declare void @dm_rt_init_args(i32, ptr) #7
declare i64 @dm_rt_args_count() #5
declare void @dm_rt_args_get(ptr, i64) #6
declare void @dm_rt_env_get(ptr, ptr) #0
declare i1 @dm_rt_env_has(ptr) #0
declare i1 @dm_rt_str_eq_ci(ptr, ptr) #5
declare i64 @dm_rt_str_rindex_of_char(ptr, i32) #5
declare i64 @dm_rt_str_rindex_of_str(ptr, ptr) #5
declare {sz} @dm_strbuf_len(ptr) #2
declare void @dm_array_clear(ptr) #4
declare ptr @dm_string_as_cstr(ptr) #5
declare ptr @dm_rt_str_to_cstr(ptr, ptr) #10
declare ptr @dm_rt_str_as_ptr(ptr) #2
declare void @dm_rt_ffi_from_cstr(ptr, ptr) #10
declare void @dm_rt_ffi_bytes_from_ptr(ptr, ptr, {sz}) #3
declare void @dm_rt_ffi_string_from_ptr(ptr, ptr, {sz}) #10
declare {sz} @dm_rt_ffi_cstr_len(ptr) #5
declare ptr @dm_rt_ffi_alloc({sz}) #10
declare void @dm_rt_ffi_free(ptr) #9
declare ptr @dm_task_spawn(ptr, ptr) #0
declare void @dm_task_join(ptr) #0
declare i64 @dm_par_num_threads() #5
declare void @dm_par_for(i64, i64, i64, ptr, ptr) #0
declare i64 @dm_par_reduce_i64(i64, i64, i64, i64, ptr, ptr, ptr) #0
declare double @dm_par_reduce_f64(i64, i64, i64, double, ptr, ptr, ptr) #0
declare i64 @dm_combine_add_i64(i64, i64) #1
declare i64 @dm_combine_mul_i64(i64, i64) #1
declare double @dm_combine_add_f64(double, double) #1
declare double @dm_combine_mul_f64(double, double) #1
declare void @dm_contract_fail(ptr, ptr, ptr) #11
declare void @llvm.memcpy.p0.p0.{sz}(ptr, ptr, {sz}, i1)
declare void @llvm.memset.p0.{sz}(ptr, i8, {sz}, i1)
declare i64 @llvm.ctpop.i64(i64)
declare i64 @llvm.ctlz.i64(i64, i1 immarg)
declare i64 @llvm.cttz.i64(i64, i1 immarg)
declare i64 @llvm.bswap.i64(i64)
declare i32 @llvm.bswap.i32(i32)
declare double @llvm.sqrt.f64(double)
declare double @llvm.fabs.f64(double)
declare double @llvm.floor.f64(double)
declare double @llvm.ceil.f64(double)
declare double @llvm.round.f64(double)
declare <4 x double> @llvm.fma.v4f64(<4 x double>, <4 x double>, <4 x double>)
declare <4 x float> @llvm.fma.v4f32(<4 x float>, <4 x float>, <4 x float>)
declare double @llvm.vector.reduce.fadd.v4f64(double, <4 x double>)
declare float @llvm.vector.reduce.fadd.v4f32(float, <4 x float>)
declare i32 @llvm.vector.reduce.add.v4i32(<4 x i32>)
declare <4 x double> @llvm.minnum.v4f64(<4 x double>, <4 x double>)
declare <4 x double> @llvm.maxnum.v4f64(<4 x double>, <4 x double>)
declare <16 x i8> @llvm.umin.v16i8(<16 x i8>, <16 x i8>)
declare <16 x i8> @llvm.umax.v16i8(<16 x i8>, <16 x i8>)
declare void @llvm.assume(i1)"#
        );
        let mut declared = HashSet::new();
        for line in decls.lines() {
            if let Some(at_pos) = line.find('@') {
                let rest = &line[at_pos + 1..];
                if let Some(paren_pos) = rest.find('(') {
                    declared.insert(rest[..paren_pos].to_string());
                }
            }
        }
        out.push_str(&decls);
        writeln!(out).unwrap();
        declared
    }

    fn write_extern_decls(&mut self, out: &mut String, already_declared: &HashSet<String>) {
        let mut keys: Vec<_> = self.extern_fns.keys().cloned().collect();
        keys.sort();
        let mut emitted: HashSet<String> = HashSet::new();
        let allow_verified_ranges =
            !self.opts.runtime_contracts && self.opts.opt_level.llvm_numeric() >= 2;
        for key in keys {
            let emeta = self.extern_fns[&key].clone();
            if already_declared.contains(emeta.c_name.as_str())
                || !emitted.insert(emeta.c_name.clone())
            {
                continue;
            }
            let use_sret = matches!(emeta.ret, CgTy::Struct(_))
                && emeta
                    .ret
                    .byte_size(self.opts.target, &self.structs, &self.payload_enums)
                    > 16;
            let mut param_tys: Vec<String> = Vec::new();
            if use_sret {
                param_tys.push(format!(
                    "ptr sret({})",
                    emeta.ret.llvm_name(self.opts.target)
                ));
            }
            for (mode, _, pty) in &emeta.params {
                if *mode == ParamMode::Mut || pty.is_aggregate() || matches!(pty, CgTy::RawPtr) {
                    param_tys.push("ptr".to_string());
                } else {
                    param_tys.push(pty.llvm_name(self.opts.target));
                }
            }
            let ret_ll = if use_sret || matches!(emeta.ret, CgTy::Void) {
                "void".to_string()
            } else if matches!(emeta.ret, CgTy::Struct(_)) {
                emeta.ret.llvm_name(self.opts.target)
            } else if emeta.ret.is_aggregate() {
                "ptr".to_string()
            } else {
                let base_ll = emeta.ret.llvm_name(self.opts.target);
                if allow_verified_ranges && emeta.ret.is_int() {
                    let my_range = self
                        .analysis
                        .extern_ensures
                        .get(&(emeta.lib_name.clone(), emeta.method_name.clone()))
                        .and_then(|f| f.ret_bound.as_ref())
                        .and_then(|b| b.to_llvm_range());
                    // Safeguard: only attach `range(...)` on `declare @c_name` if EVERY
                    // `extern_spec` aliasing this `c_name` agrees on the exact same range!
                    let all_agree = my_range.is_some()
                        && self
                            .extern_fns
                            .values()
                            .filter(|other| other.c_name == emeta.c_name)
                            .all(|other| {
                                let other_range = self
                                    .analysis
                                    .extern_ensures
                                    .get(&(other.lib_name.clone(), other.method_name.clone()))
                                    .and_then(|f| f.ret_bound.as_ref())
                                    .and_then(|b| b.to_llvm_range());
                                other_range == my_range
                            });
                    if all_agree {
                        if let Some((bits, lo, hi)) = my_range {
                            if bits == emeta.ret.int_bits() {
                                self.stats.range_attrs_emitted += 1;
                                format!("range(i{bits} {lo}, {hi}) {base_ll}")
                            } else {
                                base_ll
                            }
                        } else {
                            base_ll
                        }
                    } else {
                        base_ll
                    }
                } else {
                    base_ll
                }
            };
            writeln!(
                out,
                "declare {ret_ll} @{}({})",
                emeta.c_name,
                param_tys.join(", ")
            )
            .unwrap();
        }
    }

    fn collect_metadata(&mut self) {
        let items = self.all_items.clone();
        // Pass 1: constants, enums, traits, type aliases, struct names
        let modules_p1 = self.all_modules.clone();
        for (mod_name, _, mod_items) in &modules_p1 {
            for item in mod_items {
                if let ItemKind::Trait(tr) = &item.kind {
                    self.trait_modules.insert(tr.name.clone(), mod_name.clone());
                }
            }
        }
        for item in &items {
            match &item.kind {
                ItemKind::Const(_) => {}
                ItemKind::Enum(en) => {
                    let has_payload = en.variants.iter().any(|v| !v.fields.is_empty());
                    if has_payload {
                        self.payload_enums.insert(
                            en.name.clone(),
                            EnumLayout {
                                variants: HashMap::new(),
                                payload_bytes: 1,
                                total_size: 8,
                                total_align: 4,
                            },
                        );
                    } else {
                        let mut map = HashMap::new();
                        for (idx, v) in en.variants.iter().enumerate() {
                            map.insert(v.name.clone(), idx as i32);
                        }
                        self.enums.insert(en.name.clone(), map);
                    }
                }
                ItemKind::Trait(tr) => {
                    self.traits.insert(tr.name.clone(), tr.clone());
                }
                ItemKind::Struct(st) => {
                    if !st.generics.is_empty() {
                        self.generic_structs.insert(st.name.clone(), st.clone());
                    } else {
                        self.structs.insert(
                            st.name.clone(),
                            StructLayout {
                                fields: Vec::new(),
                                size: 1,
                                align: 1,
                                repr_c: item.attrs.iter().any(|a| {
                                    a.name == "repr" && a.args.iter().any(|arg| arg == "C")
                                }),
                            },
                        );
                    }
                }
                _ => {}
            }
        }
        // Resolve const chains across both module-scoped and global constants
        // (e.g. `const B = A + 1` or `const C = sys.POLLIN | sys.POLLOUT`).
        let mod_const_entries: Vec<(String, String, Expr)> = self
            .module_const_decls
            .iter()
            .map(|((m, n), (_, e))| (m.clone(), n.clone(), e.clone()))
            .collect();
        let global_const_entries: Vec<(String, Expr)> = self
            .const_decls
            .iter()
            .map(|(n, (_, e))| (n.clone(), e.clone()))
            .collect();
        let max_const_rounds = (mod_const_entries.len() + global_const_entries.len()).max(1);
        for _ in 0..max_const_rounds {
            let mut changed = false;
            for (m, n, val_expr) in &mod_const_entries {
                let key = (m.clone(), n.clone());
                if !self.module_consts.contains_key(&key) {
                    if let Some(v) = self.eval_const_i64_in_mod(val_expr, Some(m.as_str())) {
                        self.module_consts.insert(key, v);
                        changed = true;
                    }
                }
            }
            for (n, val_expr) in &global_const_entries {
                if !self.consts.contains_key(n) {
                    if let Some(v) = self.eval_const_i64_in_mod(val_expr, None) {
                        self.consts.insert(n.clone(), v);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        // Pre-populate `generic_drop_impls` and `drop_impls` BEFORE Pass 2 calls
        // `instantiate_struct` for concrete struct fields of generic types (e.g. `Box[T]`).
        for item in &items {
            if let ItemKind::Impl(im) = &item.kind {
                let is_drop = im
                    .trait_ty
                    .as_ref()
                    .is_some_and(|tr| self.type_ident(tr) == "Drop");
                if is_drop {
                    let raw_target = self.type_ident(&im.target_ty);
                    let target = Self::canonical_builtin_target(&raw_target).to_string();
                    if !im.generics.is_empty() || self.generic_structs.contains_key(&target) {
                        self.generic_drop_impls.insert(target);
                    } else {
                        self.drop_impls.insert(target);
                    }
                }
            }
        }
        // Resolve type aliases to a fixed point (handles chained / forward-referenced aliases).
        let alias_items: Vec<&TypeAliasDecl> = items
            .iter()
            .filter_map(|item| match &item.kind {
                ItemKind::TypeAlias(ta) => Some(ta),
                _ => None,
            })
            .collect();
        for _ in 0..alias_items.len().max(1) {
            let mut changed = false;
            for ta in &alias_items {
                let t = self.lower_type(&ta.target, &HashMap::new());
                if self.type_aliases.get(&ta.name) != Some(&t) {
                    self.type_aliases.insert(ta.name.clone(), t);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        // Pass 2: lower concrete struct fields & payload enum variant fields
        for item in &items {
            if let ItemKind::Struct(st) = &item.kind {
                if !st.generics.is_empty() {
                    continue;
                }
                let fields: Vec<(String, CgTy)> = st
                    .fields
                    .iter()
                    .map(|f| (f.name.clone(), self.lower_type(&f.ty, &HashMap::new())))
                    .collect();
                let repr_c = item
                    .attrs
                    .iter()
                    .any(|a| a.name == "repr" && a.args.iter().any(|arg| arg == "C"));
                let mut layout = self.compute_struct_layout(fields);
                layout.repr_c = repr_c;
                self.structs.insert(st.name.clone(), layout);
            }
        }
        for item in &items {
            if let ItemKind::Enum(en) = &item.kind {
                let has_payload = en.variants.iter().any(|v| !v.fields.is_empty());
                if !has_payload {
                    continue;
                }
                let mut variants = HashMap::new();
                let mut max_payload_bytes = 1usize;
                for (idx, v) in en.variants.iter().enumerate() {
                    let ftys: Vec<CgTy> = v
                        .fields
                        .iter()
                        .map(|t| self.lower_type(t, &HashMap::new()))
                        .collect();
                    if !ftys.is_empty() {
                        let tup = CgTy::Tuple(ftys.clone());
                        let sz = tup.byte_size(self.opts.target, &self.structs, &self.payload_enums);
                        max_payload_bytes = max_payload_bytes.max(sz);
                    }
                    variants.insert(v.name.clone(), (idx as i32, ftys));
                }
                let total_align = 4usize;
                let total_size = ((4 + max_payload_bytes) + 3) & !3;
                self.payload_enums.insert(
                    en.name.clone(),
                    EnumLayout {
                        variants,
                        payload_bytes: max_payload_bytes,
                        total_size,
                        total_align,
                    },
                );
            }
        }
        // Pass 2c: fixed-point layout recomputation across all structs (including instantiated
        // generic structs) and payload enums so forward-referenced nested structs and structs
        // containing payload enums always get exact C ABI sizes & alignments.
        let max_layout_rounds = self.structs.len() + self.payload_enums.len() + 2;
        for _ in 0..max_layout_rounds {
            let mut changed = false;
            let struct_names: Vec<String> = self.structs.keys().cloned().collect();
            for sname in struct_names {
                let old = self.structs[&sname].clone();
                let recomputed = self.compute_struct_layout(old.fields.clone());
                if recomputed.size != old.size || recomputed.align != old.align {
                    self.structs.insert(sname, recomputed);
                    changed = true;
                }
            }
            let enum_names: Vec<String> = self.payload_enums.keys().cloned().collect();
            for ename in enum_names {
                let old = self.payload_enums[&ename].clone();
                let mut max_payload_bytes = 1usize;
                for (_, ftys) in old.variants.values() {
                    if !ftys.is_empty() {
                        let tup = CgTy::Tuple(ftys.clone());
                        let sz = tup.byte_size(self.opts.target, &self.structs, &self.payload_enums);
                        max_payload_bytes = max_payload_bytes.max(sz);
                    }
                }
                let total_size = ((4 + max_payload_bytes) + 3) & !3;
                if max_payload_bytes != old.payload_bytes || total_size != old.total_size {
                    self.payload_enums.insert(
                        ename,
                        EnumLayout {
                            variants: old.variants,
                            payload_bytes: max_payload_bytes,
                            total_size,
                            total_align: 4,
                        },
                    );
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        // Pass 3: function and method signatures (module-scoped to guarantee zero symbol collisions!)
        let modules = self.all_modules.clone();
        for (mod_name, is_imported, mod_items) in &modules {
            for item in mod_items {
                match &item.kind {
                    ItemKind::Fn(f) => {
                        if Self::fn_has_yield(f) {
                            self.module_block_fns
                                .insert((mod_name.clone(), f.name.clone()), f.clone());
                            if !is_imported || f.modifiers.is_pub {
                                self.block_fns
                                    .insert(f.name.clone(), (mod_name.clone(), f.clone()));
                            }
                        } else if !f.generics.is_empty() || self.fn_has_trait_param(f) {
                            self.module_generic_fns
                                .insert((mod_name.clone(), f.name.clone()), f.clone());
                            if !is_imported || f.modifiers.is_pub {
                                self.generic_fns
                                    .insert(f.name.clone(), (mod_name.clone(), f.clone()));
                            }
                        } else {
                            let ov_name = if *is_imported && f.name != "main" {
                                Some(format!(
                                    "dm_mod_{}__{}",
                                    sanitize_sym(mod_name),
                                    sanitize_sym(&f.name)
                                ))
                            } else {
                                None
                            };
                            let meta =
                                self.build_fn_meta(f, None, ov_name.as_deref(), &HashMap::new());
                            self.module_fn_metas
                                .insert((mod_name.clone(), f.name.clone()), meta.clone());
                            if !is_imported || f.modifiers.is_pub {
                                self.fn_metas.insert(f.name.clone(), meta);
                            }
                        }
                    }
                    ItemKind::Impl(im) => {
                        let raw_target = self.type_ident(&im.target_ty);
                        let target = Self::canonical_builtin_target(&raw_target).to_string();
                        let is_drop = im
                            .trait_ty
                            .as_ref()
                            .is_some_and(|tr| self.type_ident(tr) == "Drop");
                        if let Some(ref tr_ty) = im.trait_ty {
                            if im.via.is_none() {
                                let tr_name = self.type_ident(tr_ty);
                                self.struct_trait_impls
                                    .entry(target.clone())
                                    .or_default()
                                    .push((tr_name, tr_ty.clone(), mod_name.clone()));
                            }
                        }
                        if !im.generics.is_empty() || self.generic_structs.contains_key(&target) {
                            self.generic_impls
                                .entry(target.clone())
                                .or_default()
                                .push((mod_name.clone(), im.clone()));
                            if is_drop {
                                self.generic_drop_impls.insert(target);
                            }
                            continue;
                        }
                        if is_drop {
                            self.drop_impls.insert(target.clone());
                        }
                        for m in &im.methods {
                            if Self::fn_has_yield(m) {
                                self.block_methods.insert(
                                    (target.clone(), m.name.clone()),
                                    (mod_name.clone(), m.clone()),
                                );
                            } else {
                                let meta =
                                    self.build_fn_meta(m, Some(&target), None, &HashMap::new());
                                self.method_metas
                                    .insert((target.clone(), m.name.clone()), meta);
                            }
                        }
                        // Inherit non-overridden default trait methods for non-generic impls
                        if let Some(ref tr_ty) = im.trait_ty {
                            if im.via.is_none() {
                                let tr_name = self.type_ident(tr_ty);
                                if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                                    let tr_subst =
                                        self.compute_trait_subst(&tr_decl, tr_ty, &HashMap::new());
                                    for dm in &tr_decl.methods {
                                        if dm.body.is_none() {
                                            continue;
                                        }
                                        if im.methods.iter().any(|m| m.name == dm.name) {
                                            continue;
                                        }
                                        let key = (target.clone(), dm.name.clone());
                                        if Self::fn_has_yield(dm) {
                                            // Yielding default trait methods are resolved via find_block_method
                                            continue;
                                        }
                                        if !self.method_metas.contains_key(&key)
                                            && !self.block_methods.contains_key(&key)
                                        {
                                            let meta = self.build_fn_meta(
                                                dm,
                                                Some(&target),
                                                None,
                                                &tr_subst,
                                            );
                                            self.method_metas.insert(key, meta);
                                        }
                                    }
                                }
                            }
                        }
                        // Register delegated methods (`via @field` and `delegate :m to: @field`)
                        if let (Some(tr_ty), Some(ImplVia::Field(field_name))) =
                            (&im.trait_ty, &im.via)
                        {
                            let tr_name = self.type_ident(tr_ty);
                            if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                                for tm in &tr_decl.methods {
                                    let meta = self.build_fn_meta(
                                        tm,
                                        Some(&target),
                                        None,
                                        &HashMap::new(),
                                    );
                                    self.method_metas
                                        .insert((target.clone(), tm.name.clone()), meta);
                                }
                            }
                            let _ = field_name;
                        }
                        for d in &im.delegates {
                            if let Some(layout) = self.structs.get(&target).cloned() {
                                if let Some((_, CgTy::Struct(ft))) =
                                    layout.fields.iter().find(|(n, _)| n == &d.target_field)
                                {
                                    for mname in &d.methods {
                                        if let Some(orig) = self
                                            .method_metas
                                            .get(&(ft.clone(), mname.clone()))
                                            .cloned()
                                        {
                                            let mut forwarded = orig;
                                            forwarded.llvm_name =
                                                format!("dm_{target}__{}", sanitize_sym(mname));
                                            forwarded.is_method_of = Some(target.clone());
                                            self.method_metas
                                                .insert((target.clone(), mname.clone()), forwarded);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    ItemKind::Extend(ex) => {
                        let raw_target = self.type_ident(&ex.target_ty);
                        let target = Self::canonical_builtin_target(&raw_target).to_string();
                        if self.generic_structs.contains_key(&target) {
                            self.generic_impls.entry(target.clone()).or_default().push((
                                mod_name.clone(),
                                ImplDecl {
                                    generics: Vec::new(),
                                    trait_ty: None,
                                    target_ty: ex.target_ty.clone(),
                                    via: None,
                                    delegates: Vec::new(),
                                    methods: ex.methods.clone(),
                                },
                            ));
                        } else {
                            for m in &ex.methods {
                                if Self::fn_has_yield(m) {
                                    self.block_methods.insert(
                                        (target.clone(), m.name.clone()),
                                        (mod_name.clone(), m.clone()),
                                    );
                                } else {
                                    let meta = self.build_fn_meta(
                                        m,
                                        Some(&target),
                                        None,
                                        &HashMap::new(),
                                    );
                                    self.method_metas
                                        .insert((target.clone(), m.name.clone()), meta);
                                }
                            }
                        }
                    }
                    ItemKind::ExternSpec(es) => {
                        for m in &es.methods {
                            let params: Vec<(ParamMode, String, CgTy)> = m
                                .params
                                .iter()
                                .filter_map(|p| match p {
                                    Param::Regular { mode, name, ty, .. } => Some((
                                        *mode,
                                        name.clone(),
                                        self.lower_type(ty, &HashMap::new()),
                                    )),
                                    Param::Uses { .. } => None,
                                })
                                .collect();
                            let ret = m
                                .ret
                                .as_ref()
                                .map(|r| self.lower_type(&r.ty, &HashMap::new()))
                                .unwrap_or(CgTy::Void);
                            let c_name = m.extern_alias.clone().unwrap_or_else(|| m.name.clone());
                            self.extern_fns.insert(
                                (es.lib_name.clone(), m.name.clone()),
                                ExternFnMeta {
                                    lib_name: es.lib_name.clone(),
                                    method_name: m.name.clone(),
                                    c_name,
                                    params,
                                    ret,
                                },
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn compute_struct_layout(&self, fields: Vec<(String, CgTy)>) -> StructLayout {
        let mut offset = 0usize;
        let mut max_align = 1usize;
        for (_, t) in &fields {
            let a = t
                .align_of(self.opts.target, &self.structs, &self.payload_enums)
                .max(1);
            let s = t.slot_size(self.opts.target, &self.structs, &self.payload_enums);
            offset = (offset + a - 1) & !(a - 1);
            offset += s;
            max_align = max_align.max(a);
        }
        let size = if offset == 0 {
            1
        } else {
            (offset + max_align - 1) & !(max_align - 1)
        };
        StructLayout {
            fields,
            size,
            align: max_align,
            repr_c: false,
        }
    }

    fn instantiate_struct(&mut self, base_name: &str, type_args: &[CgTy]) -> String {
        let suffix: Vec<String> = type_args.iter().map(|t| t.mangle()).collect();
        let mangled = format!("{base_name}__{}", suffix.join("_"));
        if self.structs.contains_key(&mangled) {
            return mangled;
        }
        let Some(st_decl) = self.generic_structs.get(base_name).cloned() else {
            return base_name.to_string();
        };
        let mut subst = HashMap::new();
        for (i, gp) in st_decl.generics.iter().enumerate() {
            if let GenericParam::Type { name, .. } = gp {
                if let Some(cty) = type_args.get(i) {
                    subst.insert(name.clone(), cty.clone());
                }
            }
        }
        // Insert placeholder first to avoid infinite recursion on self-referential types
        self.structs.insert(
            mangled.clone(),
            StructLayout {
                fields: Vec::new(),
                size: 1,
                align: 1,
                repr_c: false,
            },
        );
        self.struct_generics_origin
            .insert(mangled.clone(), (base_name.to_string(), subst.clone()));
        if self.generic_drop_impls.contains(base_name) {
            self.drop_impls.insert(mangled.clone());
        }
        let fields: Vec<(String, CgTy)> = st_decl
            .fields
            .iter()
            .map(|f| (f.name.clone(), self.lower_type(&f.ty, &subst)))
            .collect();
        let layout = self.compute_struct_layout(fields);
        self.structs.insert(mangled.clone(), layout);
        mangled
    }

    fn instantiate_struct_from_type_args(
        &mut self,
        base_name: &str,
        type_args: &[TypeArg],
        subst: &HashMap<String, CgTy>,
    ) -> String {
        let concrete: Vec<CgTy> = type_args
            .iter()
            .filter_map(|a| match a {
                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                _ => None,
            })
            .collect();
        self.instantiate_struct(base_name, &concrete)
    }

    fn compute_trait_subst(
        &mut self,
        tr_decl: &TraitDecl,
        tr_ty: &TypeExpr,
        outer_subst: &HashMap<String, CgTy>,
    ) -> HashMap<String, CgTy> {
        let mut merged = outer_subst.clone();
        if let TypeKind::Named { args, .. } = &tr_ty.kind {
            for (gp, arg) in tr_decl.generics.iter().zip(args.iter()) {
                if let (GenericParam::Type { name, .. }, TypeArg::Type(t)) = (gp, arg) {
                    let cty = self.lower_type(t, outer_subst);
                    merged.insert(name.clone(), cty);
                }
            }
        }
        merged
    }

    fn canonical_builtin_target(name: &str) -> &str {
        match name {
            "Int" | "Int64" | "I64" => "Int64",
            "Int32" | "I32" => "Int32",
            "Int16" | "I16" => "Int16",
            "Int8" | "I8" => "Int8",
            "UInt" | "UInt64" | "U64" | "Size" | "USize" => "UInt64",
            "UInt32" | "U32" => "UInt32",
            "UInt16" | "U16" => "UInt16",
            "UInt8" | "U8" | "Byte" => "UInt8",
            "Float" | "Float64" | "F64" => "Float64",
            "Float32" | "F32" => "Float32",
            _ => name,
        }
    }

    fn fn_has_yield(f: &FnDecl) -> bool {
        match &f.body {
            Some(FnBody::Expr(e)) => Self::expr_has_yield(e),
            Some(FnBody::Block(stmts)) => stmts.iter().any(Self::stmt_has_yield),
            None => false,
        }
    }

    fn stmt_has_yield(stmt: &Stmt) -> bool {
        match &stmt.kind {
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => Self::expr_has_yield(e),
            StmtKind::Assign { value, .. } => Self::expr_has_yield(value),
            StmtKind::Return { value, guard } => {
                value.as_ref().is_some_and(Self::expr_has_yield)
                    || matches!(guard, Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) if Self::expr_has_yield(c))
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                matches!(guard, Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) if Self::expr_has_yield(c))
            }
            StmtKind::While { cond, body, .. } => {
                Self::expr_has_yield(cond) || body.iter().any(Self::stmt_has_yield)
            }
            StmtKind::For { iter, body, .. } => {
                Self::expr_has_yield(iter) || body.iter().any(Self::stmt_has_yield)
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => body.iter().any(Self::stmt_has_yield),
        }
    }

    fn expr_has_yield(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Yield(_) => true,
            ExprKind::InterpolatedString(parts) => parts
                .iter()
                .any(|p| matches!(p, StringPart::Expr(e) if Self::expr_has_yield(e))),
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => es.iter().any(Self::expr_has_yield),
            ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
                Self::expr_has_yield(inner)
            }
            ExprKind::Binary { left, right, .. } => {
                Self::expr_has_yield(left) || Self::expr_has_yield(right)
            }
            ExprKind::Range { start, end, .. } => {
                start.as_deref().is_some_and(Self::expr_has_yield)
                    || end.as_deref().is_some_and(Self::expr_has_yield)
            }
            ExprKind::Path { base, .. } | ExprKind::FieldAccess { base, .. } => {
                Self::expr_has_yield(base)
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                Self::expr_has_yield(callee)
                    || args.iter().any(|a| Self::expr_has_yield(&a.value))
                    || block
                        .as_ref()
                        .is_some_and(|b| b.body.iter().any(Self::stmt_has_yield))
            }
            ExprKind::Index { base, index } => {
                Self::expr_has_yield(base) || Self::expr_has_yield(index)
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let c_hit = match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => Self::expr_has_yield(e),
                };
                c_hit
                    || then_branch.iter().any(Self::stmt_has_yield)
                    || elsifs.iter().any(|(c, b)| {
                        (match c {
                            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                                Self::expr_has_yield(e)
                            }
                        }) || b.iter().any(Self::stmt_has_yield)
                    })
                    || else_branch
                        .as_deref()
                        .is_some_and(|b| b.iter().any(Self::stmt_has_yield))
            }
            ExprKind::Match { scrutinee, arms } => {
                Self::expr_has_yield(scrutinee)
                    || arms
                        .iter()
                        .any(|a| a.body.iter().any(Self::stmt_has_yield))
            }
            ExprKind::OrControl { expr: inner, fallback } => {
                Self::expr_has_yield(inner)
                    || match fallback {
                        OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                            Self::expr_has_yield(e)
                        }
                        OrFallback::Block(stmts) => stmts.iter().any(Self::stmt_has_yield),
                        _ => false,
                    }
            }
            ExprKind::Lambda {
                body, block_body, ..
            } => {
                Self::expr_has_yield(body)
                    || block_body
                        .as_ref()
                        .is_some_and(|stmts| stmts.iter().any(Self::stmt_has_yield))
            }
            ExprKind::TrustedBlock { body, .. } => body.iter().any(Self::stmt_has_yield),
            ExprKind::Forall { domain, body, .. } => {
                Self::expr_has_yield(domain) || Self::expr_has_yield(body)
            }
            ExprKind::StructUpdate { base, updates } => {
                Self::expr_has_yield(base) || updates.iter().any(|(_, e)| Self::expr_has_yield(e))
            }
            ExprKind::MapLit(entries) => entries
                .iter()
                .any(|(k, v)| Self::expr_has_yield(k) || Self::expr_has_yield(v)),
            _ => false,
        }
    }

    fn find_block_method(
        &mut self,
        owner: &str,
        method_name: &str,
    ) -> Option<(String, FnDecl, HashMap<String, CgTy>)> {
        // 1. Explicit non-generic yielding method
        if let Some((mmod, mdecl)) = self
            .block_methods
            .get(&(owner.to_string(), method_name.to_string()))
            .cloned()
        {
            return Some((mmod, mdecl, HashMap::new()));
        }
        // 2. Generic struct: explicit impl methods first, then trait default methods
        if let Some((base_name, base_subst)) = self.struct_generics_origin.get(owner).cloned() {
            if let Some(impls) = self.generic_impls.get(&base_name).cloned() {
                for (im_mod, im) in &impls {
                    if let Some(m) = im.methods.iter().find(|m| m.name == method_name) {
                        if Self::fn_has_yield(m) {
                            return Some((im_mod.clone(), m.clone(), base_subst));
                        } else {
                            // Overridden by a non-yielding explicit method -> let normal dispatch handle it
                            return None;
                        }
                    }
                }
                for (_, im) in &impls {
                    if let Some(ref tr_ty) = im.trait_ty {
                        if im.via.is_none() {
                            let tr_name = self.type_ident(tr_ty);
                            if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                                if let Some(dm) = tr_decl
                                    .methods
                                    .iter()
                                    .find(|m| m.name == method_name && m.body.is_some())
                                {
                                    if Self::fn_has_yield(dm) {
                                        let merged =
                                            self.compute_trait_subst(&tr_decl, tr_ty, &base_subst);
                                        let tr_mod = self
                                            .trait_modules
                                            .get(&tr_name)
                                            .cloned()
                                            .unwrap_or_else(|| self.current_module.clone());
                                        return Some((tr_mod, dm.clone(), merged));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            return None;
        }
        // 3. Non-generic struct/builtin: if overridden in method_metas, don't shadow with trait default
        if self
            .method_metas
            .contains_key(&(owner.to_string(), method_name.to_string()))
        {
            return None;
        }
        if let Some(tr_impls) = self.struct_trait_impls.get(owner).cloned() {
            for (tr_name, tr_ty, _) in tr_impls {
                if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                    if let Some(dm) = tr_decl
                        .methods
                        .iter()
                        .find(|m| m.name == method_name && m.body.is_some())
                    {
                        if Self::fn_has_yield(dm) {
                            let tr_subst =
                                self.compute_trait_subst(&tr_decl, &tr_ty, &HashMap::new());
                            let tr_mod = self
                                .trait_modules
                                .get(&tr_name)
                                .cloned()
                                .unwrap_or_else(|| self.current_module.clone());
                            return Some((tr_mod, dm.clone(), tr_subst));
                        }
                    }
                }
            }
        }
        None
    }

    fn ensure_generic_method(&mut self, mangled_struct: &str, method_name: &str) -> Option<FnMeta> {
        if let Some(meta) = self
            .method_metas
            .get(&(mangled_struct.to_string(), method_name.to_string()))
            .cloned()
        {
            return Some(meta);
        }
        let (base_name, subst) = self.struct_generics_origin.get(mangled_struct)?.clone();
        let impls = self.generic_impls.get(&base_name)?.clone();
        // Pass 1: explicit impl methods (overrides win!)
        for (im_mod, im) in &impls {
            if let Some(m) = im.methods.iter().find(|m| m.name == method_name) {
                if Self::fn_has_yield(m) {
                    return None;
                }
                let mono_fn = format!("dm_{mangled_struct}__{}", sanitize_sym(&m.name));
                let meta = self.build_fn_meta(m, Some(mangled_struct), Some(&mono_fn), &subst);
                self.method_metas
                    .insert((mangled_struct.to_string(), m.name.clone()), meta.clone());
                if m.body.is_some() && self.monomorphized.insert(mono_fn.clone()) {
                    self.pending_monos.push((
                        mono_fn,
                        m.clone(),
                        Some(mangled_struct.to_string()),
                        subst,
                        im_mod.clone(),
                    ));
                }
                return Some(meta);
            }
        }
        // Pass 2: non-yielding default trait methods
        for (_, im) in &impls {
            if let Some(ref tr_ty) = im.trait_ty {
                if im.via.is_none() {
                    let tr_name = self.type_ident(tr_ty);
                    if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                        if let Some(dm) = tr_decl
                            .methods
                            .iter()
                            .find(|m| m.name == method_name && m.body.is_some())
                        {
                            if Self::fn_has_yield(dm) {
                                return None;
                            }
                            let merged_subst = self.compute_trait_subst(&tr_decl, tr_ty, &subst);
                            let mono_fn = format!("dm_{mangled_struct}__{}", sanitize_sym(&dm.name));
                            let meta = self.build_fn_meta(
                                dm,
                                Some(mangled_struct),
                                Some(&mono_fn),
                                &merged_subst,
                            );
                            self.method_metas
                                .insert((mangled_struct.to_string(), dm.name.clone()), meta.clone());
                            if self.monomorphized.insert(mono_fn.clone()) {
                                let tr_mod = self
                                    .trait_modules
                                    .get(&tr_name)
                                    .cloned()
                                    .unwrap_or_else(|| self.current_module.clone());
                                self.pending_monos.push((
                                    mono_fn,
                                    dm.clone(),
                                    Some(mangled_struct.to_string()),
                                    merged_subst,
                                    tr_mod,
                                ));
                            }
                            return Some(meta);
                        }
                    }
                }
            }
        }
        None
    }

    fn unify_type_expr(
        &self,
        param_ty: &TypeExpr,
        arg_ty: &CgTy,
        generic_names: &HashSet<String>,
        subst: &mut HashMap<String, CgTy>,
    ) {
        match (&param_ty.kind, arg_ty) {
            (TypeKind::Named { path, args }, _) if args.is_empty() => {
                if let Some(name) = path.last() {
                    if generic_names.contains(name) || self.traits.contains_key(name) {
                        subst.entry(name.clone()).or_insert_with(|| arg_ty.clone());
                    }
                }
            }
            (TypeKind::Optional(inner), CgTy::Option(a_inner)) => {
                self.unify_type_expr(inner, a_inner, generic_names, subst);
            }
            (TypeKind::Mut(inner) | TypeKind::Any(inner), _) => {
                self.unify_type_expr(inner, arg_ty, generic_names, subst);
            }
            (TypeKind::Named { path, args }, CgTy::DmArray(a_inner))
                if path.last().map(|s| s.as_str()) == Some("Array") =>
            {
                if let Some(TypeArg::Type(t)) = args.first() {
                    self.unify_type_expr(t, a_inner, generic_names, subst);
                }
            }
            (TypeKind::Named { path, args }, CgTy::Option(a_inner))
                if path.last().map(|s| s.as_str()) == Some("Option") =>
            {
                if let Some(TypeArg::Type(t)) = args.first() {
                    self.unify_type_expr(t, a_inner, generic_names, subst);
                }
            }
            (TypeKind::Named { path, args }, CgTy::Result(a_ok, a_err))
                if path.last().map(|s| s.as_str()) == Some("Result") =>
            {
                if let Some(TypeArg::Type(t)) = args.first() {
                    self.unify_type_expr(t, a_ok, generic_names, subst);
                }
                if let Some(TypeArg::Type(t)) = args.get(1) {
                    self.unify_type_expr(t, a_err, generic_names, subst);
                }
            }
            (TypeKind::Named { path, args }, CgTy::Struct(mangled)) => {
                if let Some(sname) = path.last() {
                    if let Some((base, struct_subst)) = self.struct_generics_origin.get(mangled) {
                        if base == sname {
                            if let Some(st_decl) = self.generic_structs.get(base) {
                                for (gp, targ) in st_decl.generics.iter().zip(args.iter()) {
                                    if let (
                                        GenericParam::Type { name: gp_name, .. },
                                        TypeArg::Type(targ_ty),
                                    ) = (gp, targ)
                                    {
                                        if let Some(concrete) = struct_subst.get(gp_name) {
                                            self.unify_type_expr(
                                                targ_ty,
                                                concrete,
                                                generic_names,
                                                subst,
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            (TypeKind::Tuple(ps), CgTy::Tuple(ts)) => {
                for (p, t) in ps.iter().zip(ts.iter()) {
                    self.unify_type_expr(p, t, generic_names, subst);
                }
            }
            _ => {}
        }
    }

    fn fn_has_trait_param(&self, f: &FnDecl) -> bool {
        f.params.iter().any(|p| match p {
            Param::Regular { ty, .. } => {
                let n = self.type_ident(ty);
                self.traits.contains_key(&n)
            }
            _ => false,
        })
    }

    fn is_builtin_impl_target(name: &str) -> bool {
        matches!(
            name,
            "Int" | "Int64" | "I64" | "Int32" | "I32" | "Int16" | "I16" | "Int8" | "I8"
            | "UInt" | "UInt64" | "U64" | "Size" | "USize" | "UInt32" | "U32"
            | "UInt16" | "U16" | "UInt8" | "U8" | "Byte"
            | "Float" | "Float64" | "F64" | "Float32" | "F32"
            | "Bool" | "Char" | "String" | "Str" | "Bytes"
        )
    }

    fn owner_cgty(&self, owner: &str) -> CgTy {
        match owner {
            "Int" | "Int64" | "I64" => CgTy::I64,
            "Int32" | "I32" => CgTy::I32,
            "Char" => CgTy::Char,
            "Int16" | "I16" => CgTy::I16,
            "Int8" | "I8" => CgTy::I8,
            "UInt" | "UInt64" | "U64" | "Size" | "USize" => CgTy::U64,
            "UInt32" | "U32" => CgTy::U32,
            "UInt16" | "U16" => CgTy::U16,
            "UInt8" | "U8" | "Byte" => CgTy::U8,
            "Float" | "Float64" | "F64" => CgTy::F64,
            "Float32" | "F32" => CgTy::F32,
            "Bool" => CgTy::I1,
            "String" => CgTy::DmString,
            "Str" => CgTy::DmStr,
            "Bytes" => CgTy::DmBytes,
            "StringBuf" => CgTy::DmStringBuf,
            "Region" | "Arena" => CgTy::DmRegion,
            "RawPtr" | "Ptr" => CgTy::RawPtr,
            _ => {
                if self.enums.contains_key(owner) {
                    CgTy::Enum(owner.to_string())
                } else if self.payload_enums.contains_key(owner) {
                    CgTy::PayloadEnum(owner.to_string())
                } else {
                    CgTy::Struct(owner.to_string())
                }
            }
        }
    }

    fn cgty_builtin_name(ty: &CgTy) -> Option<&'static str> {
        match ty {
            CgTy::I64 => Some("Int64"),
            CgTy::I32 => Some("Int32"),
            CgTy::I16 => Some("Int16"),
            CgTy::I8 => Some("Int8"),
            CgTy::U64 => Some("UInt64"),
            CgTy::U32 => Some("UInt32"),
            CgTy::U16 => Some("UInt16"),
            CgTy::U8 => Some("UInt8"),
            CgTy::Char => Some("Char"),
            CgTy::F64 => Some("Float64"),
            CgTy::F32 => Some("Float32"),
            CgTy::I1 => Some("Bool"),
            CgTy::DmString => Some("String"),
            CgTy::DmStr => Some("Str"),
            CgTy::DmBytes => Some("Bytes"),
            _ => None,
        }
    }

    fn build_fn_meta(
        &mut self,
        f: &FnDecl,
        owner: Option<&str>,
        override_name: Option<&str>,
        subst: &HashMap<String, CgTy>,
    ) -> FnMeta {
        let mut eff_subst = subst.clone();
        if let Some(o) = owner {
            eff_subst
                .entry("Self".to_string())
                .or_insert_with(|| self.owner_cgty(o));
        }
        let mut params: Vec<(ParamMode, String, CgTy)> = Vec::new();
        let mut param_defaults: Vec<Option<Expr>> = Vec::new();
        for p in &f.params {
            if let Param::Regular {
                mode,
                name,
                ty,
                default,
                ..
            } = p
            {
                params.push((*mode, name.clone(), self.lower_type(ty, &eff_subst)));
                param_defaults.push(default.clone());
            }
        }
        let ret = f
            .ret
            .as_ref()
            .map(|r| self.lower_type(&r.ty, &eff_subst))
            .unwrap_or(CgTy::Void);
        let llvm_name = if let Some(ov) = override_name {
            ov.to_string()
        } else if let Some(o) = owner {
            format!("dm_{o}__{}", sanitize_sym(&f.name))
        } else {
            format!("dm_fn_{}", sanitize_sym(&f.name))
        };
        let analysis_key = owner
            .map(|o| format!("{o}::{}", f.name))
            .unwrap_or_else(|| f.name.clone());
        FnMeta {
            llvm_name,
            analysis_key,
            params,
            param_defaults,
            ret,
            is_method_of: owner.map(|s| s.to_string()),
        }
    }

    fn eval_const_i64(&self, expr: &Expr) -> Option<i64> {
        self.eval_const_i64_in_mod(expr, Some(&self.current_module))
    }

    fn eval_const_i64_in_mod(&self, expr: &Expr, mod_ctx: Option<&str>) -> Option<i64> {
        match &expr.kind {
            ExprKind::IntLit(raw) => parse_int_literal(raw),
            ExprKind::Ident(n) => {
                if let Some(m) = mod_ctx {
                    if let Some(&v) = self.module_consts.get(&(m.to_string(), n.clone())) {
                        return Some(v);
                    }
                }
                self.consts.get(n).copied()
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => {
                let target_mod = self.resolve_module_expr(base, None)?;
                self.module_consts.get(&(target_mod, field.clone())).copied()
            }
            ExprKind::Unary {
                op: UnaryOp::Neg,
                expr: inner,
            } => self.eval_const_i64_in_mod(inner, mod_ctx)?.checked_neg(),
            ExprKind::Binary { op, left, right } => {
                let l = self.eval_const_i64_in_mod(left, mod_ctx)?;
                let r = self.eval_const_i64_in_mod(right, mod_ctx)?;
                match op {
                    BinOp::Add => Some(l.wrapping_add(r)),
                    BinOp::Sub => Some(l.wrapping_sub(r)),
                    BinOp::Mul => Some(l.wrapping_mul(r)),
                    BinOp::Div => l.checked_div(r),
                    BinOp::Rem => l.checked_rem(r),
                    BinOp::BitAnd => Some(l & r),
                    BinOp::BitOr => Some(l | r),
                    BinOp::BitXor => Some(l ^ r),
                    BinOp::Shl if (0..64).contains(&r) => Some(l.wrapping_shl(r as u32)),
                    BinOp::Shr if (0..64).contains(&r) => Some(l.wrapping_shr(r as u32)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn type_ident(&self, ty: &TypeExpr) -> String {
        match &ty.kind {
            TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
            TypeKind::Optional(inner) | TypeKind::Mut(inner) | TypeKind::Any(inner) => {
                self.type_ident(inner)
            }
            _ => String::new(),
        }
    }

    fn lower_type(&mut self, ty: &TypeExpr, subst: &HashMap<String, CgTy>) -> CgTy {
        match &ty.kind {
            TypeKind::Named { path, args } => {
                let name = path.last().map(|s| s.as_str()).unwrap_or("");
                if let Some(sub) = subst.get(name) {
                    return sub.clone();
                }
                match name {
                    "Int" | "Int64" | "I64" => CgTy::I64,
                    "Int32" | "I32" => CgTy::I32,
                    "Char" => CgTy::Char,
                    "Int16" | "I16" => CgTy::I16,
                    "Int8" | "I8" => CgTy::I8,
                    "UInt" | "UInt64" | "U64" | "Size" | "USize" => CgTy::U64,
                    "UInt32" | "U32" => CgTy::U32,
                    "UInt16" | "U16" => CgTy::U16,
                    "UInt8" | "U8" | "Byte" => CgTy::U8,
                    "Float" | "Float64" | "F64" => CgTy::F64,
                    "Float32" | "F32" => CgTy::F32,
                    "Bool" => CgTy::I1,
                    "Unit" | "Void" => CgTy::Void,
                    "String" | "Path" => CgTy::DmString,
                    "Str" => CgTy::DmStr,
                    "CStr" | "RawPtr" | "Ptr" => CgTy::RawPtr,
                    "StringBuf" => CgTy::DmStringBuf,
                    "Bytes" | "Slice" => CgTy::DmBytes,
                    "Region" | "Arena" => CgTy::DmRegion,
                    "Array" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        CgTy::DmArray(Box::new(inner))
                    }
                    "FixedArray" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::U8);
                        let len = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::ConstExpr(e) => self.eval_const_i64(e).map(|v| v as usize),
                                _ => None,
                            })
                            .unwrap_or(1);
                        CgTy::FixedArray(Box::new(inner), len)
                    }
                    "Pool" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        CgTy::DmPool(Box::new(inner))
                    }
                    "Handle" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        CgTy::DmHandle(Box::new(inner))
                    }
                    "Option" => {
                        let inner = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        CgTy::Option(Box::new(inner))
                    }
                    "Result" => {
                        let ok = args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        let err = args
                            .get(1)
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        CgTy::Result(Box::new(ok), Box::new(err))
                    }
                    _ => {
                        if let Some(alias) = self.type_aliases.get(name) {
                            alias.clone()
                        } else if self.generic_structs.contains_key(name) {
                            let mangled =
                                self.instantiate_struct_from_type_args(name, args, subst);
                            CgTy::Struct(mangled)
                        } else if self.structs.contains_key(name) {
                            CgTy::Struct(name.to_string())
                        } else if self.payload_enums.contains_key(name) {
                            CgTy::PayloadEnum(name.to_string())
                        } else if self.enums.contains_key(name) {
                            CgTy::Enum(name.to_string())
                        } else {
                            CgTy::I64
                        }
                    }
                }
            }
            TypeKind::Optional(inner) => CgTy::Option(Box::new(self.lower_type(inner, subst))),
            TypeKind::Tuple(elems) => {
                CgTy::Tuple(elems.iter().map(|t| self.lower_type(t, subst)).collect())
            }
            TypeKind::Mut(inner) | TypeKind::Any(inner) => self.lower_type(inner, subst),
            TypeKind::Sum(_) => CgTy::I64,
            TypeKind::Fn { params, ret } => CgTy::Fn {
                params: params.iter().map(|t| self.lower_type(t, subst)).collect(),
                ret: Box::new(self.lower_type(ret, subst)),
            },
        }
    }

    fn emit_item_in_module(
        &mut self,
        item: &Item,
        mod_name: &str,
        is_imported: bool,
    ) -> Result<(), Vec<Diagnostic>> {
        match &item.kind {
            ItemKind::Fn(f) => {
                if !Self::fn_has_yield(f)
                    && !self.fn_has_trait_param(f)
                    && f.generics.is_empty()
                    && f.body.is_some()
                {
                    let ov = if is_imported && f.name != "main" {
                        Some(format!(
                            "dm_mod_{}__{}",
                            sanitize_sym(mod_name),
                            sanitize_sym(&f.name)
                        ))
                    } else {
                        None
                    };
                    self.emit_fn_decl(f, None, ov.as_deref(), &HashMap::new())?;
                }
            }
            ItemKind::Impl(im) => {
                let raw_target = self.type_ident(&im.target_ty);
                let target = Self::canonical_builtin_target(&raw_target).to_string();
                if !im.generics.is_empty()
                    || self.generic_structs.contains_key(&target)
                    || (!self.structs.contains_key(&target)
                        && !self.enums.contains_key(&target)
                        && !self.payload_enums.contains_key(&target)
                        && !Self::is_builtin_impl_target(&target))
                {
                    return Ok(());
                }
                for m in &im.methods {
                    if m.body.is_some() && !Self::fn_has_yield(m) {
                        let sym = format!("dm_{target}__{}", sanitize_sym(&m.name));
                        if self.monomorphized.insert(sym) {
                            self.emit_fn_decl(m, Some(&target), None, &HashMap::new())?;
                        }
                    }
                }
                // Emit non-overridden non-yielding default trait methods
                if let Some(ref tr_ty) = im.trait_ty {
                    if im.via.is_none() {
                        let tr_name = self.type_ident(tr_ty);
                        if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                            let tr_subst =
                                self.compute_trait_subst(&tr_decl, tr_ty, &HashMap::new());
                            let saved_mod = self.current_module.clone();
                            if let Some(tmod) = self.trait_modules.get(&tr_name).cloned() {
                                self.current_module = tmod;
                            }
                            for dm in &tr_decl.methods {
                                if dm.body.is_none() || Self::fn_has_yield(dm) {
                                    continue;
                                }
                                if im.methods.iter().any(|m| m.name == dm.name) {
                                    continue;
                                }
                                let sym = format!("dm_{target}__{}", sanitize_sym(&dm.name));
                                if self.monomorphized.insert(sym) {
                                    self.emit_fn_decl(dm, Some(&target), None, &tr_subst)?;
                                }
                            }
                            self.current_module = saved_mod;
                        }
                    }
                }
                // Synthesize `impl Trait for Struct via @field` forwarding methods!
                if let (Some(tr_ty), Some(ImplVia::Field(field_name))) = (&im.trait_ty, &im.via) {
                    let tr_name = self.type_ident(tr_ty);
                    if let Some(tr_decl) = self.traits.get(&tr_name).cloned() {
                        for tm in &tr_decl.methods {
                            self.emit_delegated_method(&target, &tm.name, field_name)?;
                        }
                    }
                }
                // Synthesize `delegate :m1, :m2 to: @field` forwarding methods!
                for d in &im.delegates {
                    for mname in &d.methods {
                        self.emit_delegated_method(&target, mname, &d.target_field)?;
                    }
                }
            }
            ItemKind::Extend(ex) => {
                let raw_target = self.type_ident(&ex.target_ty);
                let target = Self::canonical_builtin_target(&raw_target).to_string();
                if self.generic_structs.contains_key(&target)
                    || (!self.structs.contains_key(&target)
                        && !self.enums.contains_key(&target)
                        && !self.payload_enums.contains_key(&target)
                        && !Self::is_builtin_impl_target(&target))
                {
                    return Ok(());
                }
                for m in &ex.methods {
                    if m.body.is_some() && !Self::fn_has_yield(m) {
                        let sym = format!("dm_{target}__{}", sanitize_sym(&m.name));
                        if self.monomorphized.insert(sym) {
                            self.emit_fn_decl(m, Some(&target), None, &HashMap::new())?;
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn emit_delegated_method(
        &mut self,
        owner: &str,
        method_name: &str,
        field_name: &str,
    ) -> Result<(), Vec<Diagnostic>> {
        let Some(layout) = self.structs.get(owner).cloned() else {
            return Ok(());
        };
        let Some((fidx, (_, CgTy::Struct(field_ty)))) = layout
            .fields
            .iter()
            .enumerate()
            .find(|(_, (n, _))| n == field_name)
        else {
            return Ok(());
        };
        let Some(target_meta) = self
            .method_metas
            .get(&(field_ty.clone(), method_name.to_string()))
            .cloned()
        else {
            return Ok(());
        };

        let wrapper_name = format!("dm_{owner}__{}", sanitize_sym(method_name));
        let mut sig_params = Vec::new();
        let mut call_args = Vec::new();

        if target_meta.ret.is_aggregate() {
            if self.opts.opt_level != OptLevel::O0 {
                sig_params.push("ptr noalias nonnull %_ret".to_string());
            } else {
                sig_params.push("ptr %_ret".to_string());
            }
            call_args.push("ptr %_ret".to_string());
        }
        sig_params.push("ptr %self".to_string());
        call_args.push("ptr %field_ptr".to_string());

        for (i, (mode, _, pty)) in target_meta.params.iter().enumerate() {
            let pname = format!("%p{i}");
            if pty.is_aggregate() || *mode == ParamMode::Mut {
                sig_params.push(format!("ptr {pname}"));
                call_args.push(format!("ptr {pname}"));
            } else {
                let lt = pty.llvm_name(self.opts.target);
                sig_params.push(format!("{lt} {pname}"));
                call_args.push(format!("{lt} {pname}"));
            }
        }

        let ret_ll = if target_meta.ret.is_aggregate() {
            "void".to_string()
        } else {
            target_meta.ret.llvm_name(self.opts.target)
        };

        let linkage = if self.opts.opt_level != OptLevel::O0 && self.fn_metas.contains_key("main") {
            "internal "
        } else {
            ""
        };
        let attrs = if self.opts.opt_level != OptLevel::O0 && !self.opts.opt_level.is_size() {
            "#0 inlinehint"
        } else {
            "#0"
        };

        writeln!(
            self.body_ir,
            "\ndefine {linkage}{ret_ll} @{wrapper_name}({}) {attrs} {{",
            sig_params.join(", ")
        )
        .unwrap();
        writeln!(self.body_ir, "entry:").unwrap();
        writeln!(
            self.body_ir,
            "  %field_ptr = getelementptr inbounds %struct.{owner}, ptr %self, i32 0, i32 {fidx}"
        )
        .unwrap();
        if ret_ll == "void" {
            writeln!(
                self.body_ir,
                "  call void @{}({})",
                target_meta.llvm_name,
                call_args.join(", ")
            )
            .unwrap();
            writeln!(self.body_ir, "  ret void").unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  %res = call {ret_ll} @{}({})",
                target_meta.llvm_name,
                call_args.join(", ")
            )
            .unwrap();
            writeln!(self.body_ir, "  ret {ret_ll} %res").unwrap();
        }
        writeln!(self.body_ir, "}}").unwrap();
        Ok(())
    }

    fn cgty_to_assume_base_ty(ty: &CgTy) -> AssumeBaseTy {
        match ty {
            CgTy::Struct(name) => AssumeBaseTy::Struct(name.clone()),
            CgTy::DmArray(_)
            | CgTy::FixedArray(_, _)
            | CgTy::DmStr
            | CgTy::DmString
            | CgTy::DmBytes
            | CgTy::DmStringBuf => AssumeBaseTy::AggregateWithLen,
            _ => AssumeBaseTy::Other,
        }
    }

    /// Returns `Some((size, align))` ONLY when the exact C/LLVM layout of `ty` is known
    /// (with `size > 0` and power-of-two `align >= 1`), NEVER falling back to guessed sizes!
    fn exact_byte_size_and_align(&self, ty: &CgTy) -> Option<(usize, usize)> {
        let p = self.opts.target.ptr_bytes();
        let (sz, al) = match ty {
            CgTy::Void => return None,
            CgTy::I1 | CgTy::I8 | CgTy::U8 => (1, 1),
            CgTy::I16 | CgTy::U16 => (2, 2),
            CgTy::I32 | CgTy::U32 | CgTy::Char | CgTy::F32 | CgTy::Enum(_) => (4, 4),
            CgTy::I64 | CgTy::U64 | CgTy::F64 => {
                let a = if self.opts.target == TargetArch::X86 { 4 } else { 8 };
                (8, a)
            }
            CgTy::RawPtr | CgTy::Fn { .. } | CgTy::DmRegion | CgTy::TaskScope => (p, p),
            CgTy::TaskHandle(_) => (p * 2, p),
            CgTy::DmString | CgTy::DmStringBuf => (p * 3, p),
            CgTy::DmStr | CgTy::DmBytes => (p * 2, p),
            CgTy::DmArray(_) => (p * 4, p),
            CgTy::DmPool(_) => (p * 5, p),
            CgTy::DmHandle(_) => (8, 4),
            CgTy::Struct(name) => {
                let layout = self.structs.get(name)?;
                (layout.size, layout.align)
            }
            CgTy::PayloadEnum(name) => {
                let layout = self.payload_enums.get(name)?;
                (layout.total_size, layout.total_align)
            }
            CgTy::FixedArray(elem, n) => {
                if *n == 0 {
                    return None;
                }
                let (es, ea) = if matches!(elem.as_ref(), CgTy::Void) {
                    (1, 1)
                } else {
                    self.exact_byte_size_and_align(elem)?
                };
                (es.checked_mul(*n)?, ea)
            }
            CgTy::Option(inner) => {
                let (s, a) = if matches!(inner.as_ref(), CgTy::Void) {
                    (1, 1)
                } else {
                    self.exact_byte_size_and_align(inner)?
                };
                let off = (1 + a - 1) & !(a - 1);
                (((off + s) + a - 1) & !(a - 1), a)
            }
            CgTy::Result(ok, err) => {
                let (ok_s, ok_a) = if matches!(ok.as_ref(), CgTy::Void) {
                    (1, 1)
                } else {
                    self.exact_byte_size_and_align(ok)?
                };
                let (err_s, err_a) = if matches!(err.as_ref(), CgTy::Void) {
                    (1, 1)
                } else {
                    self.exact_byte_size_and_align(err)?
                };
                let max_a = ok_a.max(err_a).max(1);
                let off1 = (1 + ok_a - 1) & !(ok_a - 1);
                let off2 = (off1 + ok_s + err_a - 1) & !(err_a - 1);
                (((off2 + err_s) + max_a - 1) & !(max_a - 1), max_a)
            }
            CgTy::Tuple(elems) => {
                let mut offset = 0usize;
                let mut max_align = 1usize;
                for e in elems {
                    let (s, a) = if matches!(e, CgTy::Void) {
                        (1, 1)
                    } else {
                        self.exact_byte_size_and_align(e)?
                    };
                    offset = (offset + a - 1) & !(a - 1);
                    offset += s;
                    max_align = max_align.max(a);
                }
                if offset == 0 {
                    (1, 1)
                } else {
                    ((offset + max_align - 1) & !(max_align - 1), max_align)
                }
            }
        };
        if sz > 0 && al >= 1 && al.is_power_of_two() {
            Some((sz, al))
        } else {
            None
        }
    }

    fn ptr_deref_align_attrs(&self, ty: &CgTy) -> String {
        if let Some((sz, al)) = self.exact_byte_size_and_align(ty) {
            format!("nonnull dereferenceable({sz}) align {al}")
        } else {
            "nonnull".to_string()
        }
    }

    fn emit_assume_i1(&mut self, val: &Val) {
        let ci1 = self.coerce_to_i1(val);
        writeln!(self.body_ir, "  call void @llvm.assume(i1 {})", ci1.reg).unwrap();
        self.stats.assumes_emitted += 1;
    }

    fn emit_callee_ensures_assumes(
        &mut self,
        fact: &CalleeEnsuresFact,
        ret_val: &Val,
        param_vals: &[(ParamMode, String, Val)],
    ) {
        if self.opts.runtime_contracts
            || self.opts.opt_level.llvm_numeric() < 2
            || fact.ensures_exprs.is_empty()
        {
            return;
        }

        let mut tmp_ctx = FnEmitCtx {
            fn_name: String::new(),
            llvm_name: String::new(),
            is_tail_recursive: false,
            is_verified: false,
            in_trusted_block: false,
            immutable_param_bounds: HashMap::new(),
            owner: None,
            ret_ty: ret_val.ty.clone(),
            ret_binding: fact.ret_binding.clone(),
            locals: HashMap::new(),
            old_snapshots: HashMap::new(),
            contracts: Vec::new(),
            defers: Vec::new(),
            drop_scopes: vec![Vec::new()],
            task_scopes: Vec::new(),
            loop_stack: Vec::new(),
            yield_stack: Vec::new(),
            inline_ret_stack: Vec::new(),
            narrowed_option_origins: HashMap::new(),
            terminated: false,
            subst: HashMap::new(),
            expected_ty: None,
        };

        if !matches!(ret_val.ty, CgTy::Void) {
            let rslot = if ret_val.ty.is_aggregate() {
                LocalSlot {
                    ptr: ret_val.reg.clone(),
                    ty: ret_val.ty.clone(),
                }
            } else {
                self.store_to_slot(ret_val)
            };
            tmp_ctx
                .locals
                .insert(fact.ret_binding.clone(), rslot.clone());
            tmp_ctx.locals.insert("result".to_string(), rslot);
        }

        for (mode, pname, aval) in param_vals {
            if *mode == ParamMode::Mut {
                continue;
            }
            if matches!(aval.ty, CgTy::Void) {
                continue;
            }
            let slot = if aval.ty.is_aggregate() {
                LocalSlot {
                    ptr: aval.reg.clone(),
                    ty: aval.ty.clone(),
                }
            } else {
                self.store_to_slot(aval)
            };
            tmp_ctx.locals.insert(pname.clone(), slot);
        }

        let allowed_types: HashMap<String, AssumeBaseTy> = tmp_ctx
            .locals
            .iter()
            .map(|(k, s)| (k.clone(), Self::cgty_to_assume_base_ty(&s.ty)))
            .collect();
        let const_names: HashSet<String> = self.consts.keys().cloned().collect();

        for expr in &fact.ensures_exprs {
            if is_safe_assume_expr(
                expr,
                &allowed_types,
                &self.analysis.struct_field_types,
                &const_names,
                &self.analysis.spec_fns,
            ) {
                let v = self.emit_expr(expr, &mut tmp_ctx);
                if !tmp_ctx.terminated {
                    self.emit_assume_i1(&v);
                    self.stats.callee_ensures_assumed += 1;
                }
            }
        }
    }

    fn emit_fn_decl(
        &mut self,
        f: &FnDecl,
        owner: Option<&str>,
        override_name: Option<&str>,
        subst: &HashMap<String, CgTy>,
    ) -> Result<(), Vec<Diagnostic>> {
        let meta = self.build_fn_meta(f, owner, override_name, subst);
        let ret_is_agg = meta.ret.is_aggregate();
        let fn_key = owner
            .map(|o| format!("{o}::{}", f.name))
            .unwrap_or_else(|| f.name.clone());
        // Soundness guard (UB #5): monomorphized generic functions/methods MUST NOT inherit
        // uninstantiated `FnOptInfo` (`nofree`, `memory(none)`, `nosync`, `willreturn`, `readonly`).
        let is_generic_or_mono = !subst.is_empty()
            || !f.generics.is_empty()
            || self.fn_has_trait_param(f)
            || owner.is_some_and(|o| self.struct_generics_origin.contains_key(o));
        let opt_info: Option<FnOptInfo> = if is_generic_or_mono {
            None
        } else {
            self.analysis.fn_info.get(&fn_key).cloned()
        };
        let opt_enabled = self.opts.opt_level != OptLevel::O0;
        let is_verified = f.modifiers.is_verified && f.modifiers.trusted_reason.is_none();
        let allow_verified_opts = !is_generic_or_mono
            && is_verified
            && !self.opts.runtime_contracts
            && self.opts.opt_level.llvm_numeric() >= 2;

        let ret_ll = if ret_is_agg {
            "void".to_string()
        } else if matches!(meta.ret, CgTy::Void) {
            "void".to_string()
        } else {
            let base_ll = meta.ret.llvm_name(self.opts.target);
            if opt_enabled {
                let mut ret_prefix = String::from("noundef ");
                if allow_verified_opts && meta.ret.is_int() {
                    if let Some((bits, lo, hi)) = opt_info
                        .as_ref()
                        .and_then(|i| i.ret_bound.as_ref())
                        .and_then(|b| b.to_llvm_range())
                    {
                        if bits == meta.ret.int_bits() {
                            write!(ret_prefix, "range(i{bits} {lo}, {hi}) ").unwrap();
                            self.stats.range_attrs_emitted += 1;
                        }
                    }
                }
                format!("{ret_prefix}{base_ll}")
            } else {
                base_ll
            }
        };

        let has_rt_contracts = self.opts.runtime_contracts && !f.contracts.is_empty();
        let self_nonnull = opt_info.as_ref().is_some_and(|i| i.self_nonnull);

        let mut sig_parts = Vec::new();
        if ret_is_agg {
            if opt_enabled {
                let da = self.ptr_deref_align_attrs(&meta.ret);
                sig_parts.push(format!("ptr noalias noundef {da} %_ret"));
                self.stats.deref_nonnull_params += 1;
            } else {
                sig_parts.push("ptr %_ret".to_string());
            }
        }
        if let Some(o) = owner {
            if opt_enabled {
                if self_nonnull {
                    let sty = self.owner_cgty(o);
                    let da = self.ptr_deref_align_attrs(&sty);
                    let ro = if !has_rt_contracts
                        && opt_info
                            .as_ref()
                            .is_some_and(|i| i.purity == Purity::ReadOnly)
                    {
                        " readonly"
                    } else {
                        ""
                    };
                    sig_parts.push(format!("ptr{ro} noundef {da} %self"));
                    self.stats.deref_nonnull_params += 1;
                } else {
                    sig_parts.push("ptr noundef %self".to_string());
                }
            } else {
                sig_parts.push("ptr %self".to_string());
            }
        }
        for (mode, pname, pty) in &meta.params {
            if pty.is_aggregate() || *mode == ParamMode::Mut {
                if opt_enabled {
                    let mut attrs = Vec::new();
                    if *mode == ParamMode::Mut
                        && opt_info
                            .as_ref()
                            .is_some_and(|i| i.noalias_mut_params.contains(pname))
                    {
                        attrs.push("noalias".to_string());
                    } else if *mode == ParamMode::Borrow
                        && pty.is_aggregate()
                        && opt_info
                            .as_ref()
                            .is_some_and(|i| i.readonly_params.contains(pname))
                    {
                        attrs.push("readonly".to_string());
                    }
                    attrs.push("noundef".to_string());
                    attrs.push(self.ptr_deref_align_attrs(pty));
                    self.stats.deref_nonnull_params += 1;
                    sig_parts.push(format!("ptr {} %arg_{pname}", attrs.join(" ")));
                } else {
                    sig_parts.push(format!("ptr %arg_{pname}"));
                }
            } else if opt_enabled {
                let mut pattrs = String::from("noundef");
                if allow_verified_opts && pty.is_int() {
                    if let Some((bits, lo, hi)) = opt_info
                        .as_ref()
                        .and_then(|i| i.param_bounds.get(pname))
                        .and_then(|b| b.to_llvm_range())
                    {
                        if bits == pty.int_bits() {
                            write!(pattrs, " range(i{bits} {lo}, {hi})").unwrap();
                            self.stats.range_attrs_emitted += 1;
                        }
                    }
                }
                sig_parts.push(format!(
                    "{} {pattrs} %arg_{pname}",
                    pty.llvm_name(self.opts.target)
                ));
            } else {
                sig_parts.push(format!("{} %arg_{pname}", pty.llvm_name(self.opts.target)));
            }
        }

        let linkage = if opt_enabled && self.fn_metas.contains_key("main") {
            "internal "
        } else {
            ""
        };
        let mut fn_attrs: Vec<&str> = vec!["#0"];
        if opt_enabled {
            if let Some(ref info) = opt_info {
                if info.will_return && !has_rt_contracts {
                    fn_attrs.push("willreturn");
                }
                if info.is_nofree && !has_rt_contracts {
                    fn_attrs.push("nofree");
                }
                if info.is_nosync && !has_rt_contracts {
                    fn_attrs.push("nosync");
                }
                if !has_rt_contracts {
                    match info.purity {
                        Purity::Pure => {
                            if ret_is_agg {
                                fn_attrs.push("memory(argmem: write)");
                            } else {
                                fn_attrs.push("memory(none)");
                            }
                        }
                        Purity::ReadOnly => {
                            if ret_is_agg {
                                fn_attrs.push("memory(read, argmem: readwrite)");
                            } else {
                                fn_attrs.push("memory(read)");
                            }
                        }
                        Purity::Impure => {}
                    }
                }
                if !self.opts.opt_level.is_size() {
                    match info.inline_hint {
                        InlineHint::AlwaysInline => fn_attrs.push("alwaysinline"),
                        InlineHint::InlineHint => fn_attrs.push("inlinehint"),
                        InlineHint::Cold => fn_attrs.push("cold"),
                        InlineHint::Normal => {}
                    }
                }
            }
        }

        writeln!(
            self.body_ir,
            "\ndefine {linkage}{ret_ll} @{}({}) {} {{",
            meta.llvm_name,
            sig_parts.join(", "),
            fn_attrs.join(" ")
        )
        .unwrap();
        writeln!(self.body_ir, "entry:").unwrap();
        self.entry_allocas.clear();
        let saved_body = std::mem::take(&mut self.body_ir);

        let immutable_param_bounds = if allow_verified_opts {
            if let Some(ref info) = opt_info {
                let mut m = info.param_bounds.clone();
                for (mode, pname, _) in &meta.params {
                    if *mode == ParamMode::Mut {
                        m.remove(pname);
                    }
                }
                for mp in &info.mutated_params {
                    m.remove(mp);
                }
                m
            } else {
                HashMap::new()
            }
        } else {
            HashMap::new()
        };

        let mut fctx = FnEmitCtx {
            fn_name: f.name.clone(),
            llvm_name: meta.llvm_name.clone(),
            is_tail_recursive: opt_info.as_ref().is_some_and(|i| i.tail_recursive),
            is_verified,
            in_trusted_block: false,
            immutable_param_bounds,
            owner: owner.map(|s| s.to_string()),
            ret_ty: meta.ret.clone(),
            ret_binding: f
                .ret
                .as_ref()
                .and_then(|r| r.binding.clone())
                .unwrap_or_else(|| "result".to_string()),
            locals: HashMap::new(),
            old_snapshots: HashMap::new(),
            contracts: f.contracts.clone(),
            defers: Vec::new(),
            drop_scopes: vec![Vec::new()],
            task_scopes: Vec::new(),
            loop_stack: Vec::new(),
            yield_stack: Vec::new(),
            inline_ret_stack: Vec::new(),
            narrowed_option_origins: HashMap::new(),
            terminated: false,
            subst: {
                let mut s = subst.clone();
                if let Some(o) = owner {
                    s.entry("Self".to_string())
                        .or_insert_with(|| self.owner_cgty(o));
                }
                s
            },
            expected_ty: None,
        };

        // Bind `self` inside impl methods (works for both structs AND primitive/builtin trait impls!)
        if let Some(o) = owner {
            let sty = self.owner_cgty(o);
            fctx.locals.insert(
                "self".to_string(),
                LocalSlot {
                    ptr: "%self".to_string(),
                    ty: sty,
                },
            );
        }

        // Bind parameters into local slots
        for (mode, pname, pty) in &meta.params {
            if pty.is_aggregate() || *mode == ParamMode::Mut {
                let slot = LocalSlot {
                    ptr: format!("%arg_{pname}"),
                    ty: pty.clone(),
                };
                if *mode == ParamMode::Take {
                    self.register_owned_local(pname, &slot, &mut fctx);
                }
                fctx.locals.insert(pname.clone(), slot);
            } else {
                let slot = self.fresh_tmp();
                let lt = pty.llvm_name(self.opts.target);
                writeln!(self.entry_allocas, "  {slot} = alloca {lt}").unwrap();
                writeln!(self.body_ir, "  store {lt} %arg_{pname}, ptr {slot}").unwrap();
                fctx.locals.insert(
                    pname.clone(),
                    LocalSlot {
                        ptr: slot,
                        ty: pty.clone(),
                    },
                );
            }
        }

        // Emit runtime `requires` checks & capture `old(...)` snapshots, OR emit
        // sound `@llvm.assume` hints from formally verified `requires`, named `where`
        // refinements, and struct `invariant`s when `!runtime_contracts` at O2+!
        if self.opts.runtime_contracts && !f.contracts.is_empty() {
            for c in &f.contracts {
                if matches!(c.kind, ContractKind::Requires) {
                    let v = self.emit_expr(&c.expr, &mut fctx);
                    self.emit_contract_assert("requires", &f.name, &v);
                }
                if matches!(c.kind, ContractKind::Ensures) {
                    self.capture_old_exprs(&c.expr, &mut fctx);
                }
            }
        } else if allow_verified_opts {
            let const_names: HashSet<String> = self.consts.keys().cloned().collect();
            let mut allowed_types: HashMap<String, AssumeBaseTy> = meta
                .params
                .iter()
                .map(|(_, n, t)| (n.clone(), Self::cgty_to_assume_base_ty(t)))
                .collect();
            if let Some(o) = owner {
                if self_nonnull {
                    let sty = self.owner_cgty(o);
                    allowed_types.insert("self".to_string(), Self::cgty_to_assume_base_ty(&sty));
                }
            }

            // (a) Verified `requires` clauses on both functions and impl/extend methods.
            for c in &f.contracts {
                if matches!(c.kind, ContractKind::Requires) {
                    for part in split_conjunctions(&c.expr) {
                        if is_safe_assume_expr(
                            part,
                            &allowed_types,
                            &self.analysis.struct_field_types,
                            &const_names,
                            &self.analysis.spec_fns,
                        ) {
                            let v = self.emit_expr(part, &mut fctx);
                            self.emit_assume_i1(&v);
                        }
                    }
                }
            }

            // (b) Named parameter `where` refinements (e.g. `PositiveU64`, `BasisPoints`, `NonZeroI64`).
            if let Some(ref info) = opt_info {
                for (_, ref_expr) in &info.param_refinements {
                    if is_safe_assume_expr(
                        ref_expr,
                        &allowed_types,
                        &self.analysis.struct_field_types,
                        &const_names,
                        &self.analysis.spec_fns,
                    ) {
                        let v = self.emit_expr(ref_expr, &mut fctx);
                        self.emit_assume_i1(&v);
                        self.stats.refinements_assumed += 1;
                    }
                }
            }

            // (c) Struct `invariant`s on `self` for verified instance methods (ONLY when `self_nonnull`!).
            if let Some(o) = owner {
                if self_nonnull {
                    if let Some(invs) = self.analysis.struct_invariants.get(o).cloned() {
                        for inv in &invs {
                            if is_safe_assume_expr(
                                inv,
                                &allowed_types,
                                &self.analysis.struct_field_types,
                                &const_names,
                                &self.analysis.spec_fns,
                            ) {
                                let v = self.emit_expr(inv, &mut fctx);
                                self.emit_assume_i1(&v);
                                self.stats.struct_invariants_assumed += 1;
                            }
                        }
                    }
                }
            }

            // (d) Struct `invariant`s on struct parameters of verified functions/methods.
            for (_, pname, pty) in &meta.params {
                if let CgTy::Struct(sname) = pty {
                    if let Some(invs) = self.analysis.struct_invariants.get(sname).cloned() {
                        let mut param_allowed = HashMap::new();
                        param_allowed.insert(pname.clone(), AssumeBaseTy::Struct(sname.clone()));
                        for inv in &invs {
                            let rewritten = rewrite_self_to_ident(inv, pname);
                            if is_safe_assume_expr(
                                &rewritten,
                                &param_allowed,
                                &self.analysis.struct_field_types,
                                &const_names,
                                &self.analysis.spec_fns,
                            ) {
                                let v = self.emit_expr(&rewritten, &mut fctx);
                                self.emit_assume_i1(&v);
                                self.stats.struct_invariants_assumed += 1;
                            }
                        }
                    }
                }
            }
        }

        if let Some(body) = &f.body {
            match body {
                FnBody::Expr(expr) => {
                    fctx.expected_ty = Some(fctx.ret_ty.clone());
                    let v = self.emit_expr(expr, &mut fctx);
                    fctx.expected_ty = None;
                    self.mark_expr_escaped(expr, &mut fctx);
                    self.emit_return_val(Some(v), &mut fctx);
                }
                FnBody::Block(stmts) => {
                    let len = stmts.len();
                    for (idx, stmt) in stmts.iter().enumerate() {
                        if fctx.terminated {
                            break;
                        }
                        let is_tail = idx + 1 == len;
                        if is_tail && !matches!(fctx.ret_ty, CgTy::Void) {
                            if let StmtKind::Expr(e) = &stmt.kind {
                                fctx.expected_ty = Some(fctx.ret_ty.clone());
                                let v = self.emit_expr(e, &mut fctx);
                                fctx.expected_ty = None;
                                self.mark_expr_escaped(e, &mut fctx);
                                self.emit_return_val(Some(v), &mut fctx);
                                continue;
                            }
                        }
                        self.emit_stmt(stmt, &mut fctx);
                    }
                    if !fctx.terminated {
                        if matches!(fctx.ret_ty, CgTy::Void) {
                            self.emit_return_val(None, &mut fctx);
                        } else {
                            let def = self.zero_val(&fctx.ret_ty);
                            self.emit_return_val(Some(def), &mut fctx);
                        }
                    }
                }
            }
        }

        let fn_body = std::mem::replace(&mut self.body_ir, saved_body);
        self.body_ir.push_str(&self.entry_allocas);
        self.body_ir.push_str(&fn_body);
        writeln!(self.body_ir, "}}").unwrap();
        Ok(())
    }

    fn capture_old_exprs(&mut self, expr: &Expr, fctx: &mut FnEmitCtx) {
        match &expr.kind {
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::Ident(n) = &callee.kind {
                    if n == "old" && args.len() == 1 {
                        let key = format!("{:?}", args[0].value.kind);
                        if !fctx.old_snapshots.contains_key(&key) {
                            let val = self.emit_expr(&args[0].value, fctx);
                            fctx.old_snapshots.insert(key, val);
                        }
                        return;
                    }
                }
                for a in args {
                    self.capture_old_exprs(&a.value, fctx);
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.capture_old_exprs(left, fctx);
                self.capture_old_exprs(right, fctx);
            }
            ExprKind::Unary { expr: inner, .. } => self.capture_old_exprs(inner, fctx),
            _ => {}
        }
    }

    fn emit_contract_assert(&mut self, kind: &str, fn_name: &str, cond: &Val) {
        let cond_i1 = self.coerce_to_i1(cond);
        let ok_lbl = self.fresh_lbl("contract_ok");
        let fail_lbl = self.fresh_lbl("contract_fail");
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{ok_lbl}, label %{fail_lbl}",
            cond_i1.reg
        )
        .unwrap();
        writeln!(self.body_ir, "{fail_lbl}:").unwrap();
        let (k_sym, _) = self.intern_cstring(kind);
        let (f_sym, _) = self.intern_cstring(fn_name);
        let (m_sym, _) = self.intern_cstring("contract condition evaluated to false");
        writeln!(
            self.body_ir,
            "  call void @dm_contract_fail(ptr {k_sym}, ptr {f_sym}, ptr {m_sym})"
        )
        .unwrap();
        writeln!(self.body_ir, "  unreachable").unwrap();
        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
    }

    fn is_droppable(&mut self, ty: &CgTy) -> bool {
        let mut visiting = HashSet::new();
        self.is_droppable_inner(ty, &mut visiting)
    }

    fn is_droppable_inner(&mut self, ty: &CgTy, visiting: &mut HashSet<String>) -> bool {
        match ty {
            CgTy::DmString | CgTy::DmStringBuf | CgTy::DmArray(_) | CgTy::DmPool(_) => true,
            CgTy::Struct(name) => {
                if !visiting.insert(name.clone()) {
                    return false;
                }
                let has_own_drop = if self.drop_impls.contains(name) {
                    let _ = self.ensure_generic_method(name, "drop!");
                    true
                } else {
                    false
                };
                let has_droppable_field = if let Some(layout) = self.structs.get(name).cloned() {
                    let mut any = false;
                    for (_, fty) in &layout.fields {
                        if self.is_droppable_inner(fty, visiting) {
                            any = true;
                        }
                    }
                    any
                } else {
                    false
                };
                visiting.remove(name);
                has_own_drop || has_droppable_field
            }
            CgTy::Option(inner) => self.is_droppable_inner(inner, visiting),
            CgTy::Result(ok, err) => {
                let d_ok = self.is_droppable_inner(ok, visiting);
                let d_err = self.is_droppable_inner(err, visiting);
                d_ok || d_err
            }
            CgTy::Tuple(elems) => {
                let mut any = false;
                for e in elems {
                    if self.is_droppable_inner(e, visiting) {
                        any = true;
                    }
                }
                any
            }
            CgTy::PayloadEnum(name) => {
                let key = format!("enum:{name}");
                if !visiting.insert(key.clone()) {
                    return false;
                }
                let any = if let Some(elayout) = self.payload_enums.get(name).cloned() {
                    let mut found = false;
                    for (_, ftys) in elayout.variants.values() {
                        for ft in ftys {
                            if self.is_droppable_inner(ft, visiting) {
                                found = true;
                            }
                        }
                    }
                    found
                } else {
                    false
                };
                visiting.remove(&key);
                any
            }
            CgTy::FixedArray(elem, n) => *n > 0 && self.is_droppable_inner(elem, visiting),
            _ => false,
        }
    }

    fn emit_drop_call(&mut self, ptr: &str, ty: &CgTy) {
        let mut visiting = HashSet::new();
        self.emit_drop_call_inner(ptr, ty, &mut visiting);
    }

    fn emit_drop_call_inner(&mut self, ptr: &str, ty: &CgTy, visiting: &mut HashSet<String>) {
        match ty {
            CgTy::DmString => {
                writeln!(self.body_ir, "  call void @dm_rt_string_drop(ptr {ptr})").unwrap();
            }
            CgTy::DmStringBuf => {
                writeln!(self.body_ir, "  call void @dm_strbuf_drop(ptr {ptr})").unwrap();
            }
            CgTy::DmArray(elem) => {
                if self.is_droppable_inner(elem, visiting) {
                    let sz = self.opts.target.size_ty();
                    let (data_ptr, len_val) = self.hoist_array_data_and_len(ptr);
                    let elem_slot_ll = elem.llvm_slot_name(self.opts.target);
                    let idx_ptr = self.fresh_tmp();
                    writeln!(self.entry_allocas, "  {idx_ptr} = alloca {sz}").unwrap();
                    writeln!(self.body_ir, "  store {sz} 0, ptr {idx_ptr}").unwrap();
                    let cond_lbl = self.fresh_lbl("arr_drop_c");
                    let body_lbl = self.fresh_lbl("arr_drop_b");
                    let done_lbl = self.fresh_lbl("arr_drop_d");
                    writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                    writeln!(self.body_ir, "{cond_lbl}:").unwrap();
                    let iv = self.fresh_tmp();
                    let cmp = self.fresh_tmp();
                    writeln!(self.body_ir, "  {iv} = load {sz}, ptr {idx_ptr}").unwrap();
                    writeln!(self.body_ir, "  {cmp} = icmp ult {sz} {iv}, {len_val}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {cmp}, label %{body_lbl}, label %{done_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{body_lbl}:").unwrap();
                    let egep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {egep} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {iv}"
                    )
                    .unwrap();
                    self.emit_drop_call_inner(&egep, elem, visiting);
                    let next = self.fresh_tmp();
                    writeln!(self.body_ir, "  {next} = add {sz} {iv}, 1").unwrap();
                    writeln!(self.body_ir, "  store {sz} {next}, ptr {idx_ptr}").unwrap();
                    writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                }
                writeln!(self.body_ir, "  call void @dm_array_free(ptr {ptr})").unwrap();
            }
            CgTy::DmPool(_) => {
                writeln!(self.body_ir, "  call void @dm_pool_free(ptr {ptr})").unwrap();
            }
            CgTy::Struct(name) => {
                if !visiting.insert(name.clone()) {
                    return;
                }
                if self.drop_impls.contains(name) {
                    if let Some(meta) = self
                        .method_metas
                        .get(&(name.clone(), "drop!".to_string()))
                        .cloned()
                        .or_else(|| self.ensure_generic_method(name, "drop!"))
                    {
                        writeln!(self.body_ir, "  call void @{}(ptr {ptr})", meta.llvm_name)
                            .unwrap();
                    }
                }
                if let Some(layout) = self.structs.get(name).cloned() {
                    for (idx, (_, fty)) in layout.fields.iter().enumerate().rev() {
                        if self.is_droppable_inner(fty, visiting) {
                            let fgep = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {fgep} = getelementptr inbounds %struct.{name}, ptr {ptr}, i32 0, i32 {idx}"
                            )
                            .unwrap();
                            self.emit_drop_call_inner(&fgep, fty, visiting);
                        }
                    }
                }
                visiting.remove(name);
            }
            CgTy::Option(inner) => {
                if self.is_droppable_inner(inner, visiting) {
                    let opt_ll = ty.llvm_name(self.opts.target);
                    let tag = self.load_tag_i8(&opt_ll, ptr);
                    let is_some = self.fresh_tmp();
                    let some_lbl = self.fresh_lbl("opt_drop_some");
                    let done_lbl = self.fresh_lbl("opt_drop_done");
                    writeln!(self.body_ir, "  {is_some} = icmp eq i8 {tag}, 1").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {is_some}, label %{some_lbl}, label %{done_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{some_lbl}:").unwrap();
                    let gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds {opt_ll}, ptr {ptr}, i32 0, i32 1"
                    )
                    .unwrap();
                    self.emit_drop_call_inner(&gep, inner, visiting);
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                }
            }
            CgTy::Result(ok, err) => {
                let ok_drop = self.is_droppable_inner(ok, visiting);
                let err_drop = self.is_droppable_inner(err, visiting);
                if ok_drop || err_drop {
                    let res_ll = ty.llvm_name(self.opts.target);
                    let tag = self.load_tag_i8(&res_ll, ptr);
                    let is_ok = self.fresh_tmp();
                    let ok_lbl = self.fresh_lbl("res_drop_ok");
                    let err_lbl = self.fresh_lbl("res_drop_err");
                    let done_lbl = self.fresh_lbl("res_drop_done");
                    writeln!(self.body_ir, "  {is_ok} = icmp eq i8 {tag}, 1").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {is_ok}, label %{ok_lbl}, label %{err_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    if ok_drop {
                        let gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {gep} = getelementptr inbounds {res_ll}, ptr {ptr}, i32 0, i32 1"
                        )
                        .unwrap();
                        self.emit_drop_call_inner(&gep, ok, visiting);
                    }
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{err_lbl}:").unwrap();
                    if err_drop {
                        let gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {gep} = getelementptr inbounds {res_ll}, ptr {ptr}, i32 0, i32 2"
                        )
                        .unwrap();
                        self.emit_drop_call_inner(&gep, err, visiting);
                    }
                    writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                }
            }
            CgTy::Tuple(elems) => {
                let tup_ll = ty.llvm_name(self.opts.target);
                for (idx, ety) in elems.iter().enumerate().rev() {
                    if self.is_droppable_inner(ety, visiting) {
                        let gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {gep} = getelementptr inbounds {tup_ll}, ptr {ptr}, i32 0, i32 {idx}"
                        )
                        .unwrap();
                        self.emit_drop_call_inner(&gep, ety, visiting);
                    }
                }
            }
            CgTy::PayloadEnum(name) => {
                let key = format!("enum:{name}");
                if !visiting.insert(key.clone()) {
                    return;
                }
                if let Some(elayout) = self.payload_enums.get(name).cloned() {
                    let mut droppable_variants: Vec<(i32, Vec<CgTy>)> = Vec::new();
                    for (vtag, ftys) in elayout.variants.values() {
                        if ftys.iter().any(|ft| self.is_droppable_inner(ft, visiting)) {
                            droppable_variants.push((*vtag, ftys.clone()));
                        }
                    }
                    droppable_variants.sort_by_key(|(tag, _)| *tag);
                    if !droppable_variants.is_empty() {
                        let tgep = self.fresh_tmp();
                        let tag = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {tgep} = getelementptr inbounds %enum.{name}, ptr {ptr}, i32 0, i32 0"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  {tag} = load i32, ptr {tgep}").unwrap();
                        let done_lbl = self.fresh_lbl("penum_drop_done");
                        for (vtag, ftys) in droppable_variants {
                            let match_lbl = self.fresh_lbl("penum_drop_arm");
                            let next_lbl = self.fresh_lbl("penum_drop_next");
                            let cmp = self.fresh_tmp();
                            writeln!(self.body_ir, "  {cmp} = icmp eq i32 {tag}, {vtag}").unwrap();
                            writeln!(
                                self.body_ir,
                                "  br i1 {cmp}, label %{match_lbl}, label %{next_lbl}"
                            )
                            .unwrap();
                            writeln!(self.body_ir, "{match_lbl}:").unwrap();
                            let tup_ty = CgTy::Tuple(ftys.clone());
                            let tup_slot = self.alloc_agg(&tup_ty);
                            let pgep = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {pgep} = getelementptr inbounds %enum.{name}, ptr {ptr}, i32 0, i32 1"
                            )
                            .unwrap();
                            self.emit_memcpy(&tup_slot.reg, &pgep, &tup_ty);
                            let tup_ll = tup_ty.llvm_name(self.opts.target);
                            for (idx, fty) in ftys.iter().enumerate().rev() {
                                if self.is_droppable_inner(fty, visiting) {
                                    let fgep = self.fresh_tmp();
                                    writeln!(
                                        self.body_ir,
                                        "  {fgep} = getelementptr inbounds {tup_ll}, ptr {}, i32 0, i32 {idx}",
                                        tup_slot.reg
                                    )
                                    .unwrap();
                                    self.emit_drop_call_inner(&fgep, fty, visiting);
                                }
                            }
                            writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                            writeln!(self.body_ir, "{next_lbl}:").unwrap();
                        }
                        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                        writeln!(self.body_ir, "{done_lbl}:").unwrap();
                    }
                }
                visiting.remove(&key);
            }
            CgTy::FixedArray(elem, n) => {
                if *n > 0 && self.is_droppable_inner(elem, visiting) {
                    let sz = self.opts.target.size_ty();
                    let fa_ll = ty.llvm_name(self.opts.target);
                    let idx_ptr = self.fresh_tmp();
                    writeln!(self.entry_allocas, "  {idx_ptr} = alloca {sz}").unwrap();
                    writeln!(self.body_ir, "  store {sz} 0, ptr {idx_ptr}").unwrap();
                    let cond_lbl = self.fresh_lbl("fa_drop_c");
                    let body_lbl = self.fresh_lbl("fa_drop_b");
                    let done_lbl = self.fresh_lbl("fa_drop_d");
                    writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                    writeln!(self.body_ir, "{cond_lbl}:").unwrap();
                    let iv = self.fresh_tmp();
                    let cmp = self.fresh_tmp();
                    writeln!(self.body_ir, "  {iv} = load {sz}, ptr {idx_ptr}").unwrap();
                    writeln!(self.body_ir, "  {cmp} = icmp ult {sz} {iv}, {n}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  br i1 {cmp}, label %{body_lbl}, label %{done_lbl}"
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{body_lbl}:").unwrap();
                    let egep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {egep} = getelementptr inbounds {fa_ll}, ptr {ptr}, {sz} 0, {sz} {iv}"
                    )
                    .unwrap();
                    self.emit_drop_call_inner(&egep, elem, visiting);
                    let next = self.fresh_tmp();
                    writeln!(self.body_ir, "  {next} = add {sz} {iv}, 1").unwrap();
                    writeln!(self.body_ir, "  store {sz} {next}, ptr {idx_ptr}").unwrap();
                    writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
                    writeln!(self.body_ir, "{done_lbl}:").unwrap();
                }
            }
            _ => {}
        }
    }

    fn emit_drop_var_if_live(&mut self, dv: &DropVar) {
        let alive = self.fresh_tmp();
        let do_lbl = self.fresh_lbl("drop_do");
        let skip_lbl = self.fresh_lbl("drop_skip");
        writeln!(self.body_ir, "  {alive} = load i1, ptr {}", dv.flag_ptr).unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {alive}, label %{do_lbl}, label %{skip_lbl}"
        )
        .unwrap();
        writeln!(self.body_ir, "{do_lbl}:").unwrap();
        writeln!(self.body_ir, "  store i1 false, ptr {}", dv.flag_ptr).unwrap();
        self.emit_drop_call(&dv.ptr, &dv.ty);
        writeln!(self.body_ir, "  br label %{skip_lbl}").unwrap();
        writeln!(self.body_ir, "{skip_lbl}:").unwrap();
    }

    fn emit_drop_scope_vars(&mut self, vars: &[DropVar]) {
        for dv in vars.iter().rev() {
            self.emit_drop_var_if_live(dv);
        }
    }

    fn emit_drop_all_scopes(&mut self, fctx: &FnEmitCtx) {
        for scope in fctx.drop_scopes.iter().rev() {
            self.emit_drop_scope_vars(scope);
        }
    }

    fn emit_drop_scopes_from(&mut self, fctx: &FnEmitCtx, start_depth: usize) {
        if start_depth < fctx.drop_scopes.len() {
            for scope in fctx.drop_scopes[start_depth..].iter().rev() {
                self.emit_drop_scope_vars(scope);
            }
        }
    }

    fn emit_auto_join_all_task_scopes(&mut self, fctx: &FnEmitCtx) {
        for scope in fctx.task_scopes.iter().rev() {
            for slot in scope.iter().rev() {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = load ptr, ptr {slot}").unwrap();
                writeln!(self.body_ir, "  call void @dm_task_join(ptr {t})").unwrap();
                writeln!(self.body_ir, "  store ptr null, ptr {slot}").unwrap();
            }
        }
    }

    fn register_owned_local(&mut self, name: &str, slot: &LocalSlot, fctx: &mut FnEmitCtx) {
        if !self.is_droppable(&slot.ty) {
            return;
        }
        let flag = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {flag} = alloca i1").unwrap();
        writeln!(self.entry_allocas, "  store i1 false, ptr {flag}").unwrap();
        writeln!(self.body_ir, "  store i1 true, ptr {flag}").unwrap();
        if let Some(scope) = fctx.drop_scopes.last_mut() {
            scope.push(DropVar {
                name: name.to_string(),
                ptr: slot.ptr.clone(),
                ty: slot.ty.clone(),
                flag_ptr: flag,
            });
        }
    }

    fn register_owned_local_in_fn_scope(
        &mut self,
        name: &str,
        slot: &LocalSlot,
        fctx: &mut FnEmitCtx,
    ) {
        if !self.is_droppable(&slot.ty) || slot.ptr.starts_with("%arg_") {
            return;
        }
        let flag = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {flag} = alloca i1").unwrap();
        writeln!(self.entry_allocas, "  store i1 false, ptr {flag}").unwrap();
        writeln!(self.body_ir, "  store i1 true, ptr {flag}").unwrap();
        if let Some(scope) = fctx.drop_scopes.first_mut() {
            scope.push(DropVar {
                name: name.to_string(),
                ptr: slot.ptr.clone(),
                ty: slot.ty.clone(),
                flag_ptr: flag,
            });
        }
    }

    fn find_drop_var(&self, name: &str, fctx: &FnEmitCtx) -> Option<DropVar> {
        for scope in fctx.drop_scopes.iter().rev() {
            if let Some(dv) = scope.iter().rev().find(|d| d.name == name) {
                return Some(dv.clone());
            }
        }
        None
    }

    fn mark_local_moved(&mut self, name: &str, fctx: &mut FnEmitCtx) {
        if let Some(dv) = self.find_drop_var(name, fctx) {
            writeln!(self.body_ir, "  store i1 false, ptr {}", dv.flag_ptr).unwrap();
        }
    }

    fn mark_ptr_moved(&mut self, ptr: &str, fctx: &mut FnEmitCtx) {
        for scope in fctx.drop_scopes.iter().rev() {
            for dv in scope.iter().rev() {
                if dv.ptr == ptr {
                    writeln!(self.body_ir, "  store i1 false, ptr {}", dv.flag_ptr).unwrap();
                    return;
                }
            }
        }
    }

    fn mark_expr_escaped(&mut self, expr: &Expr, fctx: &mut FnEmitCtx) {
        match &expr.kind {
            ExprKind::Ident(name) => self.mark_local_moved(name, fctx),
            ExprKind::Unary {
                op: UnaryOp::Take | UnaryOp::Try,
                expr: inner,
            } => self.mark_expr_escaped(inner, fctx),
            ExprKind::Spread(inner) => self.mark_expr_escaped(inner, fctx),
            ExprKind::Tuple(elems) | ExprKind::ArrayLit(elems) => {
                for e in elems {
                    self.mark_expr_escaped(e, fctx);
                }
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if matches!(field.as_str(), "unwrap" | "unwrap_err") {
                    self.mark_expr_escaped(base, fctx);
                }
            }
            ExprKind::OrControl { expr: inner, .. } => {
                self.mark_expr_escaped(inner, fctx);
            }
            ExprKind::Binary {
                op: BinOp::Coalesce,
                left,
                ..
            } => {
                self.mark_expr_escaped(left, fctx);
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if matches!(field.as_str(), "unwrap" | "unwrap_err" | "unwrap_or") {
                        self.mark_expr_escaped(base, fctx);
                        return;
                    }
                    if field == "new" {
                        let has_named = args.iter().any(|a| a.name.is_some());
                        if let ExprKind::Ident(bname) = &base.kind {
                            if !has_named
                                && self
                                    .method_metas
                                    .contains_key(&(bname.clone(), "new".to_string()))
                            {
                                return;
                            }
                            if let Some(layout) = self.structs.get(bname).cloned() {
                                for (pos, a) in args.iter().enumerate() {
                                    let fty = if let Some(ref aname) = a.name {
                                        layout
                                            .fields
                                            .iter()
                                            .find(|(n, _)| n == aname)
                                            .map(|(_, t)| t.clone())
                                    } else {
                                        layout.fields.get(pos).map(|(_, t)| t.clone())
                                    };
                                    if let Some(ft) = fty {
                                        if self.is_droppable(&ft) {
                                            self.mark_expr_escaped(&a.value, fctx);
                                        }
                                    }
                                }
                                return;
                            }
                        }
                    }
                }
                let is_wrap = match &callee.kind {
                    ExprKind::Ident(n) => {
                        if let Some(layout) = self.structs.get(n).cloned() {
                            for (pos, a) in args.iter().enumerate() {
                                let fty = if let Some(ref aname) = a.name {
                                    layout
                                        .fields
                                        .iter()
                                        .find(|(nm, _)| nm == aname)
                                        .map(|(_, t)| t.clone())
                                } else {
                                    layout.fields.get(pos).map(|(_, t)| t.clone())
                                };
                                if let Some(ft) = fty {
                                    if self.is_droppable(&ft) {
                                        self.mark_expr_escaped(&a.value, fctx);
                                    }
                                }
                            }
                            return;
                        }
                        matches!(n.as_str(), "Some" | "Ok" | "Err")
                            || self.generic_structs.contains_key(n)
                    }
                    ExprKind::Path { .. } => true,
                    ExprKind::FieldAccess { field, .. } => field == "new",
                    _ => false,
                };
                if is_wrap {
                    for a in args {
                        self.mark_expr_escaped(&a.value, fctx);
                    }
                }
            }
            _ => {}
        }
    }

    /// Recursively resolves the `CgTy` of a borrowed lvalue expression chain
    /// (variables, `@field`, `.field`, `[idx]`, `.first`/`.last`, `.unwrap`/`.unwrap_err`,
    /// `or ...`, `try ...`) so `expr_produces_fresh_owned` can accurately distinguish
    /// borrowed struct/tuple field projections from fresh method calls at arbitrary nesting depth.
    fn infer_lvalue_cgty(&self, expr: &Expr, fctx: &FnEmitCtx) -> Option<CgTy> {
        match &expr.kind {
            ExprKind::Ident(n) => fctx.locals.get(n).map(|s| s.ty.clone()),
            ExprKind::FieldRef(field) => {
                let owner = fctx.owner.as_ref()?;
                let layout = self.structs.get(owner)?;
                layout
                    .fields
                    .iter()
                    .find(|(n, _)| n == field)
                    .map(|(_, t)| t.clone())
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => {
                let bty = self.infer_lvalue_cgty(base, fctx)?;
                match (&bty, field.as_str()) {
                    (CgTy::Struct(sname), _) => {
                        let layout = self.structs.get(sname)?;
                        layout
                            .fields
                            .iter()
                            .find(|(n, _)| n == field)
                            .map(|(_, t)| t.clone())
                    }
                    (CgTy::Tuple(elems), _) => {
                        let idx: usize = field.parse().ok()?;
                        elems.get(idx).cloned()
                    }
                    (CgTy::DmArray(elem), "first" | "last") => Some((**elem).clone()),
                    (CgTy::Option(inner), "unwrap") => Some((**inner).clone()),
                    (CgTy::Result(ok, _), "unwrap") => Some((**ok).clone()),
                    (CgTy::Result(_, err), "unwrap_err") => Some((**err).clone()),
                    _ => None,
                }
            }
            ExprKind::Index { base, .. } => match self.infer_lvalue_cgty(base, fctx)? {
                CgTy::DmArray(inner)
                | CgTy::FixedArray(inner, _)
                | CgTy::DmPool(inner) => Some(*inner),
                _ => None,
            },
            ExprKind::Call {
                callee,
                args,
                block: None,
                ..
            } if args.is_empty() => {
                if let ExprKind::FieldAccess {
                    base,
                    field,
                    safe_nav: false,
                } = &callee.kind
                {
                    let bty = self.infer_lvalue_cgty(base, fctx)?;
                    match (&bty, field.as_str()) {
                        (CgTy::DmArray(elem), "first" | "last") => Some((**elem).clone()),
                        (CgTy::Option(inner), "unwrap") => Some((**inner).clone()),
                        (CgTy::Result(ok, _), "unwrap") => Some((**ok).clone()),
                        (CgTy::Result(_, err), "unwrap_err") => Some((**err).clone()),
                        _ => None,
                    }
                } else {
                    None
                }
            }
            ExprKind::OrControl { expr: inner, .. } => match self.infer_lvalue_cgty(inner, fctx)? {
                CgTy::Option(t) | CgTy::Result(t, _) => Some(*t),
                other => Some(other),
            },
            ExprKind::Unary {
                op: UnaryOp::Try,
                expr: inner,
            } => match self.infer_lvalue_cgty(inner, fctx)? {
                CgTy::Result(ok, _) => Some(*ok),
                CgTy::Option(t) => Some(*t),
                other => Some(other),
            },
            _ => None,
        }
    }

    fn expr_produces_fresh_owned(&self, expr: &Expr, fctx: &FnEmitCtx) -> bool {
        match &expr.kind {
            ExprKind::FieldRef(_) | ExprKind::Index { .. } => false,
            ExprKind::Ident(name) => {
                name == "None"
                    || self.find_drop_var(name, fctx).is_some()
                    || (!fctx.locals.contains_key(name)
                        && (self.fn_metas.contains_key(name)
                            || self
                                .module_fn_metas
                                .contains_key(&(self.current_module.clone(), name.clone()))
                            || fctx.owner.as_ref().is_some_and(|o| {
                                self.method_metas.contains_key(&(o.clone(), name.clone()))
                                    || self.struct_generics_origin.contains_key(o)
                            })))
            }
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Take => true,
                UnaryOp::Try => self.expr_produces_fresh_owned(inner, fctx),
                _ => false,
            },
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav,
            } => {
                if matches!(field.as_str(), "first" | "last") {
                    return false;
                }
                if matches!(field.as_str(), "unwrap" | "unwrap_err") {
                    return self.expr_produces_fresh_owned(base, fctx);
                }
                if field == "new" {
                    return true;
                }
                if let ExprKind::Ident(bname) = &base.kind {
                    if !fctx.locals.contains_key(bname)
                        && (matches!(
                            bname.as_str(),
                            "File" | "Math" | "Env" | "Ffi" | "StringBuf" | "Array" | "Pool"
                        ) || self.structs.contains_key(bname)
                            || self.generic_structs.contains_key(bname)
                            || self.extern_fns.contains_key(&(bname.clone(), field.clone())))
                    {
                        return true;
                    }
                }
                if !*safe_nav && self.infer_lvalue_cgty(expr, fctx).is_some() {
                    return false;
                }
                if *safe_nav {
                    if let Some(CgTy::Option(inner)) = self.infer_lvalue_cgty(base, fctx) {
                        if let CgTy::Struct(sname) = inner.as_ref() {
                            if self
                                .structs
                                .get(sname)
                                .is_some_and(|l| l.fields.iter().any(|(n, _)| n == field))
                            {
                                return false;
                            }
                        }
                    }
                }
                true
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if matches!(field.as_str(), "first" | "last") {
                        return false;
                    }
                    if matches!(field.as_str(), "unwrap" | "unwrap_err") {
                        return self.expr_produces_fresh_owned(base, fctx);
                    }
                    if field == "unwrap_or" {
                        return self.expr_produces_fresh_owned(base, fctx)
                            && args
                                .first()
                                .is_some_and(|a| self.expr_produces_fresh_owned(&a.value, fctx));
                    }
                }
                true
            }
            ExprKind::OrControl { expr: inner, .. } => {
                self.expr_produces_fresh_owned(inner, fctx)
            }
            ExprKind::Binary {
                op: BinOp::Coalesce,
                left,
                right,
            } => {
                self.expr_produces_fresh_owned(left, fctx)
                    && self.expr_produces_fresh_owned(right, fctx)
            }
            ExprKind::If {
                then_branch,
                elsifs,
                else_branch,
                ..
            } => {
                let tail_fresh = |stmts: &[Stmt]| -> bool {
                    stmts
                        .last()
                        .and_then(|s| match &s.kind {
                            StmtKind::Expr(e) => {
                                if let ExprKind::Ident(n) = &e.kind {
                                    if let Some(rhs_fresh) = stmts.iter().rev().find_map(|st| {
                                        match &st.kind {
                                            StmtKind::TypedLet { name, value, .. } if name == n => {
                                                Some(self.expr_produces_fresh_owned(value, fctx))
                                            }
                                            StmtKind::Assign {
                                                target:
                                                    AssignTarget::Expr(Expr {
                                                        kind: ExprKind::Ident(t),
                                                        ..
                                                    }),
                                                value,
                                                ..
                                            } if t == n => {
                                                Some(self.expr_produces_fresh_owned(value, fctx))
                                            }
                                            _ => None,
                                        }
                                    }) {
                                        return Some(rhs_fresh);
                                    }
                                }
                                Some(self.expr_produces_fresh_owned(e, fctx))
                            }
                            _ => None,
                        })
                        .unwrap_or(true)
                };
                tail_fresh(then_branch)
                    && elsifs.iter().all(|(_, b)| tail_fresh(b))
                    && else_branch.as_deref().map(tail_fresh).unwrap_or(true)
            }
            ExprKind::Match { arms, .. } => arms.iter().all(|a| {
                a.body
                    .last()
                    .and_then(|s| match &s.kind {
                        StmtKind::Expr(e) => Some(self.expr_produces_fresh_owned(e, fctx)),
                        _ => None,
                    })
                    .unwrap_or(true)
            }),
            ExprKind::StringLit(_)
            | ExprKind::InterpolatedString(_)
            | ExprKind::ArrayLit(_)
            | ExprKind::Tuple(_)
            | ExprKind::Nil
            | ExprKind::Binary { .. }
            | ExprKind::TrustedBlock { .. }
            | ExprKind::StructUpdate { .. }
            | ExprKind::MapLit(_) => true,
            _ => false,
        }
    }

    fn emit_return_val(&mut self, val: Option<Val>, fctx: &mut FnEmitCtx) {
        // Early return inside an inline-expanded yielding method (e.g. Enumerable#find / any?)
        if let Some(frame) = fctx.inline_ret_stack.last().cloned() {
            if let Some(ref v) = val {
                self.mark_ptr_moved(&v.reg, fctx);
            }
            if let Some(ref rslot) = frame.res_slot {
                if let Some(v) = val {
                    let c = self.coerce_val(v, &frame.ret_ty);
                    self.store_into_ptr(&rslot.ptr, &c);
                }
            }
            self.emit_drop_scopes_from(fctx, frame.base_drop_depth);
            writeln!(self.body_ir, "  br label %{}", frame.end_lbl).unwrap();
            fctx.terminated = true;
            return;
        }

        if let Some(ref v) = val {
            self.mark_ptr_moved(&v.reg, fctx);
        }

        // Run defers in LIFO order (temporarily take `fctx.defers` to prevent infinite recursion
        // if a defer body contains `return`).
        let defers = std::mem::take(&mut fctx.defers);
        for d in defers.iter().rev() {
            for s in d {
                if fctx.terminated {
                    break;
                }
                self.emit_stmt(s, fctx);
            }
            if fctx.terminated {
                break;
            }
        }
        fctx.defers = defers;
        if fctx.terminated {
            return;
        }

        // Auto-join any active structured concurrency scopes before locals are dropped
        self.emit_auto_join_all_task_scopes(fctx);

        // Check `ensures` contracts before returning
        if self.opts.runtime_contracts && !fctx.contracts.is_empty() {
            if let Some(ref v) = val {
                let slot = self.store_to_slot(v);
                fctx.locals.insert(fctx.ret_binding.clone(), slot.clone());
                fctx.locals.insert("result".to_string(), slot);
            }
            let contracts = fctx.contracts.clone();
            let fname = fctx.fn_name.clone();
            for c in &contracts {
                if matches!(c.kind, ContractKind::Ensures) {
                    let ev = self.emit_expr(&c.expr, fctx);
                    self.emit_contract_assert("ensures", &fname, &ev);
                }
            }
        }

        // Prepare return value BEFORE dropping scope locals
        let scalar_ret = if fctx.ret_ty.is_aggregate() {
            if let Some(v) = val {
                let v = self.coerce_val(v, &fctx.ret_ty);
                self.emit_memcpy("%_ret", &v.reg, &fctx.ret_ty);
            }
            None
        } else if matches!(fctx.ret_ty, CgTy::Void) {
            None
        } else {
            let v = val
                .map(|x| self.coerce_val(x, &fctx.ret_ty))
                .unwrap_or_else(|| self.zero_val(&fctx.ret_ty));
            Some(v)
        };

        // Emit deterministic LIFO RAII drops for all remaining owned locals
        self.emit_drop_all_scopes(fctx);

        fctx.terminated = true;
        if let Some(v) = scalar_ret {
            writeln!(
                self.body_ir,
                "  ret {} {}",
                fctx.ret_ty.llvm_name(self.opts.target),
                v.reg
            )
            .unwrap();
        } else {
            writeln!(self.body_ir, "  ret void").unwrap();
        }
    }

    fn emit_memcpy(&mut self, dst: &str, src: &str, ty: &CgTy) {
        let bytes = ty.byte_size(self.opts.target, &self.structs, &self.payload_enums);
        let sz = self.opts.target.size_ty();
        writeln!(
            self.body_ir,
            "  call void @llvm.memcpy.p0.p0.{sz}(ptr {dst}, ptr {src}, {sz} {bytes}, i1 false)"
        )
        .unwrap();
    }

    fn store_to_slot(&mut self, v: &Val) -> LocalSlot {
        if v.ty.is_aggregate() {
            LocalSlot {
                ptr: v.reg.clone(),
                ty: v.ty.clone(),
            }
        } else {
            let slot = self.fresh_tmp();
            let lt = v.ty.llvm_name(self.opts.target);
            writeln!(self.entry_allocas, "  {slot} = alloca {lt}").unwrap();
            writeln!(self.body_ir, "  store {lt} {}, ptr {slot}", v.reg).unwrap();
            LocalSlot {
                ptr: slot,
                ty: v.ty.clone(),
            }
        }
    }

    fn load_slot(&mut self, slot: &LocalSlot) -> Val {
        if slot.ty.is_aggregate() {
            Val {
                reg: slot.ptr.clone(),
                ty: slot.ty.clone(),
            }
        } else {
            let t = self.fresh_tmp();
            let lt = slot.ty.llvm_name(self.opts.target);
            writeln!(self.body_ir, "  {t} = load {lt}, ptr {}", slot.ptr).unwrap();
            Val {
                reg: t,
                ty: slot.ty.clone(),
            }
        }
    }

    fn alloc_agg(&mut self, ty: &CgTy) -> Val {
        let p = self.fresh_tmp();
        let lt = ty.llvm_name(self.opts.target);
        writeln!(self.entry_allocas, "  {p} = alloca {lt}").unwrap();
        Val {
            reg: p,
            ty: ty.clone(),
        }
    }

    fn zero_val(&mut self, ty: &CgTy) -> Val {
        if ty.is_aggregate() {
            let p = self.alloc_agg(ty);
            let lt = ty.llvm_name(self.opts.target);
            writeln!(self.body_ir, "  store {lt} zeroinitializer, ptr {}", p.reg).unwrap();
            p
        } else if ty.is_float() {
            Val {
                reg: "0.0".to_string(),
                ty: ty.clone(),
            }
        } else if matches!(ty, CgTy::RawPtr | CgTy::DmRegion) {
            Val {
                reg: "null".to_string(),
                ty: ty.clone(),
            }
        } else {
            Val {
                reg: "0".to_string(),
                ty: ty.clone(),
            }
        }
    }

    // ==================== Statements ====================

    fn emit_stmt(&mut self, stmt: &Stmt, fctx: &mut FnEmitCtx) {
        if fctx.terminated {
            return;
        }
        match &stmt.kind {
            StmtKind::Expr(e) => {
                let _ = self.emit_expr(e, fctx);
            }
            StmtKind::TypedLet { name, ty, value } => {
                let target_ty = self.lower_type(ty, &fctx.subst);
                let fresh = self.expr_produces_fresh_owned(value, fctx);
                let prev_exp = fctx.expected_ty.replace(target_ty.clone());
                let val = self.emit_expr(value, fctx);
                fctx.expected_ty = prev_exp;
                if fresh && self.is_droppable(&target_ty) {
                    self.mark_expr_escaped(value, fctx);
                }
                let coerced = self.coerce_val(val, &target_ty);
                let slot = self.alloc_and_init_slot(&coerced);
                if fresh {
                    self.register_owned_local(name, &slot, fctx);
                }
                fctx.locals.insert(name.clone(), slot);
            }
            StmtKind::Assign { target, op, value } => {
                // Lazy `??=` (CoalesceAssign): ONLY evaluate RHS when target Option[T] is None (tag == 0)!
                if *op == AssignOp::CoalesceAssign {
                    if let AssignTarget::Expr(lhs) = target {
                        if let Some((lptr, lty)) = self.emit_lvalue_ptr_for_option_assign(lhs, fctx) {
                            if let CgTy::Option(inner_ty) = lty.clone() {
                                let opt_ll = lty.llvm_name(self.opts.target);
                                let tag = self.load_tag_i8(&opt_ll, &lptr);
                                let is_none = self.fresh_tmp();
                                let set_lbl = self.fresh_lbl("ca_set");
                                let done_lbl = self.fresh_lbl("ca_done");
                                writeln!(self.body_ir, "  {is_none} = icmp eq i8 {tag}, 0").unwrap();
                                writeln!(
                                    self.body_ir,
                                    "  br i1 {is_none}, label %{set_lbl}, label %{done_lbl}"
                                )
                                .unwrap();
                                writeln!(self.body_ir, "{set_lbl}:").unwrap();
                                let prev_exp = fctx.expected_ty.replace(lty.clone());
                                let rhs = self.emit_expr(value, fctx);
                                fctx.expected_ty = prev_exp;
                                if self.is_droppable(&inner_ty) {
                                    self.mark_expr_escaped(value, fctx);
                                }
                                let wrapped = if matches!(rhs.ty, CgTy::Option(_)) {
                                    self.coerce_val(rhs, &lty)
                                } else {
                                    let ci = self.coerce_val(rhs, &inner_ty);
                                    self.make_some(ci)
                                };
                                self.store_into_ptr(&lptr, &wrapped);
                                writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                                writeln!(self.body_ir, "{done_lbl}:").unwrap();
                                return;
                            }
                        }
                    }
                }
                let fresh = self.expr_produces_fresh_owned(value, fctx);
                let assign_exp = match target {
                    AssignTarget::Expr(lhs) if *op == AssignOp::Assign => {
                        if let ExprKind::Ident(name) = &lhs.kind {
                            fctx.narrowed_option_origins
                                .get(name)
                                .or_else(|| fctx.locals.get(name))
                                .map(|s| s.ty.clone())
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                let prev_exp = fctx.expected_ty.take();
                fctx.expected_ty = assign_exp;
                let rhs = if *op == AssignOp::Assign
                    && self.opts.opt_level != OptLevel::O0
                    && self.analysis.non_wrapping_inc_spans.contains(&stmt.span)
                {
                    if let ExprKind::Binary {
                        op: BinOp::Add,
                        left,
                        right,
                    } = &value.kind
                    {
                        let lv = self.emit_expr(left, fctx);
                        let rv = self.emit_expr(right, fctx);
                        let target_ty = fctx.expected_ty.clone();
                        if lv.ty.is_int()
                            && rv.ty.is_int()
                            && target_ty.as_ref().is_none_or(|t| *t == lv.ty)
                            && Self::common_int_ty(BinOp::Add, &lv.ty, &rv.ty) == lv.ty
                        {
                            let (nsw, nuw) = if lv.ty.is_unsigned() {
                                (false, true)
                            } else {
                                (true, false)
                            };
                            self.stats.nsw_nuw_ops += 1;
                            self.emit_binop_with_flags(BinOp::Add, lv, rv, nsw, nuw)
                        } else {
                            self.emit_binop(BinOp::Add, lv, rv)
                        }
                    } else {
                        self.emit_expr(value, fctx)
                    }
                } else {
                    self.emit_expr(value, fctx)
                };
                fctx.expected_ty = prev_exp;
                match target {
                    AssignTarget::Tuple(names) => {
                        if fresh && self.is_droppable(&rhs.ty) {
                            self.mark_expr_escaped(value, fctx);
                        }
                        if let CgTy::Tuple(elems) = rhs.ty.clone() {
                            let lt = rhs.ty.llvm_name(self.opts.target);
                            // Extract all RHS values first before writing any LHS target (parallel swap!)
                            let mut extracted: Vec<(String, Val)> = Vec::new();
                            for (i, n) in names.iter().enumerate() {
                                if let Some(ety) = elems.get(i) {
                                    let gep = self.fresh_tmp();
                                    writeln!(
                                        self.body_ir,
                                        "  {gep} = getelementptr inbounds {lt}, ptr {}, i32 0, i32 {i}",
                                        rhs.reg
                                    )
                                    .unwrap();
                                    if n == "_" {
                                        if fresh && self.is_droppable(ety) {
                                            self.emit_drop_call(&gep, ety);
                                        }
                                        continue;
                                    }
                                    let ev = if ety.is_aggregate() {
                                        let tmp = self.alloc_agg(ety);
                                        self.emit_memcpy(&tmp.reg, &gep, ety);
                                        tmp
                                    } else {
                                        let t = self.fresh_tmp();
                                        let elt = ety.llvm_name(self.opts.target);
                                        writeln!(self.body_ir, "  {t} = load {elt}, ptr {gep}").unwrap();
                                        Val { reg: t, ty: ety.clone() }
                                    };
                                    extracted.push((n.clone(), ev));
                                }
                            }
                            for (n, ev) in extracted {
                                self.assign_val_to_ident(&n, ev, fresh, fctx);
                            }
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        if fresh && self.is_droppable(&rhs.ty) {
                            self.mark_expr_escaped(value, fctx);
                        }
                        if let CgTy::Tuple(elems) = rhs.ty.clone() {
                            let lt = rhs.ty.llvm_name(self.opts.target);
                            let mut extracted: Vec<(&Expr, Val)> = Vec::new();
                            for (i, texpr) in targets.iter().enumerate() {
                                if let Some(ety) = elems.get(i) {
                                    let gep = self.fresh_tmp();
                                    writeln!(
                                        self.body_ir,
                                        "  {gep} = getelementptr inbounds {lt}, ptr {}, i32 0, i32 {i}",
                                        rhs.reg
                                    )
                                    .unwrap();
                                    if matches!(&texpr.kind, ExprKind::Ident(n) if n == "_") {
                                        if fresh && self.is_droppable(ety) {
                                            self.emit_drop_call(&gep, ety);
                                        }
                                        continue;
                                    }
                                    let ev = if ety.is_aggregate() {
                                        let tmp = self.alloc_agg(ety);
                                        self.emit_memcpy(&tmp.reg, &gep, ety);
                                        tmp
                                    } else {
                                        let t = self.fresh_tmp();
                                        let elt = ety.llvm_name(self.opts.target);
                                        writeln!(self.body_ir, "  {t} = load {elt}, ptr {gep}").unwrap();
                                        Val { reg: t, ty: ety.clone() }
                                    };
                                    extracted.push((texpr, ev));
                                }
                            }
                            for (texpr, ev) in extracted {
                                if let ExprKind::Ident(n) = &texpr.kind {
                                    self.assign_val_to_ident(n, ev, fresh, fctx);
                                } else if let Some((lptr, lty)) = self.emit_lvalue_ptr(texpr, fctx) {
                                    let c = self.coerce_val(ev, &lty);
                                    self.store_into_ptr(&lptr, &c);
                                }
                            }
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        let is_borrowed_lvalue = matches!(
                            value.kind,
                            ExprKind::Ident(_)
                                | ExprKind::FieldRef(_)
                                | ExprKind::FieldAccess { .. }
                                | ExprKind::Index { .. }
                        );
                        if !is_borrowed_lvalue && fresh && self.is_droppable(&rhs.ty) {
                            self.mark_expr_escaped(value, fctx);
                        }
                        if let CgTy::Struct(sname) = rhs.ty.clone() {
                            if let Some(layout) = self.structs.get(&sname).cloned() {
                                for (fname, local_name) in fields {
                                    if local_name == "_" {
                                        continue;
                                    }
                                    if let Some((idx, (_, fty))) = layout
                                        .fields
                                        .iter()
                                        .enumerate()
                                        .find(|(_, (n, _))| n == fname)
                                    {
                                        let gep = self.fresh_tmp();
                                        writeln!(
                                            self.body_ir,
                                            "  {gep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {idx}",
                                            rhs.reg
                                        )
                                        .unwrap();
                                        let (fval, owns_field) =
                                            if matches!(fty, CgTy::DmString) && is_borrowed_lvalue {
                                                let cloned = self.alloc_agg(&CgTy::DmString);
                                                writeln!(
                                                    self.body_ir,
                                                    "  call void @dm_rt_string_clone(ptr {}, ptr {gep})",
                                                    cloned.reg
                                                )
                                                .unwrap();
                                                (cloned, true)
                                            } else {
                                                let v = self.load_slot(&LocalSlot {
                                                    ptr: gep,
                                                    ty: fty.clone(),
                                                });
                                                (v, !is_borrowed_lvalue && fresh)
                                            };
                                        self.assign_val_to_ident(
                                            local_name,
                                            fval,
                                            owns_field,
                                            fctx,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    AssignTarget::Expr(lhs) => {
                        match (&lhs.kind, op) {
                            (ExprKind::Ident(name), AssignOp::Assign) => {
                                if matches!(rhs.ty, CgTy::Void) {
                                    // Void expression assigned (e.g., `_ = try fn_returning_unit`) — nothing to store
                                } else {
                                    // If `name` was narrowed from Option[T] to T and RHS is Option[T] (e.g. `x = None`),
                                    // restore the original Option slot so the full `{ i8, T }` is overwritten!
                                    if matches!(rhs.ty, CgTy::Option(_)) {
                                        if let Some(orig) = fctx.narrowed_option_origins.remove(name)
                                        {
                                            fctx.locals.insert(name.clone(), orig);
                                        }
                                    }
                                    if let Some(existing) = fctx.locals.get(name).cloned() {
                                        if fresh && self.is_droppable(&existing.ty) {
                                            self.mark_expr_escaped(value, fctx);
                                        }
                                        let c = self.coerce_val(rhs, &existing.ty);
                                        // Copy into temp if needed before dropping old value (handles `s = s + "a"`)
                                        let existing_dv = self.find_drop_var(name, fctx);
                                        if let Some(ref dv) = existing_dv {
                                            if c.reg != dv.ptr {
                                                self.emit_drop_var_if_live(dv);
                                            }
                                        }
                                        self.store_into_ptr(&existing.ptr, &c);
                                        if let Some(ref dv) = existing_dv {
                                            if fresh {
                                                writeln!(
                                                    self.body_ir,
                                                    "  store i1 true, ptr {}",
                                                    dv.flag_ptr
                                                )
                                                .unwrap();
                                            }
                                        } else if fresh {
                                            self.register_owned_local_in_fn_scope(
                                                name, &existing, fctx,
                                            );
                                        }
                                    } else {
                                        if fresh && self.is_droppable(&rhs.ty) {
                                            self.mark_expr_escaped(value, fctx);
                                        }
                                        let slot = self.alloc_and_init_slot(&rhs);
                                        if fresh {
                                            self.register_owned_local(name, &slot, fctx);
                                        }
                                        fctx.locals.insert(name.clone(), slot);
                                    }
                                }
                            }
                            _ => {
                                if let Some((lptr, lty)) = self.emit_lvalue_ptr(lhs, fctx) {
                                    if self.is_droppable(&lty) {
                                        self.mark_expr_escaped(value, fctx);
                                    }
                                    let new_val = if *op == AssignOp::Assign {
                                        self.coerce_val(rhs, &lty)
                                    } else {
                                        let cur = self.load_slot(&LocalSlot {
                                            ptr: lptr.clone(),
                                            ty: lty.clone(),
                                        });
                                        let bin = match op {
                                            AssignOp::AddAssign => BinOp::Add,
                                            AssignOp::SubAssign => BinOp::Sub,
                                            AssignOp::MulAssign => BinOp::Mul,
                                            AssignOp::DivAssign => BinOp::Div,
                                            AssignOp::CoalesceAssign => BinOp::Coalesce,
                                            AssignOp::Assign => unreachable!(),
                                        };
                                        if *op == AssignOp::AddAssign
                                            && self.opts.opt_level != OptLevel::O0
                                            && self.analysis.non_wrapping_inc_spans.contains(&stmt.span)
                                            && lty.is_int()
                                            && rhs.ty.is_int()
                                            && Self::common_int_ty(BinOp::Add, &lty, &rhs.ty) == lty
                                        {
                                            let (nsw, nuw) = if lty.is_unsigned() {
                                                (false, true)
                                            } else {
                                                (true, false)
                                            };
                                            self.stats.nsw_nuw_ops += 1;
                                            self.emit_binop_with_flags(bin, cur, rhs, nsw, nuw)
                                        } else {
                                            if *op == AssignOp::DivAssign {
                                                self.emit_verified_div_assumes(&cur, &rhs, fctx);
                                            }
                                            self.emit_binop(bin, cur, rhs)
                                        }
                                    };
                                    let c = self.coerce_val(new_val, &lty);
                                    self.store_into_ptr(&lptr, &c);
                                } else if *op == AssignOp::Assign {
                                    // Map index assignment `m[k] = v` -> `m.set!(k, v)`
                                    if let ExprKind::Index { base, index } = &lhs.kind {
                                        let bval = if let Some((p, t)) = self.emit_lvalue_ptr(base, fctx) {
                                            Val { reg: p, ty: t }
                                        } else {
                                            self.emit_expr(base, fctx)
                                        };
                                        if let CgTy::Struct(sname) = &bval.ty {
                                            if let Some(meta) = self
                                                .method_metas
                                                .get(&(sname.clone(), "set!".to_string()))
                                                .cloned()
                                                .or_else(|| self.ensure_generic_method(sname, "set!"))
                                            {
                                                let kv = self.emit_expr(index, fctx);
                                                if self.is_droppable(&kv.ty) {
                                                    self.mark_expr_escaped(index, fctx);
                                                }
                                                if self.is_droppable(&rhs.ty) {
                                                    self.mark_expr_escaped(value, fctx);
                                                }
                                                let _ = self.emit_direct_call_with_vals(
                                                    &meta,
                                                    Some(&bval.reg),
                                                    vec![kv, rhs],
                                                    fctx,
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(g) = guard {
                    self.emit_guarded(g, fctx, |cg, fctx| {
                        let prev = fctx.expected_ty.replace(fctx.ret_ty.clone());
                        let v = value.as_ref().map(|e| {
                            let r = cg.emit_expr(e, fctx);
                            cg.mark_expr_escaped(e, fctx);
                            r
                        });
                        fctx.expected_ty = prev;
                        cg.emit_return_val(v, fctx);
                    });
                    // Control-flow Option[T] narrowing after early-return nil guard!
                    self.apply_post_exit_guard_narrowing(g, fctx);
                } else {
                    let prev = fctx.expected_ty.replace(fctx.ret_ty.clone());
                    let v = value.as_ref().map(|e| {
                        let r = self.emit_expr(e, fctx);
                        self.mark_expr_escaped(e, fctx);
                        r
                    });
                    fctx.expected_ty = prev;
                    self.emit_return_val(v, fctx);
                }
            }
            StmtKind::Break { guard } => {
                if let Some((break_lbl, drop_depth, _, _)) = fctx.loop_stack.last().cloned() {
                    if let Some(g) = guard {
                        self.emit_guarded(g, fctx, |cg, fctx| {
                            cg.emit_drop_scopes_from(fctx, drop_depth);
                            writeln!(cg.body_ir, "  br label %{break_lbl}").unwrap();
                            fctx.terminated = true;
                        });
                        self.apply_post_exit_guard_narrowing(g, fctx);
                    } else {
                        self.emit_drop_scopes_from(fctx, drop_depth);
                        writeln!(self.body_ir, "  br label %{break_lbl}").unwrap();
                        fctx.terminated = true;
                    }
                }
            }
            StmtKind::Next { guard } => {
                if let Some((_, _, cont_lbl, drop_depth)) = fctx.loop_stack.last().cloned() {
                    if let Some(g) = guard {
                        self.emit_guarded(g, fctx, |cg, fctx| {
                            cg.emit_drop_scopes_from(fctx, drop_depth);
                            writeln!(cg.body_ir, "  br label %{cont_lbl}").unwrap();
                            fctx.terminated = true;
                        });
                        self.apply_post_exit_guard_narrowing(g, fctx);
                    } else {
                        self.emit_drop_scopes_from(fctx, drop_depth);
                        writeln!(self.body_ir, "  br label %{cont_lbl}").unwrap();
                        fctx.terminated = true;
                    }
                }
            }
            StmtKind::While {
                cond,
                contracts,
                body,
            } => {
                let is_vec = self.analysis.vectorizable_loops.contains(&stmt.span);
                if self.opts.auto_parallel && self.opts.target.supports_pthreads() {
                    if let Some(par_info) = self.analysis.parallel_loops.get(&stmt.span).cloned() {
                        if self.try_emit_parallel_while(cond, body, &par_info, is_vec, fctx) {
                            return;
                        }
                    }
                }
                self.emit_sequential_while(cond, contracts, body, is_vec, fctx);
            }
            StmtKind::Defer(body) => {
                fctx.defers.push(body.clone());
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                self.emit_for_loop(pattern, iter, body, fctx);
            }
            StmtKind::Proof(_) => {
                // Ghost proof code: erased completely at runtime (0 overhead!)
            }
        }
    }

    fn assign_val_to_ident(
        &mut self,
        name: &str,
        ev: Val,
        fresh: bool,
        fctx: &mut FnEmitCtx,
    ) {
        if matches!(ev.ty, CgTy::Option(_)) {
            if let Some(orig) = fctx.narrowed_option_origins.remove(name) {
                fctx.locals.insert(name.to_string(), orig);
            }
        }
        if let Some(existing) = fctx.locals.get(name).cloned() {
            let c = self.coerce_val(ev, &existing.ty);
            let existing_dv = self.find_drop_var(name, fctx);
            if let Some(ref dv) = existing_dv {
                if c.reg != dv.ptr {
                    self.emit_drop_var_if_live(dv);
                }
            }
            self.store_into_ptr(&existing.ptr, &c);
            if let Some(ref dv) = existing_dv {
                if fresh {
                    writeln!(self.body_ir, "  store i1 true, ptr {}", dv.flag_ptr).unwrap();
                }
            } else if fresh {
                self.register_owned_local_in_fn_scope(name, &existing, fctx);
            }
        } else {
            let slot = self.alloc_and_init_slot(&ev);
            if fresh {
                self.register_owned_local(name, &slot, fctx);
            }
            fctx.locals.insert(name.to_string(), slot);
        }
    }

    fn is_nil_or_none_expr(expr: &Expr) -> bool {
        matches!(&expr.kind, ExprKind::Nil)
            || matches!(&expr.kind, ExprKind::Ident(n) if n == "None")
    }

    /// Recognizes Option nil-guard expressions:
    /// Returns `Some((var_name, true))` if true implies `var` is Some (`x != nil`, `x.some?`, `!x.none?`),
    /// or `Some((var_name, false))` if true implies `var` is None (`x == nil`, `x.none?`, `!x.some?`).
    fn detect_option_nil_guard(expr: &Expr) -> Option<(String, bool)> {
        match &expr.kind {
            ExprKind::Binary {
                op: op @ (BinOp::Eq | BinOp::Ne),
                left,
                right,
            } => {
                let is_ne = *op == BinOp::Ne;
                if Self::is_nil_or_none_expr(right) {
                    if let ExprKind::Ident(name) = &left.kind {
                        return Some((name.clone(), is_ne));
                    }
                } else if Self::is_nil_or_none_expr(left) {
                    if let ExprKind::Ident(name) = &right.kind {
                        return Some((name.clone(), is_ne));
                    }
                }
                None
            }
            ExprKind::FieldAccess { base, field, safe_nav: false } => {
                if let ExprKind::Ident(name) = &base.kind {
                    match field.as_str() {
                        "some?" | "is_some?" => return Some((name.clone(), true)),
                        "none?" | "is_none?" => return Some((name.clone(), false)),
                        _ => {}
                    }
                }
                None
            }
            ExprKind::Call { callee, args, block: None, .. } if args.is_empty() => {
                Self::detect_option_nil_guard(callee)
            }
            ExprKind::Unary { op: UnaryOp::Not, expr: inner } => {
                let (name, is_some) = Self::detect_option_nil_guard(inner)?;
                Some((name, !is_some))
            }
            _ => None,
        }
    }

    fn narrow_option_local(
        &mut self,
        var_name: &str,
        fctx: &mut FnEmitCtx,
    ) -> Option<LocalSlot> {
        let slot = fctx.locals.get(var_name)?.clone();
        if let CgTy::Option(inner) = &slot.ty {
            if matches!(inner.as_ref(), CgTy::Void) {
                return None;
            }
            let opt_ll = slot.ty.llvm_name(self.opts.target);
            let gep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds {opt_ll}, ptr {}, i32 0, i32 1",
                slot.ptr
            )
            .unwrap();
            fctx.narrowed_option_origins
                .entry(var_name.to_string())
                .or_insert_with(|| slot.clone());
            fctx.locals.insert(
                var_name.to_string(),
                LocalSlot {
                    ptr: gep,
                    ty: (**inner).clone(),
                },
            );
            Some(slot)
        } else {
            None
        }
    }

    /// Extracts all Option local variable names guaranteed to be `Some` when `expr` evaluates to `true`.
    /// Mirrors `demantoid-typeck`'s `extract_narrowings_when_true` 1-to-1.
    fn extract_narrowings_when_true(expr: &Expr) -> Vec<String> {
        let mut out = Vec::new();
        match &expr.kind {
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
                if let Some((name, true)) = Self::detect_option_nil_guard(expr) {
                    out.push(name);
                }
            }
        }
        out
    }

    /// Extracts all Option local variable names guaranteed to be `Some` when `expr` evaluates to `false`.
    /// Mirrors `demantoid-typeck`'s `extract_narrowings_when_false` 1-to-1.
    fn extract_narrowings_when_false(expr: &Expr) -> Vec<String> {
        let mut out = Vec::new();
        match &expr.kind {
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
                if let Some((name, false)) = Self::detect_option_nil_guard(expr) {
                    out.push(name);
                }
            }
        }
        out
    }

    fn push_option_narrowings(
        &mut self,
        names: &[String],
        fctx: &mut FnEmitCtx,
    ) -> Vec<(String, LocalSlot, Option<LocalSlot>)> {
        let mut saved = Vec::new();
        for vname in names {
            let prev_orig = fctx.narrowed_option_origins.get(vname).cloned();
            if let Some(old_slot) = self.narrow_option_local(vname, fctx) {
                saved.push((vname.clone(), old_slot, prev_orig));
            }
        }
        saved
    }

    fn pop_option_narrowings(
        saved: Vec<(String, LocalSlot, Option<LocalSlot>)>,
        fctx: &mut FnEmitCtx,
    ) {
        for (vname, old_slot, prev_orig) in saved.into_iter().rev() {
            fctx.locals.insert(vname.clone(), old_slot);
            if let Some(po) = prev_orig {
                fctx.narrowed_option_origins.insert(vname, po);
            } else {
                fctx.narrowed_option_origins.remove(&vname);
            }
        }
    }

    fn apply_post_exit_guard_narrowing(&mut self, guard: &PostfixGuard, fctx: &mut FnEmitCtx) {
        let narrows = match guard {
            PostfixGuard::If(cond) => Self::extract_narrowings_when_false(cond),
            PostfixGuard::Unless(cond) => Self::extract_narrowings_when_true(cond),
        };
        for var_name in narrows {
            let _ = self.narrow_option_local(&var_name, fctx);
        }
    }

    fn try_emit_narrowed_option_method(
        &mut self,
        base: &Expr,
        field: &str,
        fctx: &FnEmitCtx,
    ) -> Option<Val> {
        let ExprKind::Ident(name) = &base.kind else {
            return None;
        };
        if !fctx.narrowed_option_origins.contains_key(name) {
            return None;
        }
        match field {
            "unwrap" | "unwrap_or" => {
                let slot = fctx.locals.get(name)?;
                Some(self.load_slot(slot))
            }
            "some?" | "is_some?" => Some(Val {
                reg: "true".to_string(),
                ty: CgTy::I1,
            }),
            "none?" | "is_none?" => Some(Val {
                reg: "false".to_string(),
                ty: CgTy::I1,
            }),
            _ => None,
        }
    }

    fn emit_lvalue_ptr_for_option_assign(
        &mut self,
        expr: &Expr,
        fctx: &mut FnEmitCtx,
    ) -> Option<(String, CgTy)> {
        if let ExprKind::Ident(name) = &expr.kind {
            if let Some(orig) = fctx.narrowed_option_origins.get(name) {
                return Some((orig.ptr.clone(), orig.ty.clone()));
            }
        }
        self.emit_lvalue_ptr(expr, fctx)
    }

    fn emit_for_loop(
        &mut self,
        pattern: &Pattern,
        iter: &Expr,
        body: &[Stmt],
        fctx: &mut FnEmitCtx,
    ) {
        // Fast path 1: Range literal `for i in a..b` / `a..=b` / `a...b`
        if let ExprKind::Range {
            start,
            end,
            inclusive,
        } = &iter.kind
        {
            let start_val = start
                .as_ref()
                .map(|e| self.emit_expr(e, fctx))
                .unwrap_or(Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
            let end_val = if let Some(ee) = end {
                let ev = self.emit_expr(ee, fctx);
                self.coerce_val(ev, &start_val.ty)
            } else {
                Val {
                    reg: i64::MAX.to_string(),
                    ty: start_val.ty.clone(),
                }
            };
            let idx_slot = self.alloc_and_init_slot(&start_val);
            let idx_ll = start_val.ty.llvm_name(self.opts.target);
            let cmp_op = if start_val.ty.is_unsigned() {
                if *inclusive { "icmp ule" } else { "icmp ult" }
            } else if *inclusive {
                "icmp sle"
            } else {
                "icmp slt"
            };

            let cond_l = self.fresh_lbl("for_c");
            let body_l = self.fresh_lbl("for_b");
            let step_l = self.fresh_lbl("for_s");
            let end_l = self.fresh_lbl("for_e");

            writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
            writeln!(self.body_ir, "{cond_l}:").unwrap();
            let cur = self.load_slot(&idx_slot);
            let cmp = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {cmp} = {cmp_op} {idx_ll} {}, {}",
                cur.reg, end_val.reg
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {cmp}, label %{body_l}, label %{end_l}"
            )
            .unwrap();

            writeln!(self.body_ir, "{body_l}:").unwrap();
            let mut saved_binds = Vec::new();
            self.bind_runtime_pattern(pattern, cur, fctx, &mut saved_binds);
            let drop_depth = fctx.drop_scopes.len();
            fctx.drop_scopes.push(Vec::new());
            fctx.loop_stack
                .push((end_l.clone(), drop_depth, step_l.clone(), drop_depth));
            for s in body {
                self.emit_stmt(s, fctx);
            }
            fctx.loop_stack.pop();
            let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
            Self::restore_pattern_bindings(fctx, saved_binds);
            if !fctx.terminated {
                self.emit_drop_scope_vars(&iter_drops);
                writeln!(self.body_ir, "  br label %{step_l}").unwrap();
            }
            fctx.terminated = false;

            writeln!(self.body_ir, "{step_l}:").unwrap();
            let cur2 = self.load_slot(&idx_slot);
            if *inclusive && end.is_some() {
                // Guard against wraparound infinite loop when `end == TYPE::MAX` (e.g. `0_u8..=255_u8`).
                let at_end = self.fresh_tmp();
                let inc_l = self.fresh_lbl("for_inc");
                writeln!(
                    self.body_ir,
                    "  {at_end} = icmp eq {idx_ll} {}, {}",
                    cur2.reg, end_val.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {at_end}, label %{end_l}, label %{inc_l}"
                )
                .unwrap();
                writeln!(self.body_ir, "{inc_l}:").unwrap();
            }
            let nxt = self.fresh_tmp();
            let step_flags = if self.opts.opt_level != OptLevel::O0 && end.is_some() {
                self.stats.nsw_nuw_ops += 1;
                if start_val.ty.is_unsigned() {
                    " nuw"
                } else {
                    " nsw"
                }
            } else {
                ""
            };
            writeln!(
                self.body_ir,
                "  {nxt} = add{step_flags} {idx_ll} {}, 1",
                cur2.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  store {idx_ll} {nxt}, ptr {}", idx_slot.ptr).unwrap();
            writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

            writeln!(self.body_ir, "{end_l}:").unwrap();
            return;
        }

        // Evaluate iter (prefer lvalue ptr so we don't copy aggregates or lose mutability for iterators!)
        let is_lvalue_iter = matches!(
            iter.kind,
            ExprKind::Ident(_)
                | ExprKind::FieldRef(_)
                | ExprKind::FieldAccess { .. }
                | ExprKind::Index { .. }
        );
        let (iter_val, drop_temp_iter) = if let Some((ptr, ty)) = self.emit_lvalue_ptr(iter, fctx) {
            let v = if ty.is_aggregate() {
                Val { reg: ptr, ty }
            } else {
                self.load_slot(&LocalSlot { ptr, ty })
            };
            (v, false)
        } else {
            let v = self.emit_expr(iter, fctx);
            let should_drop = !is_lvalue_iter && self.is_droppable(&v.ty);
            (v, should_drop)
        };

        match iter_val.ty.clone() {
            // Fast path 2: Array[T]
            CgTy::DmArray(elem_ty) => {
                let sz = self.opts.target.size_ty();
                let (data_ptr, len) = self.hoist_array_data_and_len(&iter_val.reg);
                let len64 = self.from_size_val(len);
                let idx = self.alloc_and_init_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
                let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
                let direct_gep = Self::can_direct_gep_array_elem(&elem_ty);

                let cond_l = self.fresh_lbl("for_arr_c");
                let body_l = self.fresh_lbl("for_arr_b");
                let step_l = self.fresh_lbl("for_arr_s");
                let end_l = self.fresh_lbl("for_arr_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let i = self.load_slot(&idx);
                let cmp = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {cmp} = icmp slt i64 {}, {}",
                    i.reg, len64.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {cmp}, label %{body_l}, label %{end_l}"
                )
                .unwrap();

                writeln!(self.body_ir, "{body_l}:").unwrap();
                let isz = self.coerce_size(i);
                let eptr = self.fresh_tmp();
                if direct_gep {
                    writeln!(
                        self.body_ir,
                        "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                        isz.reg
                    )
                    .unwrap();
                } else {
                    writeln!(
                        self.body_ir,
                        "  {eptr} = call ptr @dm_array_get_ptr(ptr {}, {sz} {})",
                        iter_val.reg, isz.reg
                    )
                    .unwrap();
                }
                let eval = self.load_slot(&LocalSlot {
                    ptr: eptr,
                    ty: *elem_ty,
                });
                let mut saved_binds = Vec::new();
                self.bind_runtime_pattern(pattern, eval, fctx, &mut saved_binds);
                let drop_depth = fctx.drop_scopes.len();
                fctx.drop_scopes.push(Vec::new());
                fctx.loop_stack
                    .push((end_l.clone(), drop_depth, step_l.clone(), drop_depth));
                for s in body {
                    self.emit_stmt(s, fctx);
                }
                fctx.loop_stack.pop();
                let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
                Self::restore_pattern_bindings(fctx, saved_binds);
                if !fctx.terminated {
                    self.emit_drop_scope_vars(&iter_drops);
                    writeln!(self.body_ir, "  br label %{step_l}").unwrap();
                }
                fctx.terminated = false;

                writeln!(self.body_ir, "{step_l}:").unwrap();
                let i2 = self.load_slot(&idx);
                let ni = self.fresh_tmp();
                let step_flags = if self.opts.opt_level != OptLevel::O0 {
                    self.stats.nsw_nuw_ops += 1;
                    " nsw nuw"
                } else {
                    ""
                };
                writeln!(self.body_ir, "  {ni} = add{step_flags} i64 {}, 1", i2.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

                writeln!(self.body_ir, "{end_l}:").unwrap();
            }
            // Fast path 3: FixedArray[T, N]
            CgTy::FixedArray(elem_ty, n) => {
                let idx = self.alloc_and_init_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
                let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);

                let cond_l = self.fresh_lbl("for_fa_c");
                let body_l = self.fresh_lbl("for_fa_b");
                let step_l = self.fresh_lbl("for_fa_s");
                let end_l = self.fresh_lbl("for_fa_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let i = self.load_slot(&idx);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {n}", i.reg).unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {cmp}, label %{body_l}, label %{end_l}"
                )
                .unwrap();

                writeln!(self.body_ir, "{body_l}:").unwrap();
                let eptr = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {eptr} = getelementptr inbounds [{n} x {elem_slot_ll}], ptr {}, i64 0, i64 {}",
                    iter_val.reg, i.reg
                )
                .unwrap();
                let eval = self.load_slot(&LocalSlot {
                    ptr: eptr,
                    ty: *elem_ty,
                });
                let mut saved_binds = Vec::new();
                self.bind_runtime_pattern(pattern, eval, fctx, &mut saved_binds);
                let drop_depth = fctx.drop_scopes.len();
                fctx.drop_scopes.push(Vec::new());
                fctx.loop_stack
                    .push((end_l.clone(), drop_depth, step_l.clone(), drop_depth));
                for s in body {
                    self.emit_stmt(s, fctx);
                }
                fctx.loop_stack.pop();
                let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
                Self::restore_pattern_bindings(fctx, saved_binds);
                if !fctx.terminated {
                    self.emit_drop_scope_vars(&iter_drops);
                    writeln!(self.body_ir, "  br label %{step_l}").unwrap();
                }
                fctx.terminated = false;

                writeln!(self.body_ir, "{step_l}:").unwrap();
                let i2 = self.load_slot(&idx);
                let ni = self.fresh_tmp();
                let step_flags = if self.opts.opt_level != OptLevel::O0 {
                    self.stats.nsw_nuw_ops += 1;
                    " nsw nuw"
                } else {
                    ""
                };
                writeln!(self.body_ir, "  {ni} = add{step_flags} i64 {}, 1", i2.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

                writeln!(self.body_ir, "{end_l}:").unwrap();
            }
            // Fast path 4: Str / String / Bytes -> byte loop yielding UInt8
            CgTy::DmStr | CgTy::DmString | CgTy::DmBytes => {
                let sv = self.string_to_str(&iter_val);
                let sz = self.opts.target.size_ty();
                let len = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {len} = call {sz} @dm_rt_str_len(ptr {})",
                    sv.reg
                )
                .unwrap();
                let len64 = self.from_size_val(len);
                let idx = self.alloc_and_init_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });

                let cond_l = self.fresh_lbl("for_str_c");
                let body_l = self.fresh_lbl("for_str_b");
                let step_l = self.fresh_lbl("for_str_s");
                let end_l = self.fresh_lbl("for_str_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let i = self.load_slot(&idx);
                let cmp = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {cmp} = icmp slt i64 {}, {}",
                    i.reg, len64.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {cmp}, label %{body_l}, label %{end_l}"
                )
                .unwrap();

                writeln!(self.body_ir, "{body_l}:").unwrap();
                let isz = self.coerce_size(i);
                let b = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {b} = call i8 @dm_rt_str_byte_at(ptr {}, {sz} {})",
                    sv.reg, isz.reg
                )
                .unwrap();
                let bval = Val {
                    reg: b,
                    ty: CgTy::U8,
                };
                let mut saved_binds = Vec::new();
                self.bind_runtime_pattern(pattern, bval, fctx, &mut saved_binds);
                let drop_depth = fctx.drop_scopes.len();
                fctx.drop_scopes.push(Vec::new());
                fctx.loop_stack
                    .push((end_l.clone(), drop_depth, step_l.clone(), drop_depth));
                for s in body {
                    self.emit_stmt(s, fctx);
                }
                fctx.loop_stack.pop();
                let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
                Self::restore_pattern_bindings(fctx, saved_binds);
                if !fctx.terminated {
                    self.emit_drop_scope_vars(&iter_drops);
                    writeln!(self.body_ir, "  br label %{step_l}").unwrap();
                }
                fctx.terminated = false;

                writeln!(self.body_ir, "{step_l}:").unwrap();
                let i2 = self.load_slot(&idx);
                let ni = self.fresh_tmp();
                let step_flags = if self.opts.opt_level != OptLevel::O0 {
                    self.stats.nsw_nuw_ops += 1;
                    " nsw nuw"
                } else {
                    ""
                };
                writeln!(self.body_ir, "  {ni} = add{step_flags} i64 {}, 1", i2.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

                writeln!(self.body_ir, "{end_l}:").unwrap();
            }
            // Fast path 5: Struct implementing `next!`, `.iter` -> `next!`, or `each` (Enumerable!)
            CgTy::Struct(sname) => {
                // 5a: Direct `next! -> Option[T]`
                if let Some(next_meta) = self
                    .method_metas
                    .get(&(sname.clone(), "next!".to_string()))
                    .cloned()
                    .or_else(|| self.ensure_generic_method(&sname, "next!"))
                {
                    if let CgTy::Option(inner_ty) = next_meta.ret.clone() {
                        self.emit_for_next_loop(&iter_val.reg, &next_meta, &inner_ty, pattern, body, fctx);
                    }
                } else if let Some((emod, edecl, esubst)) = self.find_block_method(&sname, "each") {
                    // 5b: `Enumerable#each` via zero-GC inline yield expansion!
                    let synth_blk = Self::pattern_and_body_to_block(pattern, body);
                    let _ = self.emit_inline_yield_call(
                        &edecl,
                        Some((iter_val.reg.clone(), CgTy::Struct(sname))),
                        &[],
                        &[],
                        Some(&synth_blk),
                        &esubst,
                        &emod,
                        fctx,
                    );
                } else if let Some(iter_meta) = self
                    .method_metas
                    .get(&(sname.clone(), "iter".to_string()))
                    .cloned()
                    .or_else(|| self.ensure_generic_method(&sname, "iter"))
                {
                    // 5c: `.iter` returning an Iterator struct with `next! -> Option[T]`
                    let it_val = self.emit_direct_call_with_vals(
                        &iter_meta,
                        Some(&iter_val.reg),
                        Vec::new(),
                        fctx,
                    );
                    if let CgTy::Struct(it_sname) = it_val.ty.clone() {
                        if let Some(next_meta) = self
                            .method_metas
                            .get(&(it_sname.clone(), "next!".to_string()))
                            .cloned()
                            .or_else(|| self.ensure_generic_method(&it_sname, "next!"))
                        {
                            if let CgTy::Option(inner_ty) = next_meta.ret.clone() {
                                self.emit_for_next_loop(
                                    &it_val.reg,
                                    &next_meta,
                                    &inner_ty,
                                    pattern,
                                    body,
                                    fctx,
                                );
                            }
                        }
                        if self.is_droppable(&it_val.ty) {
                            self.emit_drop_call(&it_val.reg, &it_val.ty);
                        }
                    }
                }
            }
            _ => {}
        }

        if drop_temp_iter {
            self.emit_drop_call(&iter_val.reg, &iter_val.ty);
        }
    }

    fn emit_for_next_loop(
        &mut self,
        iter_ptr: &str,
        next_meta: &FnMeta,
        elem_ty: &CgTy,
        pattern: &Pattern,
        body: &[Stmt],
        fctx: &mut FnEmitCtx,
    ) {
        let cond_l = self.fresh_lbl("for_it_c");
        let body_l = self.fresh_lbl("for_it_b");
        let end_l = self.fresh_lbl("for_it_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let opt_val = self.emit_direct_call_with_vals(next_meta, Some(iter_ptr), Vec::new(), fctx);
        let opt_ll = opt_val.ty.llvm_name(self.opts.target);
        let tag = self.load_tag_i8(&opt_ll, &opt_val.reg);
        let has_val = self.fresh_tmp();
        writeln!(self.body_ir, "  {has_val} = icmp ne i8 {tag}, 0").unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {has_val}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let eval = self.load_agg_field(&opt_ll, &opt_val.reg, 1, elem_ty);
        let mut saved_binds = Vec::new();
        self.bind_runtime_pattern(pattern, eval, fctx, &mut saved_binds);
        let drop_depth = fctx.drop_scopes.len();
        fctx.drop_scopes.push(Vec::new());
        fctx.loop_stack
            .push((end_l.clone(), drop_depth, cond_l.clone(), drop_depth));
        for s in body {
            self.emit_stmt(s, fctx);
        }
        fctx.loop_stack.pop();
        let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
        Self::restore_pattern_bindings(fctx, saved_binds);
        if !fctx.terminated {
            self.emit_drop_scope_vars(&iter_drops);
            writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{end_l}:").unwrap();
    }

    fn pattern_and_body_to_block(pattern: &Pattern, body: &[Stmt]) -> Block {
        let params = match pattern {
            Pattern::Ident(n) => vec![n.clone()],
            Pattern::Wildcard => vec!["_".to_string()],
            Pattern::Tuple(pats) => pats
                .iter()
                .map(|p| match p {
                    Pattern::Ident(n) => n.clone(),
                    _ => "_".to_string(),
                })
                .collect(),
            _ => vec!["_".to_string()],
        };
        Block {
            params,
            body: body.to_vec(),
            span: Span::default(),
        }
    }

    fn emit_sequential_while(
        &mut self,
        cond: &Expr,
        contracts: &[ContractClause],
        body: &[Stmt],
        vectorize: bool,
        fctx: &mut FnEmitCtx,
    ) {
        let cond_lbl = self.fresh_lbl("while_cond");
        let body_lbl = self.fresh_lbl("while_body");
        let end_lbl = self.fresh_lbl("while_end");
        let loop_md = if vectorize {
            self.alloc_loop_vectorize_md()
        } else {
            String::new()
        };
        writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
        writeln!(self.body_ir, "{cond_lbl}:").unwrap();
        // Emit proven loop `invariant` assumptions in the loop header for verified functions!
        if !self.opts.runtime_contracts
            && fctx.is_verified
            && !fctx.in_trusted_block
            && self.opts.opt_level.llvm_numeric() >= 2
            && !contracts.is_empty()
        {
            let allowed_types: HashMap<String, AssumeBaseTy> = fctx
                .locals
                .iter()
                .map(|(k, s)| (k.clone(), Self::cgty_to_assume_base_ty(&s.ty)))
                .collect();
            let const_names: HashSet<String> = self.consts.keys().cloned().collect();
            for c in contracts {
                if matches!(c.kind, ContractKind::Invariant) {
                    for part in split_conjunctions(&c.expr) {
                        if is_safe_assume_expr(
                            part,
                            &allowed_types,
                            &self.analysis.struct_field_types,
                            &const_names,
                            &self.analysis.spec_fns,
                        ) {
                            let iv = self.emit_expr(part, fctx);
                            self.emit_assume_i1(&iv);
                        }
                    }
                }
            }
        }
        let cv = self.emit_expr(cond, fctx);
        let ci1 = self.coerce_to_i1(&cv);
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{body_lbl}, label %{end_lbl}",
            ci1.reg
        )
        .unwrap();
        writeln!(self.body_ir, "{body_lbl}:").unwrap();
        let while_narrow_saved =
            self.push_option_narrowings(&Self::extract_narrowings_when_true(cond), fctx);
        let drop_depth = fctx.drop_scopes.len();
        fctx.drop_scopes.push(Vec::new());
        fctx.loop_stack
            .push((end_lbl.clone(), drop_depth, cond_lbl.clone(), drop_depth));
        for s in body {
            self.emit_stmt(s, fctx);
        }
        fctx.loop_stack.pop();
        let loop_drops = fctx.drop_scopes.pop().unwrap_or_default();
        Self::pop_option_narrowings(while_narrow_saved, fctx);
        if !fctx.terminated {
            self.emit_drop_scope_vars(&loop_drops);
            writeln!(self.body_ir, "  br label %{cond_lbl}{loop_md}").unwrap();
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{end_lbl}:").unwrap();
    }

    fn collect_body_assigned_idents(stmts: &[Stmt], out: &mut HashSet<String>) {
        for s in stmts {
            match &s.kind {
                StmtKind::TypedLet { name, .. } => {
                    out.insert(name.clone());
                }
                StmtKind::Assign { target, .. } => match target {
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(n),
                        ..
                    }) => {
                        out.insert(n.clone());
                    }
                    AssignTarget::Tuple(names) => {
                        for n in names {
                            out.insert(n.clone());
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            if let ExprKind::Ident(n) = &t.kind {
                                out.insert(n.clone());
                            }
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        for (_, local_name) in fields {
                            out.insert(local_name.clone());
                        }
                    }
                    _ => {}
                },
                StmtKind::For { body, .. }
                | StmtKind::While { body, .. }
                | StmtKind::Defer(body) => {
                    Self::collect_body_assigned_idents(body, out);
                }
                StmtKind::Expr(e) => {
                    Self::collect_expr_assigned_idents(e, out);
                }
                _ => {}
            }
        }
    }

    fn collect_expr_assigned_idents(expr: &Expr, out: &mut HashSet<String>) {
        match &expr.kind {
            ExprKind::If {
                then_branch,
                elsifs,
                else_branch,
                ..
            } => {
                Self::collect_body_assigned_idents(then_branch, out);
                for (_, b) in elsifs {
                    Self::collect_body_assigned_idents(b, out);
                }
                if let Some(eb) = else_branch {
                    Self::collect_body_assigned_idents(eb, out);
                }
            }
            ExprKind::Match { arms, .. } => {
                for a in arms {
                    Self::collect_body_assigned_idents(&a.body, out);
                }
            }
            ExprKind::OrControl {
                fallback: OrFallback::Block(stmts),
                ..
            }
            | ExprKind::TrustedBlock { body: stmts, .. } => {
                Self::collect_body_assigned_idents(stmts, out);
            }
            ExprKind::Call { block: Some(blk), .. } => {
                Self::collect_body_assigned_idents(&blk.body, out);
            }
            _ => {}
        }
    }

    fn try_emit_parallel_while(
        &mut self,
        cond: &Expr,
        body: &[Stmt],
        par_info: &ParallelLoopInfo,
        is_vec: bool,
        fctx: &mut FnEmitCtx,
    ) -> bool {
        if fctx.owner.is_some() {
            return false;
        }
        let Some(idx_slot) = fctx.locals.get(&par_info.induction_var).cloned() else {
            return false;
        };
        if idx_slot.ty != CgTy::I64 {
            return false;
        }
        let Some(acc_slot) = fctx.locals.get(&par_info.reduction_var).cloned() else {
            return false;
        };
        let (acc_ty, acc_ll, id_lit, rt_fn, combiner) = match par_info.reduction_op {
            ReductionOp::AddI64 => (
                CgTy::I64,
                "i64",
                "0",
                "dm_par_reduce_i64",
                "dm_combine_add_i64",
            ),
            ReductionOp::MulI64 => (
                CgTy::I64,
                "i64",
                "1",
                "dm_par_reduce_i64",
                "dm_combine_mul_i64",
            ),
            ReductionOp::AddF64 => (
                CgTy::F64,
                "double",
                "0.0",
                "dm_par_reduce_f64",
                "dm_combine_add_f64",
            ),
            ReductionOp::MulF64 => (
                CgTy::F64,
                "double",
                "1.0",
                "dm_par_reduce_f64",
                "dm_combine_mul_f64",
            ),
        };
        if acc_slot.ty != acc_ty {
            return false;
        }

        // Reject any unexpected control flow or outer-variable shadowing inside body.
        for s in body {
            if matches!(
                s.kind,
                StmtKind::Return { .. }
                    | StmtKind::Break { .. }
                    | StmtKind::Next { .. }
                    | StmtKind::Defer(_)
            ) {
                return false;
            }
        }
        let mut body_assigned = HashSet::new();
        Self::collect_body_assigned_idents(body, &mut body_assigned);
        body_assigned.remove(&par_info.induction_var);
        body_assigned.remove(&par_info.reduction_var);
        for assigned in &body_assigned {
            if fctx.locals.contains_key(assigned) {
                return false;
            }
        }

        let mut ref_names = HashSet::new();
        for s in body {
            Self::collect_stmt_idents(s, &mut ref_names);
        }
        let mut captures: Vec<(String, LocalSlot)> = Vec::new();
        for name in ref_names {
            if name == par_info.induction_var
                || name == par_info.reduction_var
                || body_assigned.contains(&name)
            {
                continue;
            }
            if let Some(slot) = fctx.locals.get(&name) {
                if matches!(slot.ty, CgTy::TaskScope | CgTy::TaskHandle(_) | CgTy::Void) {
                    return false;
                }
                captures.push((name, slot.clone()));
            }
        }
        captures.sort_by(|a, b| a.0.cmp(&b.0));

        let par_id = self.par_counter;
        self.par_counter += 1;
        let chunk_fn_name = format!("dm_par_chunk_{par_id}");
        let env_ty_name = format!("%par_env_{par_id}");

        // Outline `@dm_par_chunk_<id>(i64 %lo, i64 %hi, ptr %env)`
        let parent_body = std::mem::take(&mut self.body_ir);
        let parent_allocas = std::mem::take(&mut self.entry_allocas);

        let mut chunk_fctx = FnEmitCtx {
            fn_name: chunk_fn_name.clone(),
            llvm_name: chunk_fn_name.clone(),
            is_tail_recursive: false,
            is_verified: false,
            in_trusted_block: false,
            immutable_param_bounds: HashMap::new(),
            owner: None,
            ret_ty: acc_ty.clone(),
            ret_binding: "result".to_string(),
            locals: HashMap::new(),
            old_snapshots: HashMap::new(),
            contracts: Vec::new(),
            defers: Vec::new(),
            drop_scopes: vec![Vec::new()],
            task_scopes: Vec::new(),
            loop_stack: Vec::new(),
            yield_stack: Vec::new(),
            inline_ret_stack: Vec::new(),
            narrowed_option_origins: HashMap::new(),
            terminated: false,
            subst: fctx.subst.clone(),
            expected_ty: None,
        };

        let local_idx_ptr = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {local_idx_ptr} = alloca i64").unwrap();
        writeln!(self.body_ir, "  store i64 %lo, ptr {local_idx_ptr}").unwrap();
        chunk_fctx.locals.insert(
            par_info.induction_var.clone(),
            LocalSlot {
                ptr: local_idx_ptr.clone(),
                ty: CgTy::I64,
            },
        );

        let local_acc_ptr = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {local_acc_ptr} = alloca {acc_ll}").unwrap();
        writeln!(self.body_ir, "  store {acc_ll} {id_lit}, ptr {local_acc_ptr}").unwrap();
        chunk_fctx.locals.insert(
            par_info.reduction_var.clone(),
            LocalSlot {
                ptr: local_acc_ptr.clone(),
                ty: acc_ty.clone(),
            },
        );

        for (i, (cname, slot)) in captures.iter().enumerate() {
            let gep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 {i}"
            )
            .unwrap();
            if slot.ty.is_aggregate() {
                let agg_ptr = self.fresh_tmp();
                writeln!(self.body_ir, "  {agg_ptr} = load ptr, ptr {gep}").unwrap();
                chunk_fctx.locals.insert(
                    cname.clone(),
                    LocalSlot {
                        ptr: agg_ptr,
                        ty: slot.ty.clone(),
                    },
                );
            } else {
                chunk_fctx.locals.insert(
                    cname.clone(),
                    LocalSlot {
                        ptr: gep,
                        ty: slot.ty.clone(),
                    },
                );
            }
        }

        let par_cond = self.fresh_lbl("par_c");
        let par_body = self.fresh_lbl("par_b");
        let par_end = self.fresh_lbl("par_e");
        let chunk_md = self.alloc_loop_vectorize_md();

        writeln!(self.body_ir, "  br label %{par_cond}").unwrap();
        writeln!(self.body_ir, "{par_cond}:").unwrap();
        let i_cur = self.fresh_tmp();
        let cmp = self.fresh_tmp();
        writeln!(self.body_ir, "  {i_cur} = load i64, ptr {local_idx_ptr}").unwrap();
        writeln!(self.body_ir, "  {cmp} = icmp slt i64 {i_cur}, %hi").unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{par_body}, label %{par_end}"
        )
        .unwrap();

        writeln!(self.body_ir, "{par_body}:").unwrap();
        chunk_fctx.drop_scopes.push(Vec::new());
        for s in body {
            self.emit_stmt(s, &mut chunk_fctx);
        }
        let body_drops = chunk_fctx.drop_scopes.pop().unwrap_or_default();
        if !chunk_fctx.terminated {
            self.emit_drop_scope_vars(&body_drops);
            writeln!(self.body_ir, "  br label %{par_cond}{chunk_md}").unwrap();
        }
        writeln!(self.body_ir, "{par_end}:").unwrap();
        let final_acc = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {final_acc} = load {acc_ll}, ptr {local_acc_ptr}"
        )
        .unwrap();
        writeln!(self.body_ir, "  ret {acc_ll} {final_acc}").unwrap();

        let chunk_body = std::mem::replace(&mut self.body_ir, parent_body);
        let chunk_allocas = std::mem::replace(&mut self.entry_allocas, parent_allocas);

        if !captures.is_empty() {
            let env_fields: Vec<String> = captures
                .iter()
                .map(|(_, slot)| {
                    if slot.ty.is_aggregate() {
                        "ptr".to_string()
                    } else {
                        slot.ty.llvm_slot_name(self.opts.target)
                    }
                })
                .collect();
            self.extra_types
                .push(format!("{env_ty_name} = type {{ {} }}", env_fields.join(", ")));
        }

        writeln!(
            self.outlined_fns,
            "\ndefine internal {acc_ll} @{chunk_fn_name}(i64 %lo, i64 %hi, ptr %env) #0 {{"
        )
        .unwrap();
        writeln!(self.outlined_fns, "entry:").unwrap();
        self.outlined_fns.push_str(&chunk_allocas);
        self.outlined_fns.push_str(&chunk_body);
        writeln!(self.outlined_fns, "}}").unwrap();

        // Emit runtime threshold check & parallel fast-path / sequential fallback
        let start_v = self.load_slot(&idx_slot);
        let end_raw = self.emit_expr(&par_info.end_expr, fctx);
        let end_v = self.coerce_val(end_raw, &CgTy::I64);
        let trip = self.fresh_tmp();
        let use_par = self.fresh_tmp();
        let thresh = self.opts.parallel_threshold.max(1);
        writeln!(
            self.body_ir,
            "  {trip} = sub i64 {}, {}",
            end_v.reg, start_v.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  {use_par} = icmp sge i64 {trip}, {thresh}").unwrap();

        let fast_lbl = self.fresh_lbl("par_fast");
        let seq_lbl = self.fresh_lbl("par_seq");
        let done_lbl = self.fresh_lbl("par_done");
        writeln!(
            self.body_ir,
            "  br i1 {use_par}, label %{fast_lbl}, label %{seq_lbl}"
        )
        .unwrap();

        // Parallel fast path
        writeln!(self.body_ir, "{fast_lbl}:").unwrap();
        let env_ptr = if captures.is_empty() {
            "null".to_string()
        } else {
            let ep = self.fresh_tmp();
            writeln!(self.entry_allocas, "  {ep} = alloca {env_ty_name}").unwrap();
            for (i, (_, slot)) in captures.iter().enumerate() {
                let cgep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {cgep} = getelementptr inbounds {env_ty_name}, ptr {ep}, i32 0, i32 {i}"
                )
                .unwrap();
                if slot.ty.is_aggregate() {
                    writeln!(self.body_ir, "  store ptr {}, ptr {cgep}", slot.ptr).unwrap();
                } else {
                    let cap_val = self.load_slot(slot);
                    self.store_into_ptr(&cgep, &cap_val);
                }
            }
            ep
        };

        let g_div = self.fresh_tmp();
        let g_cmp = self.fresh_tmp();
        let grain = self.fresh_tmp();
        writeln!(self.body_ir, "  {g_div} = sdiv i64 {trip}, 32").unwrap();
        writeln!(self.body_ir, "  {g_cmp} = icmp sgt i64 {g_div}, 1024").unwrap();
        writeln!(
            self.body_ir,
            "  {grain} = select i1 {g_cmp}, i64 {g_div}, i64 1024"
        )
        .unwrap();

        let par_res = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {par_res} = call {acc_ll} @{rt_fn}(i64 {}, i64 {}, i64 {grain}, {acc_ll} {id_lit}, ptr @{chunk_fn_name}, ptr @{combiner}, ptr {env_ptr})",
            start_v.reg, end_v.reg
        )
        .unwrap();

        let old_acc = self.load_slot(&acc_slot);
        let merged = self.fresh_tmp();
        let fmf = self.fmf();
        match par_info.reduction_op {
            ReductionOp::AddI64 => {
                writeln!(self.body_ir, "  {merged} = add i64 {}, {par_res}", old_acc.reg).unwrap();
            }
            ReductionOp::MulI64 => {
                writeln!(self.body_ir, "  {merged} = mul i64 {}, {par_res}", old_acc.reg).unwrap();
            }
            ReductionOp::AddF64 => {
                writeln!(
                    self.body_ir,
                    "  {merged} = fadd {fmf}double {}, {par_res}",
                    old_acc.reg
                )
                .unwrap();
            }
            ReductionOp::MulF64 => {
                writeln!(
                    self.body_ir,
                    "  {merged} = fmul {fmf}double {}, {par_res}",
                    old_acc.reg
                )
                .unwrap();
            }
        }
        writeln!(
            self.body_ir,
            "  store {acc_ll} {merged}, ptr {}",
            acc_slot.ptr
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  store i64 {}, ptr {}",
            end_v.reg, idx_slot.ptr
        )
        .unwrap();
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();

        // Sequential fallback
        writeln!(self.body_ir, "{seq_lbl}:").unwrap();
        self.emit_sequential_while(cond, &[], body, is_vec, fctx);
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();

        writeln!(self.body_ir, "{done_lbl}:").unwrap();
        true
    }

    fn emit_guarded<F>(&mut self, guard: &PostfixGuard, fctx: &mut FnEmitCtx, action: F)
    where
        F: FnOnce(&mut Self, &mut FnEmitCtx),
    {
        let (cond_expr, invert) = match guard {
            PostfixGuard::If(c) => (c, false),
            PostfixGuard::Unless(c) => (c, true),
        };
        let cv = self.emit_expr(cond_expr, fctx);
        let mut ci1 = self.coerce_to_i1(&cv);
        if invert {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = xor i1 {}, true", ci1.reg).unwrap();
            ci1 = Val { reg: t, ty: CgTy::I1 };
        }
        let then_lbl = self.fresh_lbl("guard_do");
        let cont_lbl = self.fresh_lbl("guard_cont");
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{then_lbl}, label %{cont_lbl}",
            ci1.reg
        )
        .unwrap();
        writeln!(self.body_ir, "{then_lbl}:").unwrap();
        let taken_narrows = if invert {
            Self::extract_narrowings_when_false(cond_expr)
        } else {
            Self::extract_narrowings_when_true(cond_expr)
        };
        let guard_saved = self.push_option_narrowings(&taken_narrows, fctx);
        action(self, fctx);
        Self::pop_option_narrowings(guard_saved, fctx);
        if !fctx.terminated {
            writeln!(self.body_ir, "  br label %{cont_lbl}").unwrap();
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{cont_lbl}:").unwrap();
    }

    fn alloc_and_init_slot(&mut self, v: &Val) -> LocalSlot {
        let p = self.fresh_tmp();
        let lt = v.ty.llvm_name(self.opts.target);
        writeln!(self.entry_allocas, "  {p} = alloca {lt}").unwrap();
        self.store_into_ptr(&p, v);
        LocalSlot {
            ptr: p,
            ty: v.ty.clone(),
        }
    }

    fn store_into_ptr(&mut self, dst: &str, v: &Val) {
        if v.ty.is_aggregate() {
            if dst != v.reg {
                self.emit_memcpy(dst, &v.reg, &v.ty);
            }
        } else if !matches!(v.ty, CgTy::Void) {
            let lt = v.ty.llvm_name(self.opts.target);
            writeln!(self.body_ir, "  store {lt} {}, ptr {dst}", v.reg).unwrap();
        }
    }

    fn emit_lvalue_ptr(&mut self, expr: &Expr, fctx: &mut FnEmitCtx) -> Option<(String, CgTy)> {
        match &expr.kind {
            ExprKind::Ident(name) => fctx.locals.get(name).map(|s| (s.ptr.clone(), s.ty.clone())),
            ExprKind::FieldRef(field) => {
                let owner = fctx.owner.clone()?;
                let layout = self.structs.get(&owner)?.clone();
                let (idx, (_, fty)) = layout
                    .fields
                    .iter()
                    .enumerate()
                    .find(|(_, (n, _))| n == field)?;
                let self_ptr = fctx
                    .locals
                    .get("self")
                    .map(|s| s.ptr.as_str())
                    .unwrap_or("%self");
                let gep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {gep} = getelementptr inbounds %struct.{owner}, ptr {self_ptr}, i32 0, i32 {idx}"
                )
                .unwrap();
                Some((gep, fty.clone()))
            }
            ExprKind::FieldAccess { base, field, .. } => {
                let (bptr, bty) = self.emit_lvalue_ptr(base, fctx)?;
                if let CgTy::Struct(sname) = bty {
                    let layout = self.structs.get(&sname)?.clone();
                    let (idx, (_, fty)) = layout
                        .fields
                        .iter()
                        .enumerate()
                        .find(|(_, (n, _))| n == field)?;
                    let gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %struct.{sname}, ptr {bptr}, i32 0, i32 {idx}"
                    )
                    .unwrap();
                    return Some((gep, fty.clone()));
                }
                None
            }
            ExprKind::Index { base, index } => {
                let (bptr, bty) = self.emit_lvalue_ptr(base, fctx)?;
                let idx_val = self.emit_expr(index, fctx);
                match bty {
                    CgTy::FixedArray(elem, n) => {
                        let iv = self.coerce_val(idx_val, &CgTy::I64);
                        let gep = self.fresh_tmp();
                        let lt = elem.llvm_slot_name(self.opts.target);
                        writeln!(
                            self.body_ir,
                            "  {gep} = getelementptr inbounds [{n} x {lt}], ptr {bptr}, i64 0, i64 {}",
                            iv.reg
                        )
                        .unwrap();
                        Some((gep, *elem))
                    }
                    CgTy::DmArray(elem) => {
                        let iv = self.coerce_size(idx_val);
                        let sz = self.opts.target.size_ty();
                        let ptr = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {ptr} = call ptr @dm_array_get_ptr(ptr {bptr}, {sz} {})",
                            iv.reg
                        )
                        .unwrap();
                        Some((ptr, *elem))
                    }
                    CgTy::DmPool(elem) => {
                        let ptr = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {ptr} = call ptr @dm_rt_pool_get_ptr(ptr {bptr}, ptr {})",
                            idx_val.reg
                        )
                        .unwrap();
                        Some((ptr, *elem))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    // ==================== Expressions ====================

    fn emit_expr(&mut self, expr: &Expr, fctx: &mut FnEmitCtx) -> Val {
        match &expr.kind {
            ExprKind::IntLit(raw) => {
                let val = parse_int_literal(raw).unwrap_or(0);
                let ty = if raw.ends_with("_u8") {
                    CgTy::U8
                } else if raw.ends_with("_u16") {
                    CgTy::U16
                } else if raw.ends_with("_u32") {
                    CgTy::U32
                } else if raw.ends_with("_u64") {
                    CgTy::U64
                } else if raw.ends_with("_i8") {
                    CgTy::I8
                } else if raw.ends_with("_i16") {
                    CgTy::I16
                } else if raw.ends_with("_i32") {
                    CgTy::I32
                } else {
                    CgTy::I64
                };
                Val {
                    reg: val.to_string(),
                    ty,
                }
            }
            ExprKind::FloatLit(raw) => {
                let (body, is_f32) = if let Some(b) = raw.strip_suffix("_f32") {
                    (b, true)
                } else if let Some(b) = raw.strip_suffix("_f64") {
                    (b, false)
                } else {
                    (raw.as_str(), false)
                };
                let clean = body.replace('_', "");
                if is_f32 {
                    let parsed = clean.parse::<f32>().unwrap_or(0.0);
                    let bits = (parsed as f64).to_bits();
                    Val {
                        reg: format!("0x{bits:016X}"),
                        ty: CgTy::F32,
                    }
                } else {
                    let formatted = if let Ok(v) = clean.parse::<f64>() {
                        if clean.contains('.') && !clean.contains(['e', 'E']) {
                            clean
                        } else {
                            format!("0x{:016X}", v.to_bits())
                        }
                    } else if clean.contains('.') {
                        clean
                    } else {
                        format!("{clean}.0")
                    };
                    Val {
                        reg: formatted,
                        ty: CgTy::F64,
                    }
                }
            }
            ExprKind::CharLit(c) => Val {
                reg: (*c as u32).to_string(),
                ty: CgTy::Char,
            },
            ExprKind::BoolLit(b) => Val {
                reg: if *b { "true" } else { "false" }.to_string(),
                ty: CgTy::I1,
            },
            ExprKind::Nil => {
                let opt_ty = match &fctx.expected_ty {
                    Some(CgTy::Option(inner)) => CgTy::Option(inner.clone()),
                    _ => CgTy::Option(Box::new(CgTy::Void)),
                };
                self.zero_val(&opt_ty)
            }
            ExprKind::StringLit(s) => {
                let (gsym, len) = self.intern_cstring(s);
                let out = self.alloc_agg(&CgTy::DmString);
                let sz = self.opts.target.size_ty();
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_from_static(ptr {}, ptr {gsym}, {sz} {len})",
                    out.reg
                )
                .unwrap();
                out
            }
            ExprKind::InterpolatedString(parts) => {
                let buf = self.alloc_agg(&CgTy::DmStringBuf);
                writeln!(self.body_ir, "  call void @dm_rt_strbuf_new(ptr {})", buf.reg).unwrap();
                self.emit_push_interp_parts(&buf.reg, parts, fctx);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_strbuf_freeze(ptr {}, ptr {})",
                    out.reg, buf.reg
                )
                .unwrap();
                out
            }
            ExprKind::Ident(name) => {
                if let Some(slot) = fctx.locals.get(name).cloned() {
                    return self.load_slot(&slot);
                }
                if name == "None" {
                    let opt_ty = match &fctx.expected_ty {
                        Some(CgTy::Option(inner)) => CgTy::Option(inner.clone()),
                        _ => CgTy::Option(Box::new(CgTy::Void)),
                    };
                    return self.zero_val(&opt_ty);
                }
                if name == "Unit" {
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                if let Some(cv) = self.emit_const_ident_val(name, fctx) {
                    return cv;
                }
                // 0-arg method on `self`
                if let Some(owner) = fctx.owner.clone() {
                    let self_ptr = fctx
                        .locals
                        .get("self")
                        .map(|s| s.ptr.clone())
                        .unwrap_or_else(|| "%self".to_string());
                    if let Some(meta) = self
                        .method_metas
                        .get(&(owner.clone(), name.clone()))
                        .cloned()
                        .or_else(|| self.ensure_generic_method(&owner, name))
                    {
                        return self.emit_direct_call(&meta, Some(&self_ptr), &[], fctx);
                    }
                }
                // Free function (module-local first, then global public):
                // - If it takes >= 1 params, OR a `Fn(...)` value is expected, return its function pointer `@name`.
                // - Otherwise (0-arg function in value context), keep Ruby 0-arg call ergonomics!
                if let Some(meta) = self
                    .module_fn_metas
                    .get(&(self.current_module.clone(), name.clone()))
                    .cloned()
                    .or_else(|| self.fn_metas.get(name).cloned())
                {
                    let want_fn_ref = !meta.params.is_empty()
                        || matches!(fctx.expected_ty, Some(CgTy::Fn { .. }));
                    if want_fn_ref {
                        let p_tys: Vec<CgTy> =
                            meta.params.iter().map(|(_, _, t)| t.clone()).collect();
                        return Val {
                            reg: format!("@{}", meta.llvm_name),
                            ty: CgTy::Fn {
                                params: p_tys,
                                ret: Box::new(meta.ret.clone()),
                            },
                        };
                    }
                    return self.emit_direct_call(&meta, None, &[], fctx);
                }
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                }
            }
            ExprKind::FieldRef(_) => {
                if let Some((ptr, ty)) = self.emit_lvalue_ptr(expr, fctx) {
                    self.load_slot(&LocalSlot { ptr, ty })
                } else {
                    Val {
                        reg: "0".to_string(),
                        ty: CgTy::I64,
                    }
                }
            }
            ExprKind::Path { base, member } => {
                if let Some(b) = self.resolve_type_expr_ident(base, Some(fctx)) {
                    match (b.as_str(), member.as_str()) {
                        ("Int64" | "Int", "MIN") => {
                            return Val {
                                reg: i64::MIN.to_string(),
                                ty: CgTy::I64,
                            };
                        }
                        ("Int64" | "Int", "MAX") => {
                            return Val {
                                reg: i64::MAX.to_string(),
                                ty: CgTy::I64,
                            };
                        }
                        ("UInt64" | "UInt", "MAX") => {
                            return Val {
                                reg: "-1".to_string(),
                                ty: CgTy::U64,
                            };
                        }
                        _ => {}
                    }
                    if let Some(elayout) = self.payload_enums.get(&b).cloned() {
                        if let Some(&(tag, _)) = elayout.variants.get(member) {
                            let pty = CgTy::PayloadEnum(b.clone());
                            let out = self.zero_val(&pty);
                            let tgep = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {tgep} = getelementptr inbounds %enum.{b}, ptr {}, i32 0, i32 0",
                                out.reg
                            )
                            .unwrap();
                            writeln!(self.body_ir, "  store i32 {tag}, ptr {tgep}").unwrap();
                            return out;
                        }
                    }
                    if let Some(en) = self.enums.get(&b) {
                        if let Some(&tag) = en.get(member) {
                            return Val {
                                reg: tag.to_string(),
                                ty: CgTy::Enum(b.clone()),
                            };
                        }
                    }
                }
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                }
            }
            ExprKind::ArrayLit(elems) => {
                let has_spread = elems.iter().any(|e| matches!(e.kind, ExprKind::Spread(_)));
                if !has_spread {
                    let first_val = elems.first().map(|e| self.emit_expr(e, fctx));
                    let elem_ty = first_val
                        .as_ref()
                        .map(|v| v.ty.clone())
                        .or_else(|| match &fctx.expected_ty {
                            Some(CgTy::DmArray(t)) => Some((**t).clone()),
                            _ => None,
                        })
                        .unwrap_or(CgTy::I64);
                    let arr_ty = CgTy::DmArray(Box::new(elem_ty.clone()));
                    let arr = self.alloc_agg(&arr_ty);
                    let esz = elem_ty
                        .byte_size(self.opts.target, &self.structs, &self.payload_enums)
                        .max(1);
                    let sz = self.opts.target.size_ty();
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_array_with_capacity(ptr {}, {sz} {esz}, {sz} {})",
                        arr.reg,
                        elems.len().max(4)
                    )
                    .unwrap();
                    let elem_droppable = self.is_droppable(&elem_ty);
                    if let Some(fv) = first_val {
                        if elem_droppable {
                            self.mark_expr_escaped(&elems[0], fctx);
                        }
                        let s = self.store_to_slot(&fv);
                        writeln!(
                            self.body_ir,
                            "  call void @dm_array_push(ptr {}, ptr {})",
                            arr.reg, s.ptr
                        )
                        .unwrap();
                    }
                    for e in elems.iter().skip(1) {
                        let v = self.emit_expr(e, fctx);
                        if elem_droppable {
                            self.mark_expr_escaped(e, fctx);
                        }
                        let cv = self.coerce_val(v, &elem_ty);
                        let s = self.store_to_slot(&cv);
                        writeln!(
                            self.body_ir,
                            "  call void @dm_array_push(ptr {}, ptr {})",
                            arr.reg, s.ptr
                        )
                        .unwrap();
                    }
                    arr
                } else {
                    // Array literal containing `...spread` elements
                    let mut pre_eval: Vec<(bool, Val)> = Vec::with_capacity(elems.len());
                    for e in elems {
                        match &e.kind {
                            ExprKind::Spread(inner) => {
                                let sv = self.emit_expr(inner, fctx);
                                pre_eval.push((true, sv));
                            }
                            _ => {
                                let v = self.emit_expr(e, fctx);
                                pre_eval.push((false, v));
                            }
                        }
                    }
                    let elem_ty = pre_eval
                        .iter()
                        .find_map(|(is_sp, v)| {
                            if *is_sp {
                                match &v.ty {
                                    CgTy::DmArray(t) | CgTy::FixedArray(t, _) => Some((**t).clone()),
                                    _ => None,
                                }
                            } else {
                                Some(v.ty.clone())
                            }
                        })
                        .or_else(|| match &fctx.expected_ty {
                            Some(CgTy::DmArray(t)) => Some((**t).clone()),
                            _ => None,
                        })
                        .unwrap_or(CgTy::I64);
                    let arr_ty = CgTy::DmArray(Box::new(elem_ty.clone()));
                    let arr = self.alloc_agg(&arr_ty);
                    let esz = elem_ty
                        .byte_size(self.opts.target, &self.structs, &self.payload_enums)
                        .max(1);
                    let sz = self.opts.target.size_ty();
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_array_with_capacity(ptr {}, {sz} {esz}, {sz} {})",
                        arr.reg,
                        elems.len().max(4)
                    )
                    .unwrap();
                    let elem_droppable = self.is_droppable(&elem_ty);
                    for (idx_e, (is_sp, v)) in pre_eval.into_iter().enumerate() {
                        if is_sp {
                            self.emit_push_spread_into_array(&arr.reg, &elem_ty, &v);
                        } else {
                            if elem_droppable {
                                self.mark_expr_escaped(&elems[idx_e], fctx);
                            }
                            let cv = self.coerce_val(v, &elem_ty);
                            let s = self.store_to_slot(&cv);
                            writeln!(
                                self.body_ir,
                                "  call void @dm_array_push(ptr {}, ptr {})",
                                arr.reg, s.ptr
                            )
                            .unwrap();
                        }
                    }
                    arr
                }
            }
            ExprKind::Tuple(elems) => {
                let vals: Vec<Val> = elems
                    .iter()
                    .map(|e| {
                        let v = self.emit_expr(e, fctx);
                        if self.is_droppable(&v.ty) {
                            self.mark_expr_escaped(e, fctx);
                        }
                        v
                    })
                    .collect();
                let tty = CgTy::Tuple(vals.iter().map(|v| v.ty.clone()).collect());
                let out = self.alloc_agg(&tty);
                let lt = tty.llvm_name(self.opts.target);
                for (i, v) in vals.iter().enumerate() {
                    let gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds {lt}, ptr {}, i32 0, i32 {i}",
                        out.reg
                    )
                    .unwrap();
                    self.store_into_ptr(&gep, v);
                }
                out
            }
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Neg => {
                    let v = self.emit_expr(inner, fctx);
                    let t = self.fresh_tmp();
                    if v.ty.is_float() {
                        writeln!(
                            self.body_ir,
                            "  {t} = fneg {} {}",
                            v.ty.llvm_name(self.opts.target),
                            v.reg
                        )
                        .unwrap();
                    } else {
                        writeln!(
                            self.body_ir,
                            "  {t} = sub {} 0, {}",
                            v.ty.llvm_name(self.opts.target),
                            v.reg
                        )
                        .unwrap();
                    }
                    Val { reg: t, ty: v.ty }
                }
                UnaryOp::Not => {
                    let v = self.emit_expr(inner, fctx);
                    let b = self.coerce_to_i1(&v);
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = xor i1 {}, true", b.reg).unwrap();
                    Val {
                        reg: t,
                        ty: CgTy::I1,
                    }
                }
                UnaryOp::Take => {
                    let v = self.emit_expr(inner, fctx);
                    self.mark_expr_escaped(inner, fctx);
                    v
                }
                UnaryOp::Mut => self.emit_expr(inner, fctx),
                UnaryOp::Try => self.emit_try_expr(inner, fctx),
            },
            ExprKind::Binary { op, left, right } => {
                // Lazy null/none coalescing `opt ?? fallback`
                if *op == BinOp::Coalesce {
                    return self.emit_coalesce(left, right, fctx);
                }
                // Membership operator `x in container` (Range / Tuple / Array / Str / Map / Set)
                if *op == BinOp::In {
                    return self.emit_in_op(left, right, fctx);
                }
                // Option nil comparison `x == nil`, `x != nil`, `x == None`, `x != None`
                if matches!(op, BinOp::Eq | BinOp::Ne) {
                    if Self::is_nil_or_none_expr(right) {
                        if let ExprKind::Ident(name) = &left.kind {
                            if let Some(orig) = fctx.narrowed_option_origins.get(name).cloned() {
                                let opt_ll = orig.ty.llvm_name(self.opts.target);
                                let tag = self.load_tag_i8(&opt_ll, &orig.ptr);
                                let t = self.fresh_tmp();
                                let pred = if *op == BinOp::Eq { "eq" } else { "ne" };
                                writeln!(self.body_ir, "  {t} = icmp {pred} i8 {tag}, 0").unwrap();
                                return Val { reg: t, ty: CgTy::I1 };
                            }
                        }
                        let prev = fctx.expected_ty.take();
                        let lv = self.emit_expr(left, fctx);
                        fctx.expected_ty = prev;
                        if matches!(lv.ty, CgTy::Option(_)) {
                            let opt_ll = lv.ty.llvm_name(self.opts.target);
                            let tag = self.load_tag_i8(&opt_ll, &lv.reg);
                            let t = self.fresh_tmp();
                            let pred = if *op == BinOp::Eq { "eq" } else { "ne" };
                            writeln!(self.body_ir, "  {t} = icmp {pred} i8 {tag}, 0").unwrap();
                            return Val { reg: t, ty: CgTy::I1 };
                        }
                        let rv = self.emit_expr(right, fctx);
                        return self.emit_binop(*op, lv, rv);
                    } else if Self::is_nil_or_none_expr(left) {
                        if let ExprKind::Ident(name) = &right.kind {
                            if let Some(orig) = fctx.narrowed_option_origins.get(name).cloned() {
                                let opt_ll = orig.ty.llvm_name(self.opts.target);
                                let tag = self.load_tag_i8(&opt_ll, &orig.ptr);
                                let t = self.fresh_tmp();
                                let pred = if *op == BinOp::Eq { "eq" } else { "ne" };
                                writeln!(self.body_ir, "  {t} = icmp {pred} i8 {tag}, 0").unwrap();
                                return Val { reg: t, ty: CgTy::I1 };
                            }
                        }
                        let prev = fctx.expected_ty.take();
                        let rv = self.emit_expr(right, fctx);
                        fctx.expected_ty = prev;
                        if matches!(rv.ty, CgTy::Option(_)) {
                            let opt_ll = rv.ty.llvm_name(self.opts.target);
                            let tag = self.load_tag_i8(&opt_ll, &rv.reg);
                            let t = self.fresh_tmp();
                            let pred = if *op == BinOp::Eq { "eq" } else { "ne" };
                            writeln!(self.body_ir, "  {t} = icmp {pred} i8 {tag}, 0").unwrap();
                            return Val { reg: t, ty: CgTy::I1 };
                        }
                        let lv = self.emit_expr(left, fctx);
                        return self.emit_binop(*op, lv, rv);
                    }
                }
                // Short-circuiting logical `&&` and `||`
                if matches!(op, BinOp::And | BinOp::Or) {
                    let is_and = matches!(op, BinOp::And);
                    let lv = self.emit_expr(left, fctx);
                    let li1 = self.coerce_to_i1(&lv);
                    let res_slot = self.alloc_and_init_slot(&li1);
                    let rhs_lbl = self.fresh_lbl("sc_rhs");
                    let end_lbl = self.fresh_lbl("sc_end");
                    if is_and {
                        writeln!(
                            self.body_ir,
                            "  br i1 {}, label %{rhs_lbl}, label %{end_lbl}",
                            li1.reg
                        )
                        .unwrap();
                    } else {
                        writeln!(
                            self.body_ir,
                            "  br i1 {}, label %{end_lbl}, label %{rhs_lbl}",
                            li1.reg
                        )
                        .unwrap();
                    }
                    writeln!(self.body_ir, "{rhs_lbl}:").unwrap();
                    let rhs_narrows = if is_and {
                        Self::extract_narrowings_when_true(left)
                    } else {
                        Self::extract_narrowings_when_false(left)
                    };
                    let rhs_saved = self.push_option_narrowings(&rhs_narrows, fctx);
                    let rv = self.emit_expr(right, fctx);
                    Self::pop_option_narrowings(rhs_saved, fctx);
                    if !fctx.terminated {
                        let ri1 = self.coerce_to_i1(&rv);
                        self.store_into_ptr(&res_slot.ptr, &ri1);
                        writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
                    }
                    fctx.terminated = false;
                    writeln!(self.body_ir, "{end_lbl}:").unwrap();
                    return self.load_slot(&res_slot);
                }
                // Fused `StringBuf << "<li>#{x}</li>"` (zero temp String allocations!)
                if *op == BinOp::Shl {
                    if let Some((bptr, CgTy::DmStringBuf)) = self.emit_lvalue_ptr(left, fctx) {
                        if let ExprKind::InterpolatedString(parts) = &right.kind {
                            self.emit_push_interp_parts(&bptr, parts, fctx);
                        } else {
                            let rv = self.emit_expr(right, fctx);
                            self.emit_strbuf_push_val(&bptr, rv);
                        }
                        return Val {
                            reg: bptr,
                            ty: CgTy::DmStringBuf,
                        };
                    }
                }
                let lv = self.emit_expr(left, fctx);
                let rv = self.emit_expr(right, fctx);
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    self.emit_verified_div_assumes(&lv, &rv, fctx);
                }
                if matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul)
                    && fctx.is_verified
                    && !fctx.in_trusted_block
                    && !self.opts.runtime_contracts
                    && self.opts.opt_level.llvm_numeric() >= 2
                    && lv.ty.is_int()
                    && rv.ty.is_int()
                {
                    let (nsw, nuw) = self.proven_int_op_nowrap(*op, left, right, &lv.ty, &rv.ty, fctx);
                    if nsw || nuw {
                        self.stats.nsw_nuw_ops += 1;
                        return self.emit_binop_with_flags(*op, lv, rv, nsw, nuw);
                    }
                }
                self.emit_binop(*op, lv, rv)
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav,
            } => {
                if *safe_nav {
                    let prev_exp = fctx.expected_ty.take();
                    let bval = self.emit_expr(base, fctx);
                    fctx.expected_ty = prev_exp;
                    return self.emit_safe_nav(bval, field, &[], None, fctx);
                }
                // Static 0-arg namespace calls (e.g. `Clock.now_ms`, `Clock.monotonic_ns`, `Env.args_count`, `Ffi.null`)
                if let ExprKind::Ident(tname) = &base.kind {
                    if tname == "Clock" {
                        return self.emit_clock_call(field, &[], fctx);
                    }
                    if tname == "Env" && field == "args_count" {
                        return self.emit_env_call(field, &[], fctx);
                    }
                    if tname == "Ffi" && field == "null" {
                        return Val {
                            reg: "null".to_string(),
                            ty: CgTy::RawPtr,
                        };
                    }
                    if tname == "Target" {
                        return self.emit_target_call(field);
                    }
                    if tname == "Mem"
                        && matches!(field.as_str(), "compiler_fence" | "memory_fence")
                    {
                        return self.emit_mem_call(field, &[], &[], fctx);
                    }
                    if tname == "Atomic"
                        && matches!(
                            field.as_str(),
                            "fence_acquire" | "fence_release" | "fence_seq_cst"
                        )
                    {
                        return self.emit_atomic_call(field, &[], fctx);
                    }
                }
                if let Some(target_mod) = self.resolve_module_expr(base, Some(fctx)) {
                    if let Some(cv) = self.emit_module_const(&target_mod, field, fctx) {
                        return cv;
                    }
                    if let Some(meta) = self
                        .module_fn_metas
                        .get(&(target_mod, field.clone()))
                        .cloned()
                    {
                        let want_fn_ref = !meta.params.is_empty()
                            || matches!(fctx.expected_ty, Some(CgTy::Fn { .. }));
                        if want_fn_ref {
                            let p_tys: Vec<CgTy> =
                                meta.params.iter().map(|(_, _, t)| t.clone()).collect();
                            return Val {
                                reg: format!("@{}", meta.llvm_name),
                                ty: CgTy::Fn {
                                    params: p_tys,
                                    ret: Box::new(meta.ret.clone()),
                                },
                            };
                        }
                        return self.emit_direct_call(&meta, None, &[], fctx);
                    }
                }
                if let Some(tname) = self.resolve_type_expr_ident(base, Some(fctx)) {
                    if let Some(emeta) = self
                        .extern_fns
                        .get(&(tname.clone(), field.clone()))
                        .cloned()
                    {
                        return self.emit_extern_call(&emeta, &[], fctx);
                    }
                    if let Some(meta) = self
                        .method_metas
                        .get(&(tname.clone(), field.clone()))
                        .cloned()
                    {
                        return self.emit_direct_call(&meta, Some("null"), &[], fctx);
                    }
                }
                // Static 0-arg methods on generic structs: e.g. `Map[String, Int64].new`, `mod.Set[T].new`
                if let ExprKind::Call {
                    callee: inner_callee,
                    type_args: base_targs,
                    ..
                } = &base.kind
                {
                    if let Some(bname) = self.resolve_type_expr_ident(inner_callee, Some(fctx)) {
                        if self.generic_structs.contains_key(&bname) {
                            let mangled = self.instantiate_struct_from_type_args(
                                &bname,
                                base_targs,
                                &fctx.subst,
                            );
                            if let Some(meta) = self.ensure_generic_method(&mangled, field) {
                                return self.emit_direct_call(&meta, Some("null"), &[], fctx);
                            }
                        }
                    }
                }
                // Check static constructor `StringBuf.new`, `Array[T].new`, `Pool[T].new`
                if field == "new" {
                    if let Some(v) = self.try_emit_type_constructor(base, &[], fctx) {
                        return v;
                    }
                }
                // If `base` is an Option[T] narrowed to T, still allow explicit `.unwrap` / `.some?` / `.none?`!
                if let Some(v) = self.try_emit_narrowed_option_method(base, field, fctx) {
                    return v;
                }
                let bval = self.emit_expr(base, fctx);
                self.emit_field_or_method(bval, field, &[], None, fctx)
            }
            ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } => self.emit_call(callee, type_args, args, block.as_ref(), fctx),
            ExprKind::Index { base, index } => {
                if let Some((ptr, ty)) = self.emit_lvalue_ptr(expr, fctx) {
                    return self.load_slot(&LocalSlot { ptr, ty });
                }
                let bval = self.emit_expr(base, fctx);
                match (&bval.ty, &index.kind) {
                    (
                        CgTy::DmBytes | CgTy::DmStr | CgTy::DmString,
                        ExprKind::Range {
                            start,
                            end,
                            inclusive,
                        },
                    ) => {
                        let sv = self.string_to_str(&bval);
                        let sz = self.opts.target.size_ty();
                        let s = start
                            .as_ref()
                            .map(|e| self.emit_expr(e, fctx))
                            .map(|v| self.coerce_size(v))
                            .unwrap_or(Val {
                                reg: "0".to_string(),
                                ty: CgTy::U64,
                            });
                        let e = if let Some(ee) = end {
                            let ev = self.emit_expr(ee, fctx);
                            let ez = self.coerce_size(ev);
                            if *inclusive {
                                let inc = self.fresh_tmp();
                                writeln!(self.body_ir, "  {inc} = add {sz} {}, 1", ez.reg).unwrap();
                                Val {
                                    reg: inc,
                                    ty: ez.ty,
                                }
                            } else {
                                ez
                            }
                        } else {
                            let len_t = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {len_t} = call {sz} @dm_rt_str_len(ptr {})",
                                sv.reg
                            )
                            .unwrap();
                            Val {
                                reg: len_t,
                                ty: CgTy::U64,
                            }
                        };
                        let out_ty = if matches!(bval.ty, CgTy::DmBytes) {
                            CgTy::DmBytes
                        } else {
                            CgTy::DmStr
                        };
                        let out = self.alloc_agg(&out_ty);
                        writeln!(
                            self.body_ir,
                            "  call void @dm_rt_str_slice(ptr {}, ptr {}, {sz} {}, {sz} {})",
                            out.reg, sv.reg, s.reg, e.reg
                        )
                        .unwrap();
                        out
                    }
                    (CgTy::DmBytes | CgTy::DmStr | CgTy::DmString, _) => {
                        let sv = self.string_to_str(&bval);
                        let idx = self.emit_expr(index, fctx);
                        let iv = self.coerce_size(idx);
                        let sz = self.opts.target.size_ty();
                        let t = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {t} = call i8 @dm_rt_str_byte_at(ptr {}, {sz} {})",
                            sv.reg, iv.reg
                        )
                        .unwrap();
                        Val {
                            reg: t,
                            ty: CgTy::U8,
                        }
                    }
                    (CgTy::Struct(sname), _) => {
                        if let Some(meta) = self
                            .method_metas
                            .get(&(sname.clone(), "get".to_string()))
                            .cloned()
                            .or_else(|| self.ensure_generic_method(sname, "get"))
                        {
                            let kv = self.emit_expr(index, fctx);
                            self.emit_direct_call_with_vals(&meta, Some(&bval.reg), vec![kv], fctx)
                        } else {
                            Val {
                                reg: "0".to_string(),
                                ty: CgTy::I64,
                            }
                        }
                    }
                    _ => Val {
                        reg: "0".to_string(),
                        ty: CgTy::I64,
                    },
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => self.emit_if(cond, then_branch, elsifs, else_branch.as_deref(), fctx),
            ExprKind::Match { scrutinee, arms } => self.emit_match(scrutinee, arms, fctx),
            ExprKind::OrControl { expr: inner, fallback } => {
                self.emit_or_control(inner, fallback, fctx)
            }
            ExprKind::StructUpdate { base, updates } => {
                self.emit_struct_update(base, updates, fctx)
            }
            ExprKind::MapLit(entries) => self.emit_map_lit(entries, fctx),
            ExprKind::Yield(yargs) => self.emit_yield(yargs, fctx),
            ExprKind::Spread(inner) => self.emit_expr(inner, fctx),
            ExprKind::Lambda {
                params,
                param_types,
                ret_ty,
                body,
                block_body,
            } => self.emit_lambda(
                params,
                param_types,
                ret_ty.as_ref(),
                body,
                block_body.as_deref(),
                fctx,
            ),
            ExprKind::TrustedBlock { body, .. } => {
                let prev_trusted = fctx.in_trusted_block;
                fctx.in_trusted_block = true;
                let mut last = Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
                for (i, s) in body.iter().enumerate() {
                    if i + 1 == body.len() {
                        if let StmtKind::Expr(e) = &s.kind {
                            last = self.emit_expr(e, fctx);
                            continue;
                        }
                    }
                    self.emit_stmt(s, fctx);
                }
                fctx.in_trusted_block = prev_trusted;
                last
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            },
        }
    }

    fn emit_push_interp_parts(&mut self, buf_ptr: &str, parts: &[StringPart], fctx: &mut FnEmitCtx) {
        for part in parts {
            match part {
                StringPart::Literal(lit) => {
                    let s = self.make_static_str(lit);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_strbuf_push_str(ptr {buf_ptr}, ptr {})",
                        s.reg
                    )
                    .unwrap();
                }
                StringPart::Expr(e) => {
                    let v = self.emit_expr(e, fctx);
                    self.emit_strbuf_push_val(buf_ptr, v);
                }
            }
        }
    }

    fn emit_strbuf_push_val(&mut self, buf_ptr: &str, v: Val) {
        match v.ty {
            CgTy::DmString => {
                let sv = self.string_to_str(&v);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_strbuf_push_str(ptr {buf_ptr}, ptr {})",
                    sv.reg
                )
                .unwrap();
            }
            CgTy::DmStr | CgTy::DmBytes => {
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_strbuf_push_str(ptr {buf_ptr}, ptr {})",
                    v.reg
                )
                .unwrap();
            }
            CgTy::DmStringBuf => {
                let sv = self.alloc_agg(&CgTy::DmStr);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_strbuf_as_str(ptr {}, ptr {})",
                    sv.reg, v.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_strbuf_push_str(ptr {buf_ptr}, ptr {})",
                    sv.reg
                )
                .unwrap();
            }
            CgTy::Char => {
                writeln!(
                    self.body_ir,
                    "  call void @dm_strbuf_push_char(ptr {buf_ptr}, i32 {})",
                    v.reg
                )
                .unwrap();
            }
            CgTy::I1 => {
                let z = self.fresh_tmp();
                writeln!(self.body_ir, "  {z} = zext i1 {} to i32", v.reg).unwrap();
                writeln!(
                    self.body_ir,
                    "  call void @dm_strbuf_push_bool(ptr {buf_ptr}, i32 {z})"
                )
                .unwrap();
            }
            CgTy::F32 | CgTy::F64 => {
                let fv = self.coerce_val(v, &CgTy::F64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_strbuf_push_f64(ptr {buf_ptr}, double {})",
                    fv.reg
                )
                .unwrap();
            }
            _ if v.ty.is_unsigned() => {
                let uv = self.coerce_val(v, &CgTy::U64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_strbuf_push_u64(ptr {buf_ptr}, i64 {})",
                    uv.reg
                )
                .unwrap();
            }
            _ => {
                let iv = self.coerce_val(v, &CgTy::I64);
                writeln!(
                    self.body_ir,
                    "  call void @dm_strbuf_push_i64(ptr {buf_ptr}, i64 {})",
                    iv.reg
                )
                .unwrap();
            }
        }
    }

    fn make_static_str(&mut self, lit: &str) -> Val {
        let (gsym, len) = self.intern_cstring(lit);
        let out = self.alloc_agg(&CgTy::DmStr);
        let sz = self.opts.target.size_ty();
        let g0 = self.fresh_tmp();
        let g1 = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {g0} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 0",
            out.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store ptr {gsym}, ptr {g0}").unwrap();
        writeln!(
            self.body_ir,
            "  {g1} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 1",
            out.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store {sz} {len}, ptr {g1}").unwrap();
        out
    }

    fn string_to_str(&mut self, v: &Val) -> Val {
        match v.ty {
            CgTy::DmStr | CgTy::DmBytes => v.clone(),
            CgTy::DmString => {
                let out = self.alloc_agg(&CgTy::DmStr);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_as_str(ptr {}, ptr {})",
                    out.reg, v.reg
                )
                .unwrap();
                out
            }
            CgTy::DmStringBuf => {
                let out = self.alloc_agg(&CgTy::DmStr);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_strbuf_as_str(ptr {}, ptr {})",
                    out.reg, v.reg
                )
                .unwrap();
                out
            }
            _ => self.make_static_str(""),
        }
    }

    fn common_int_ty(op: BinOp, l_ty: &CgTy, r_ty: &CgTy) -> CgTy {
        if matches!(op, BinOp::Shl | BinOp::Shr) {
            l_ty.clone()
        } else if l_ty.int_bits() > r_ty.int_bits() {
            l_ty.clone()
        } else if r_ty.int_bits() > l_ty.int_bits() {
            r_ty.clone()
        } else if r_ty.is_unsigned() && !l_ty.is_unsigned() {
            r_ty.clone()
        } else {
            l_ty.clone()
        }
    }

    fn emit_verified_div_assumes(&mut self, lv: &Val, rv: &Val, fctx: &FnEmitCtx) {
        if self.opts.runtime_contracts
            || !fctx.is_verified
            || fctx.in_trusted_block
            || self.opts.opt_level.llvm_numeric() < 2
            || lv.ty.is_float()
            || rv.ty.is_float()
            || !lv.ty.is_int()
            || !rv.ty.is_int()
        {
            return;
        }
        let common = Self::common_int_ty(BinOp::Div, &lv.ty, &rv.ty);
        let bits = common.int_bits();
        if !matches!(bits, 8 | 16 | 32 | 64) {
            return;
        }
        let l = self.coerce_val(lv.clone(), &common);
        let r = self.coerce_val(rv.clone(), &common);
        let lt = common.llvm_name(self.opts.target);

        let r_const = r.reg.parse::<i128>().ok();
        let l_const = l.reg.parse::<i128>().ok();

        // 1. Divisor != 0 (skip if divisor is already a non-zero constant)
        if !r_const.is_some_and(|c| c != 0) {
            let nz = self.fresh_tmp();
            writeln!(self.body_ir, "  {nz} = icmp ne {lt} {}, 0", r.reg).unwrap();
            writeln!(self.body_ir, "  call void @llvm.assume(i1 {nz})").unwrap();
            self.stats.assumes_emitted += 1;
        }

        // 2. For signed division/remainder: !(lhs == MIN && rhs == -1)
        if !common.is_unsigned() {
            let min_val: i128 = -(1i128 << (bits - 1));
            let already_safe =
                r_const.is_some_and(|c| c != -1) || l_const.is_some_and(|c| c != min_val);
            if !already_safe {
                let is_min = self.fresh_tmp();
                let is_m1 = self.fresh_tmp();
                let both = self.fresh_tmp();
                let safe = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {is_min} = icmp eq {lt} {}, {min_val}",
                    l.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {is_m1} = icmp eq {lt} {}, -1", r.reg).unwrap();
                writeln!(self.body_ir, "  {both} = and i1 {is_min}, {is_m1}").unwrap();
                writeln!(self.body_ir, "  {safe} = xor i1 {both}, true").unwrap();
                writeln!(self.body_ir, "  call void @llvm.assume(i1 {safe})").unwrap();
                self.stats.assumes_emitted += 1;
            }
        }
    }

    fn expr_range_bound(
        &self,
        expr: &Expr,
        target_ty: &CgTy,
        fctx: &FnEmitCtx,
    ) -> Option<IntRangeBound> {
        let bits = target_ty.int_bits();
        if !matches!(bits, 8 | 16 | 32 | 64) {
            return None;
        }
        let is_unsigned = target_ty.is_unsigned();
        match &expr.kind {
            ExprKind::IntLit(raw) => {
                let v = parse_int_literal(raw)? as i128;
                let v_adj = if is_unsigned && v < 0 {
                    (v as i64 as u64) as i128
                } else {
                    v
                };
                let b = IntRangeBound::exact(bits, is_unsigned, v_adj);
                if b.is_empty() { None } else { Some(b) }
            }
            ExprKind::Unary {
                op: UnaryOp::Neg,
                expr: inner,
            } if !is_unsigned => {
                if let ExprKind::IntLit(raw) = &inner.kind {
                    let v = (parse_int_literal(raw)? as i128).checked_neg()?;
                    let b = IntRangeBound::exact(bits, false, v);
                    if b.is_empty() { None } else { Some(b) }
                } else {
                    None
                }
            }
            ExprKind::Ident(name) => {
                if let Some(b) = fctx.immutable_param_bounds.get(name) {
                    if b.bits == bits && b.is_unsigned == is_unsigned && !b.is_empty() {
                        return Some(b.clone());
                    }
                }
                if let Some(&cv) = self.consts.get(name) {
                    let b = IntRangeBound::exact(bits, is_unsigned, cv as i128);
                    if !b.is_empty() {
                        return Some(b);
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn proven_int_op_nowrap(
        &self,
        op: BinOp,
        left: &Expr,
        right: &Expr,
        l_ty: &CgTy,
        r_ty: &CgTy,
        fctx: &FnEmitCtx,
    ) -> (bool, bool) {
        let common = Self::common_int_ty(op, l_ty, r_ty);
        let Some(lb) = self.expr_range_bound(left, &common, fctx) else {
            return (false, false);
        };
        let Some(rb) = self.expr_range_bound(right, &common, fctx) else {
            return (false, false);
        };
        match op {
            BinOp::Add => lb.add_no_overflow(&rb),
            BinOp::Sub => lb.sub_no_overflow(&rb),
            BinOp::Mul => lb.mul_no_overflow(&rb),
            _ => (false, false),
        }
    }

    fn emit_binop(&mut self, op: BinOp, lv: Val, rv: Val) -> Val {
        self.emit_binop_with_flags(op, lv, rv, false, false)
    }

    fn emit_binop_with_flags(&mut self, op: BinOp, lv: Val, rv: Val, nsw: bool, nuw: bool) -> Val {
        // Option == Option / Option != Option
        if matches!(op, BinOp::Eq | BinOp::Ne) {
            if let (CgTy::Option(li), CgTy::Option(ri)) = (lv.ty.clone(), rv.ty.clone()) {
                let l_ll = lv.ty.llvm_name(self.opts.target);
                let r_ll = rv.ty.llvm_name(self.opts.target);
                let ltag = self.load_tag_i8(&l_ll, &lv.reg);
                let rtag = self.load_tag_i8(&r_ll, &rv.reg);
                let tags_eq = self.fresh_tmp();
                writeln!(self.body_ir, "  {tags_eq} = icmp eq i8 {ltag}, {rtag}").unwrap();
                let res = self.alloc_and_init_slot(&Val {
                    reg: "false".to_string(),
                    ty: CgTy::I1,
                });
                let same_tag_lbl = self.fresh_lbl("opt_eq_tag");
                let both_some_lbl = self.fresh_lbl("opt_eq_some");
                let both_none_lbl = self.fresh_lbl("opt_eq_none");
                let end_lbl = self.fresh_lbl("opt_eq_end");
                writeln!(
                    self.body_ir,
                    "  br i1 {tags_eq}, label %{same_tag_lbl}, label %{end_lbl}"
                )
                .unwrap();
                writeln!(self.body_ir, "{same_tag_lbl}:").unwrap();
                let is_some = self.fresh_tmp();
                writeln!(self.body_ir, "  {is_some} = icmp ne i8 {ltag}, 0").unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {is_some}, label %{both_some_lbl}, label %{both_none_lbl}"
                )
                .unwrap();
                writeln!(self.body_ir, "{both_none_lbl}:").unwrap();
                writeln!(self.body_ir, "  store i1 true, ptr {}", res.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
                writeln!(self.body_ir, "{both_some_lbl}:").unwrap();
                if matches!(li.as_ref(), CgTy::Void) || matches!(ri.as_ref(), CgTy::Void) {
                    writeln!(self.body_ir, "  store i1 true, ptr {}", res.ptr).unwrap();
                } else {
                    let lpay = self.load_agg_field(&l_ll, &lv.reg, 1, &li);
                    let rpay = self.load_agg_field(&r_ll, &rv.reg, 1, &ri);
                    let peq = self.emit_binop(BinOp::Eq, lpay, rpay);
                    self.store_into_ptr(&res.ptr, &peq);
                }
                writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
                writeln!(self.body_ir, "{end_lbl}:").unwrap();
                let eq_v = self.load_slot(&res);
                if op == BinOp::Ne {
                    let ne = self.fresh_tmp();
                    writeln!(self.body_ir, "  {ne} = xor i1 {}, true", eq_v.reg).unwrap();
                    return Val { reg: ne, ty: CgTy::I1 };
                }
                return eq_v;
            }
        }
        // String/Str/Bytes equality & concatenation
        if matches!(lv.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
            && matches!(rv.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
        {
            let ls = self.string_to_str(&lv);
            let rs = self.string_to_str(&rv);
            match op {
                BinOp::Eq => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_str_eq(ptr {}, ptr {})",
                        ls.reg, rs.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                BinOp::Ne => {
                    let eq = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {eq} = call i1 @dm_rt_str_eq(ptr {}, ptr {})",
                        ls.reg, rs.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {t} = xor i1 {eq}, true").unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                BinOp::Add => {
                    let out = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_concat(ptr {}, ptr {}, ptr {})",
                        out.reg, ls.reg, rs.reg
                    )
                    .unwrap();
                    return out;
                }
                _ => {}
            }
        }

        // Pointer equality (`RawPtr == RawPtr`, `p == Ffi.null`, `p != Ffi.null`)
        if matches!(lv.ty, CgTy::RawPtr) || matches!(rv.ty, CgTy::RawPtr) {
            let l = self.coerce_val(lv, &CgTy::RawPtr);
            let r = self.coerce_val(rv, &CgTy::RawPtr);
            let t = self.fresh_tmp();
            let pred = match op {
                BinOp::Eq => "eq",
                BinOp::Ne => "ne",
                _ => "eq",
            };
            writeln!(self.body_ir, "  {t} = icmp {pred} ptr {}, {}", l.reg, r.reg).unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }

        // Logical operators
        if matches!(op, BinOp::And | BinOp::Or | BinOp::Implies) {
            let l = self.coerce_to_i1(&lv);
            let r = self.coerce_to_i1(&rv);
            let t = self.fresh_tmp();
            match op {
                BinOp::And => writeln!(self.body_ir, "  {t} = and i1 {}, {}", l.reg, r.reg).unwrap(),
                BinOp::Or => writeln!(self.body_ir, "  {t} = or i1 {}, {}", l.reg, r.reg).unwrap(),
                BinOp::Implies => {
                    let nl = self.fresh_tmp();
                    writeln!(self.body_ir, "  {nl} = xor i1 {}, true", l.reg).unwrap();
                    writeln!(self.body_ir, "  {t} = or i1 {nl}, {}", r.reg).unwrap();
                }
                _ => unreachable!(),
            }
            return Val { reg: t, ty: CgTy::I1 };
        }

        // Float arithmetic & comparisons
        if lv.ty.is_float() || rv.ty.is_float() {
            let f_ty = if matches!(lv.ty, CgTy::F32) && matches!(rv.ty, CgTy::F32) {
                CgTy::F32
            } else {
                CgTy::F64
            };
            let f_ll = f_ty.llvm_name(self.opts.target);
            let l = self.coerce_val(lv, &f_ty);
            let r = self.coerce_val(rv, &f_ty);
            let t = self.fresh_tmp();
            let fmf = self.fmf();
            let (instr, res_ty) = match op {
                BinOp::Add => (format!("fadd {fmf}{f_ll}"), f_ty),
                BinOp::Sub => (format!("fsub {fmf}{f_ll}"), f_ty),
                BinOp::Mul => (format!("fmul {fmf}{f_ll}"), f_ty),
                BinOp::Div => (format!("fdiv {fmf}{f_ll}"), f_ty),
                BinOp::Rem => (format!("frem {fmf}{f_ll}"), f_ty),
                BinOp::Eq => (format!("fcmp {fmf}oeq {f_ll}"), CgTy::I1),
                BinOp::Ne => (format!("fcmp {fmf}une {f_ll}"), CgTy::I1),
                BinOp::Lt => (format!("fcmp {fmf}olt {f_ll}"), CgTy::I1),
                BinOp::Le => (format!("fcmp {fmf}ole {f_ll}"), CgTy::I1),
                BinOp::Gt => (format!("fcmp {fmf}ogt {f_ll}"), CgTy::I1),
                BinOp::Ge => (format!("fcmp {fmf}oge {f_ll}"), CgTy::I1),
                _ => (format!("fadd {fmf}{f_ll}"), f_ty),
            };
            writeln!(self.body_ir, "  {t} = {instr} {}, {}", l.reg, r.reg).unwrap();
            return Val { reg: t, ty: res_ty };
        }

        // Integer arithmetic & comparisons
        let common = if matches!(op, BinOp::Shl | BinOp::Shr) {
            lv.ty.clone()
        } else if lv.ty.int_bits() > rv.ty.int_bits() {
            lv.ty.clone()
        } else if rv.ty.int_bits() > lv.ty.int_bits() {
            rv.ty.clone()
        } else if rv.ty.is_unsigned() && !lv.ty.is_unsigned() {
            rv.ty.clone()
        } else {
            lv.ty.clone()
        };
        let l = self.coerce_val(lv, &common);
        let r = self.coerce_val(rv, &common);
        let lt = common.llvm_name(self.opts.target);
        let u = common.is_unsigned();
        let t = self.fresh_tmp();

        let (instr, res_ty) = match op {
            BinOp::Add => (
                match (nsw, nuw) {
                    (true, true) => "add nuw nsw",
                    (true, false) => "add nsw",
                    (false, true) => "add nuw",
                    (false, false) => "add",
                },
                common,
            ),
            BinOp::Sub => (
                match (nsw, nuw) {
                    (true, true) => "sub nuw nsw",
                    (true, false) => "sub nsw",
                    (false, true) => "sub nuw",
                    (false, false) => "sub",
                },
                common,
            ),
            BinOp::Mul => (
                match (nsw, nuw) {
                    (true, true) => "mul nuw nsw",
                    (true, false) => "mul nsw",
                    (false, true) => "mul nuw",
                    (false, false) => "mul",
                },
                common,
            ),
            BinOp::Div => (if u { "udiv" } else { "sdiv" }, common),
            BinOp::Rem => (if u { "urem" } else { "srem" }, common),
            BinOp::BitAnd => ("and", common),
            BinOp::BitOr => ("or", common),
            BinOp::BitXor => ("xor", common),
            BinOp::Shl => ("shl", common),
            BinOp::Shr => (if u { "lshr" } else { "ashr" }, common),
            BinOp::Eq => ("icmp eq", CgTy::I1),
            BinOp::Ne => ("icmp ne", CgTy::I1),
            BinOp::Lt => (if u { "icmp ult" } else { "icmp slt" }, CgTy::I1),
            BinOp::Le => (if u { "icmp ule" } else { "icmp sle" }, CgTy::I1),
            BinOp::Gt => (if u { "icmp ugt" } else { "icmp sgt" }, CgTy::I1),
            BinOp::Ge => (if u { "icmp uge" } else { "icmp sge" }, CgTy::I1),
            _ => ("add", common),
        };
        writeln!(self.body_ir, "  {t} = {instr} {lt} {}, {}", l.reg, r.reg).unwrap();
        Val { reg: t, ty: res_ty }
    }

    fn emit_push_spread_into_array(&mut self, dst_arr_ptr: &str, dst_elem_ty: &CgTy, src: &Val) {
        let sz = self.opts.target.size_ty();
        match src.ty.clone() {
            CgTy::DmArray(src_elem) => {
                let (data_ptr, len) = self.hoist_array_data_and_len(&src.reg);
                let len64 = self.from_size_val(len);
                let idx = self.alloc_and_init_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
                let elem_slot_ll = src_elem.llvm_slot_name(self.opts.target);
                let direct_gep = Self::can_direct_gep_array_elem(&src_elem);

                let cond_l = self.fresh_lbl("sp_c");
                let body_l = self.fresh_lbl("sp_b");
                let end_l = self.fresh_lbl("sp_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let i = self.load_slot(&idx);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {}", i.reg, len64.reg).unwrap();
                writeln!(self.body_ir, "  br i1 {cmp}, label %{body_l}, label %{end_l}").unwrap();

                writeln!(self.body_ir, "{body_l}:").unwrap();
                let isz = self.coerce_size(i.clone());
                let eptr = self.fresh_tmp();
                if direct_gep {
                    writeln!(
                        self.body_ir,
                        "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                        isz.reg
                    )
                    .unwrap();
                } else {
                    writeln!(
                        self.body_ir,
                        "  {eptr} = call ptr @dm_array_get_ptr(ptr {}, {sz} {})",
                        src.reg, isz.reg
                    )
                    .unwrap();
                }
                if matches!(dst_elem_ty, CgTy::DmString) && matches!(src_elem.as_ref(), CgTy::DmString) {
                    let cloned = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_string_clone(ptr {}, ptr {eptr})",
                        cloned.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst_arr_ptr}, ptr {})",
                        cloned.reg
                    )
                    .unwrap();
                } else if src_elem.as_ref() == dst_elem_ty {
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst_arr_ptr}, ptr {eptr})"
                    )
                    .unwrap();
                } else {
                    let ev = self.load_slot(&LocalSlot {
                        ptr: eptr,
                        ty: *src_elem,
                    });
                    let cv = self.coerce_val(ev, dst_elem_ty);
                    let s = self.store_to_slot(&cv);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst_arr_ptr}, ptr {})",
                        s.ptr
                    )
                    .unwrap();
                }
                let ni = self.fresh_tmp();
                writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{end_l}:").unwrap();
            }
            CgTy::FixedArray(src_elem, n) => {
                let idx = self.alloc_and_init_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
                let elem_slot_ll = src_elem.llvm_slot_name(self.opts.target);
                let cond_l = self.fresh_lbl("spfa_c");
                let body_l = self.fresh_lbl("spfa_b");
                let end_l = self.fresh_lbl("spfa_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let i = self.load_slot(&idx);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {n}", i.reg).unwrap();
                writeln!(self.body_ir, "  br i1 {cmp}, label %{body_l}, label %{end_l}").unwrap();

                writeln!(self.body_ir, "{body_l}:").unwrap();
                let eptr = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {eptr} = getelementptr inbounds [{n} x {elem_slot_ll}], ptr {}, i64 0, i64 {}",
                    src.reg, i.reg
                )
                .unwrap();
                if matches!(dst_elem_ty, CgTy::DmString) && matches!(src_elem.as_ref(), CgTy::DmString) {
                    let cloned = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_string_clone(ptr {}, ptr {eptr})",
                        cloned.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst_arr_ptr}, ptr {})",
                        cloned.reg
                    )
                    .unwrap();
                } else if src_elem.as_ref() == dst_elem_ty {
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst_arr_ptr}, ptr {eptr})"
                    )
                    .unwrap();
                } else {
                    let ev = self.load_slot(&LocalSlot {
                        ptr: eptr,
                        ty: *src_elem,
                    });
                    let cv = self.coerce_val(ev, dst_elem_ty);
                    let s = self.store_to_slot(&cv);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {dst_arr_ptr}, ptr {})",
                        s.ptr
                    )
                    .unwrap();
                }
                let ni = self.fresh_tmp();
                writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{end_l}:").unwrap();
            }
            _ => {}
        }
    }

    fn emit_in_op(&mut self, left: &Expr, right: &Expr, fctx: &mut FnEmitCtx) -> Val {
        let prev = fctx.expected_ty.take();
        let lv = self.emit_expr(left, fctx);
        fctx.expected_ty = prev;

        // 1. Range literal: `x in a..b` / `a..=b` / `a...b` -> tight icmp bounds check
        if let ExprKind::Range {
            start,
            end,
            inclusive,
        } = &right.kind
        {
            match (start.as_deref(), end.as_deref()) {
                (Some(s), Some(e)) => {
                    let lo = self.emit_expr(s, fctx);
                    let hi = self.emit_expr(e, fctx);
                    let c1 = self.emit_binop(BinOp::Ge, lv.clone(), lo);
                    let c2 = self.emit_binop(if *inclusive { BinOp::Le } else { BinOp::Lt }, lv, hi);
                    return self.emit_binop(BinOp::And, c1, c2);
                }
                (Some(s), None) => {
                    let lo = self.emit_expr(s, fctx);
                    return self.emit_binop(BinOp::Ge, lv, lo);
                }
                (None, Some(e)) => {
                    let hi = self.emit_expr(e, fctx);
                    return self.emit_binop(if *inclusive { BinOp::Le } else { BinOp::Lt }, lv, hi);
                }
                (None, None) => {
                    return Val {
                        reg: "true".to_string(),
                        ty: CgTy::I1,
                    };
                }
            }
        }

        // 2. Tuple literal: `x in (a, b, c)` -> short-circuit OR equality chain
        if let ExprKind::Tuple(elems) = &right.kind {
            if elems.is_empty() {
                return Val {
                    reg: "false".to_string(),
                    ty: CgTy::I1,
                };
            }
            let res = self.alloc_and_init_slot(&Val {
                reg: "false".to_string(),
                ty: CgTy::I1,
            });
            let end_l = self.fresh_lbl("in_tup_e");
            for (idx, e) in elems.iter().enumerate() {
                let ev = self.emit_expr(e, fctx);
                let eq = self.emit_val_eq(lv.clone(), ev, fctx);
                let hit_l = self.fresh_lbl(&format!("in_tup_h{idx}"));
                let nxt_l = self.fresh_lbl(&format!("in_tup_n{idx}"));
                writeln!(
                    self.body_ir,
                    "  br i1 {}, label %{hit_l}, label %{nxt_l}",
                    eq.reg
                )
                .unwrap();
                writeln!(self.body_ir, "{hit_l}:").unwrap();
                writeln!(self.body_ir, "  store i1 true, ptr {}", res.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{end_l}").unwrap();
                writeln!(self.body_ir, "{nxt_l}:").unwrap();
            }
            writeln!(self.body_ir, "  br label %{end_l}").unwrap();
            writeln!(self.body_ir, "{end_l}:").unwrap();
            return self.load_slot(&res);
        }

        // 3. Runtime container: Str/String, Array, FixedArray, or Struct (`contains?` / `has_key?` / `has?`)
        let rv = if let Some((ptr, ty)) = self.emit_lvalue_ptr(right, fctx) {
            if ty.is_aggregate() {
                Val { reg: ptr, ty }
            } else {
                self.load_slot(&LocalSlot { ptr, ty })
            }
        } else {
            self.emit_expr(right, fctx)
        };

        match rv.ty.clone() {
            CgTy::DmStr | CgTy::DmString | CgTy::DmBytes => {
                let hay = self.string_to_str(&rv);
                let idx_r = self.fresh_tmp();
                if matches!(lv.ty, CgTy::DmStr | CgTy::DmString | CgTy::DmBytes) {
                    let needle = self.string_to_str(&lv);
                    writeln!(
                        self.body_ir,
                        "  {idx_r} = call i64 @dm_rt_str_index_of_str(ptr {}, ptr {})",
                        hay.reg, needle.reg
                    )
                    .unwrap();
                } else {
                    let ch = self.coerce_val(lv, &CgTy::I32);
                    writeln!(
                        self.body_ir,
                        "  {idx_r} = call i64 @dm_rt_str_index_of_char(ptr {}, i32 {})",
                        hay.reg, ch.reg
                    )
                    .unwrap();
                }
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp sge i64 {idx_r}, 0").unwrap();
                Val {
                    reg: cmp,
                    ty: CgTy::I1,
                }
            }
            CgTy::DmArray(elem_ty) => self.emit_array_contains(&rv.reg, &elem_ty, lv, fctx),
            CgTy::FixedArray(elem_ty, n) => {
                let res = self.alloc_and_init_slot(&Val {
                    reg: "false".to_string(),
                    ty: CgTy::I1,
                });
                let idx = self.alloc_and_init_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
                let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
                let cond_l = self.fresh_lbl("in_fa_c");
                let body_l = self.fresh_lbl("in_fa_b");
                let hit_l = self.fresh_lbl("in_fa_h");
                let step_l = self.fresh_lbl("in_fa_s");
                let end_l = self.fresh_lbl("in_fa_e");

                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let i = self.load_slot(&idx);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {n}", i.reg).unwrap();
                writeln!(self.body_ir, "  br i1 {cmp}, label %{body_l}, label %{end_l}").unwrap();

                writeln!(self.body_ir, "{body_l}:").unwrap();
                let eptr = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {eptr} = getelementptr inbounds [{n} x {elem_slot_ll}], ptr {}, i64 0, i64 {}",
                    rv.reg, i.reg
                )
                .unwrap();
                let ev = self.load_slot(&LocalSlot {
                    ptr: eptr,
                    ty: *elem_ty,
                });
                let eq = self.emit_val_eq(ev, lv, fctx);
                writeln!(
                    self.body_ir,
                    "  br i1 {}, label %{hit_l}, label %{step_l}",
                    eq.reg
                )
                .unwrap();
                writeln!(self.body_ir, "{hit_l}:").unwrap();
                writeln!(self.body_ir, "  store i1 true, ptr {}", res.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{end_l}").unwrap();

                writeln!(self.body_ir, "{step_l}:").unwrap();
                let ni = self.fresh_tmp();
                writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

                writeln!(self.body_ir, "{end_l}:").unwrap();
                self.load_slot(&res)
            }
            CgTy::Struct(sname) => {
                for mname in ["contains?", "has_key?", "has?", "includes?"] {
                    if let Some(meta) = self
                        .method_metas
                        .get(&(sname.clone(), mname.to_string()))
                        .cloned()
                        .or_else(|| self.ensure_generic_method(&sname, mname))
                    {
                        return self.emit_direct_call_with_vals(
                            &meta,
                            Some(&rv.reg),
                            vec![lv],
                            fctx,
                        );
                    }
                }
                Val {
                    reg: "false".to_string(),
                    ty: CgTy::I1,
                }
            }
            _ => Val {
                reg: "false".to_string(),
                ty: CgTy::I1,
            },
        }
    }

    fn emit_val_eq(&mut self, a: Val, b: Val, fctx: &FnEmitCtx) -> Val {
        if let CgTy::Struct(sname) = &a.ty {
            if let Some(meta) = self
                .method_metas
                .get(&(sname.clone(), "equals?".to_string()))
                .cloned()
                .or_else(|| self.ensure_generic_method(sname, "equals?"))
            {
                return self.emit_direct_call_with_vals(&meta, Some(&a.reg), vec![b], fctx);
            }
        }
        self.emit_binop(BinOp::Eq, a, b)
    }

    fn emit_array_contains(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        needle: Val,
        fctx: &FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let res = self.alloc_and_init_slot(&Val {
            reg: "false".to_string(),
            ty: CgTy::I1,
        });
        let idx = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let cond_l = self.fresh_lbl("in_arr_c");
        let body_l = self.fresh_lbl("in_arr_b");
        let hit_l = self.fresh_lbl("in_arr_h");
        let step_l = self.fresh_lbl("in_arr_s");
        let end_l = self.fresh_lbl("in_arr_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {}", i.reg, len64.reg).unwrap();
        writeln!(self.body_ir, "  br i1 {cmp}, label %{body_l}, label %{end_l}").unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let isz = self.coerce_size(i.clone());
        let eptr = self.fresh_tmp();
        if direct_gep {
            writeln!(
                self.body_ir,
                "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                isz.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  {eptr} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} {})",
                isz.reg
            )
            .unwrap();
        }
        let ev = self.load_slot(&LocalSlot {
            ptr: eptr,
            ty: elem_ty.clone(),
        });
        let eq = self.emit_val_eq(ev, needle, fctx);
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{hit_l}, label %{step_l}",
            eq.reg
        )
        .unwrap();

        writeln!(self.body_ir, "{hit_l}:").unwrap();
        writeln!(self.body_ir, "  store i1 true, ptr {}", res.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{end_l}").unwrap();

        writeln!(self.body_ir, "{step_l}:").unwrap();
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&res)
    }

    fn emit_struct_update(
        &mut self,
        base: &Expr,
        updates: &[(String, Expr)],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let prev_exp = fctx.expected_ty.take();
        let base_val = self.emit_expr(base, fctx);
        fctx.expected_ty = prev_exp;
        let CgTy::Struct(sname) = base_val.ty.clone() else {
            return base_val;
        };
        let Some(layout) = self.structs.get(&sname).cloned() else {
            return base_val;
        };
        let out = self.alloc_agg(&CgTy::Struct(sname.clone()));
        self.emit_memcpy(&out.reg, &base_val.reg, &CgTy::Struct(sname.clone()));
        let updated_names: HashSet<&str> = updates.iter().map(|(n, _)| n.as_str()).collect();
        for (idx, (fname, fty)) in layout.fields.iter().enumerate() {
            if !updated_names.contains(fname.as_str()) && matches!(fty, CgTy::DmString) {
                let src_gep = self.fresh_tmp();
                let dst_gep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {src_gep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {idx}",
                    base_val.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  {dst_gep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {idx}",
                    out.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_clone(ptr {dst_gep}, ptr {src_gep})"
                )
                .unwrap();
            }
        }
        for (uname, uexpr) in updates {
            if let Some((idx, (_, fty))) = layout
                .fields
                .iter()
                .enumerate()
                .find(|(_, (n, _))| n == uname)
            {
                let prev = fctx.expected_ty.replace(fty.clone());
                let uv = self.emit_expr(uexpr, fctx);
                fctx.expected_ty = prev;
                if self.is_droppable(fty) {
                    self.mark_expr_escaped(uexpr, fctx);
                }
                let cv = self.coerce_val(uv, fty);
                let gep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {gep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {idx}",
                    out.reg
                )
                .unwrap();
                self.store_into_ptr(&gep, &cv);
            }
        }
        out
    }

    fn emit_map_lit(&mut self, entries: &[(Expr, Expr)], fctx: &mut FnEmitCtx) -> Val {
        if !self.generic_structs.contains_key("Map") {
            self.errors.push(Diagnostic::new(
                "map literal requires `import std.col.map` (or `Map[K, V]` in scope)",
                Span::default(),
            ));
            return Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            };
        }
        let exp_kv: Option<(CgTy, CgTy)> = match &fctx.expected_ty {
            Some(CgTy::Struct(mangled)) => self
                .struct_generics_origin
                .get(mangled)
                .and_then(|(base, subst)| {
                    if base == "Map" {
                        Some((
                            subst.get("K").cloned().unwrap_or(CgTy::DmString),
                            subst.get("V").cloned().unwrap_or(CgTy::I64),
                        ))
                    } else {
                        None
                    }
                }),
            _ => None,
        };
        let mut eval_pairs: Vec<(Val, Val)> = Vec::with_capacity(entries.len());
        for (ke, ve) in entries {
            let prev = fctx.expected_ty.take();
            if let Some((ref kt, _)) = exp_kv {
                fctx.expected_ty = Some(kt.clone());
            }
            let kv = self.emit_expr(ke, fctx);
            if let Some((_, ref vt)) = exp_kv {
                fctx.expected_ty = Some(vt.clone());
            } else {
                fctx.expected_ty = None;
            }
            let vv = self.emit_expr(ve, fctx);
            fctx.expected_ty = prev;
            if self.is_droppable(&kv.ty) {
                self.mark_expr_escaped(ke, fctx);
            }
            if self.is_droppable(&vv.ty) {
                self.mark_expr_escaped(ve, fctx);
            }
            eval_pairs.push((kv, vv));
        }
        let (k_ty, v_ty) = if let Some((kt, vt)) = exp_kv {
            (kt, vt)
        } else if let Some((k0, v0)) = eval_pairs.first() {
            (k0.ty.clone(), v0.ty.clone())
        } else {
            (CgTy::DmString, CgTy::I64)
        };
        let mangled = self.instantiate_struct("Map", &[k_ty, v_ty]);
        let map_val = if let Some(wc_meta) = self.ensure_generic_method(&mangled, "with_capacity") {
            let cap = Val {
                reg: entries.len().max(8).to_string(),
                ty: CgTy::I64,
            };
            self.emit_direct_call_with_vals(&wc_meta, Some("null"), vec![cap], fctx)
        } else if let Some(new_meta) = self.ensure_generic_method(&mangled, "new") {
            self.emit_direct_call_with_vals(&new_meta, Some("null"), Vec::new(), fctx)
        } else {
            self.zero_val(&CgTy::Struct(mangled.clone()))
        };
        if let Some(set_meta) = self.ensure_generic_method(&mangled, "set!") {
            for (kv, vv) in eval_pairs {
                let _ = self.emit_direct_call_with_vals(
                    &set_meta,
                    Some(&map_val.reg),
                    vec![kv, vv],
                    fctx,
                );
            }
        }
        map_val
    }

    fn infer_expr_cgty(
        &mut self,
        expr: &Expr,
        env: &HashMap<String, CgTy>,
        subst: &HashMap<String, CgTy>,
        owner: Option<&str>,
    ) -> Option<CgTy> {
        match &expr.kind {
            ExprKind::IntLit(raw) => Some(if raw.ends_with("_u8") {
                CgTy::U8
            } else if raw.ends_with("_u16") {
                CgTy::U16
            } else if raw.ends_with("_u32") {
                CgTy::U32
            } else if raw.ends_with("_u64") {
                CgTy::U64
            } else if raw.ends_with("_i8") {
                CgTy::I8
            } else if raw.ends_with("_i16") {
                CgTy::I16
            } else if raw.ends_with("_i32") {
                CgTy::I32
            } else {
                CgTy::I64
            }),
            ExprKind::FloatLit(raw) => Some(if raw.ends_with("_f32") {
                CgTy::F32
            } else {
                CgTy::F64
            }),
            ExprKind::CharLit(_) => Some(CgTy::Char),
            ExprKind::BoolLit(_) => Some(CgTy::I1),
            ExprKind::StringLit(_) | ExprKind::InterpolatedString(_) => Some(CgTy::DmString),
            ExprKind::Ident(n) => env.get(n).cloned().or_else(|| {
                if let Some((cty_ast, _)) = self.const_decls.get(n).cloned() {
                    Some(self.lower_type(&cty_ast, &HashMap::new()))
                } else if self.consts.contains_key(n) {
                    Some(CgTy::I64)
                } else {
                    None
                }
            }),
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Not => Some(CgTy::I1),
                _ => self.infer_expr_cgty(inner, env, subst, owner),
            },
            ExprKind::Binary { op, left, right } => match op {
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or
                | BinOp::Implies
                | BinOp::In => Some(CgTy::I1),
                _ => {
                    let lt = self.infer_expr_cgty(left, env, subst, owner);
                    let rt = self.infer_expr_cgty(right, env, subst, owner);
                    match (lt, rt) {
                        (Some(CgTy::DmString | CgTy::DmStr), _) if *op == BinOp::Add => {
                            Some(CgTy::DmString)
                        }
                        (Some(CgTy::F64), _) | (_, Some(CgTy::F64)) => Some(CgTy::F64),
                        (Some(t), _) => Some(t),
                        (None, r) => r,
                    }
                }
            },
            ExprKind::Tuple(es) => {
                let mut ts = Vec::with_capacity(es.len());
                for e in es {
                    ts.push(self.infer_expr_cgty(e, env, subst, owner)?);
                }
                Some(CgTy::Tuple(ts))
            }
            ExprKind::ArrayLit(es) => {
                let et = es
                    .first()
                    .and_then(|e| self.infer_expr_cgty(e, env, subst, owner))
                    .unwrap_or(CgTy::I64);
                Some(CgTy::DmArray(Box::new(et)))
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if let Some(target_mod) = self.resolve_module_expr(base, None) {
                    if let Some((cty_ast, _)) = self
                        .module_const_decls
                        .get(&(target_mod.clone(), field.clone()))
                        .cloned()
                    {
                        return Some(self.lower_type(&cty_ast, &HashMap::new()));
                    }
                    if let Some(m) = self
                        .module_fn_metas
                        .get(&(target_mod, field.clone()))
                    {
                        return Some(m.ret.clone());
                    }
                }
                if let Some(tname) = self.resolve_type_expr_ident(base, None) {
                    if !env.contains_key(&tname) {
                        if let Some(m) = self.method_metas.get(&(tname.clone(), field.clone())) {
                            return Some(m.ret.clone());
                        }
                        if field == "new" && self.structs.contains_key(&tname) {
                            return Some(CgTy::Struct(tname));
                        }
                    }
                }
                let bt = self.infer_expr_cgty(base, env, subst, owner)?;
                match (&bt, field.as_str()) {
                    (_, "to_s" | "to_string") => Some(CgTy::DmString),
                    (_, "to_f64" | "to_float") => Some(CgTy::F64),
                    (_, "to_i64" | "to_int") => Some(CgTy::I64),
                    (_, "to_u64") => Some(CgTy::U64),
                    (_, "size" | "len") => Some(CgTy::U64),
                    (_, "empty?" | "some?" | "none?" | "ok?" | "err?") => Some(CgTy::I1),
                    (CgTy::Struct(sname), _) => {
                        if let Some(m) = self.method_metas.get(&(sname.clone(), field.clone())) {
                            return Some(m.ret.clone());
                        }
                        if let Some(layout) = self.structs.get(sname) {
                            if let Some((_, fty)) = layout.fields.iter().find(|(n, _)| n == field) {
                                return Some(fty.clone());
                            }
                        }
                        None
                    }
                    _ => {
                        if let Some(prim) = Self::cgty_builtin_name(&bt) {
                            if let Some(m) = self.method_metas.get(&(prim.to_string(), field.clone())) {
                                return Some(m.ret.clone());
                            }
                        }
                        None
                    }
                }
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::Ident(n) = &callee.kind {
                    if n == "Some" {
                        let inner = args
                            .first()
                            .and_then(|a| self.infer_expr_cgty(&a.value, env, subst, owner))
                            .unwrap_or(CgTy::I64);
                        return Some(CgTy::Option(Box::new(inner)));
                    }
                    if self.structs.contains_key(n) {
                        return Some(CgTy::Struct(n.clone()));
                    }
                    if let Some(m) = self.fn_metas.get(n) {
                        return Some(m.ret.clone());
                    }
                }
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if let Some(bname) = self.resolve_type_expr_ident(base, None) {
                        if !env.contains_key(&bname) {
                            if let Some(m) = self.method_metas.get(&(bname.clone(), field.clone()))
                            {
                                return Some(m.ret.clone());
                            }
                            if field == "new" && self.structs.contains_key(&bname) {
                                return Some(CgTy::Struct(bname));
                            }
                        }
                    }
                    return self.infer_expr_cgty(callee, env, subst, owner);
                }
                None
            }
            ExprKind::If {
                then_branch,
                else_branch,
                ..
            } => then_branch
                .last()
                .and_then(|s| match &s.kind {
                    StmtKind::Expr(e) => self.infer_expr_cgty(e, env, subst, owner),
                    _ => None,
                })
                .or_else(|| {
                    else_branch.as_ref().and_then(|eb| {
                        eb.last().and_then(|s| match &s.kind {
                            StmtKind::Expr(e) => self.infer_expr_cgty(e, env, subst, owner),
                            _ => None,
                        })
                    })
                }),
            _ => None,
        }
    }

    fn infer_block_ret_ty(
        &mut self,
        blk: &Block,
        param_tys: &[CgTy],
        fctx: &FnEmitCtx,
    ) -> Option<CgTy> {
        let mut env: HashMap<String, CgTy> = fctx
            .locals
            .iter()
            .map(|(k, v)| (k.clone(), v.ty.clone()))
            .collect();
        if param_tys.len() == 1 && blk.params.len() > 1 {
            if let CgTy::Tuple(elems) = &param_tys[0] {
                for (p, t) in blk.params.iter().zip(elems.iter()) {
                    env.insert(p.clone(), t.clone());
                }
            }
        } else {
            for (p, t) in blk.params.iter().zip(param_tys.iter()) {
                env.insert(p.clone(), t.clone());
            }
        }
        // Simple local binding scan for multi-statement blocks
        for s in &blk.body {
            match &s.kind {
                StmtKind::TypedLet { name, ty, .. } => {
                    let cty = self.lower_type(ty, &fctx.subst);
                    env.insert(name.clone(), cty);
                }
                StmtKind::Assign {
                    target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
                    value,
                    ..
                } => {
                    if let Some(t) =
                        self.infer_expr_cgty(value, &env, &fctx.subst, fctx.owner.as_deref())
                    {
                        env.insert(n.clone(), t);
                    }
                }
                _ => {}
            }
        }
        blk.body.last().and_then(|s| match &s.kind {
            StmtKind::Expr(e) => {
                self.infer_expr_cgty(e, &env, &fctx.subst, fctx.owner.as_deref())
            }
            _ => None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_inline_yield_call(
        &mut self,
        fdecl: &FnDecl,
        receiver: Option<(String, CgTy)>,
        type_args: &[TypeArg],
        args: &[Arg],
        block: Option<&Block>,
        base_subst: &HashMap<String, CgTy>,
        mod_ctx: &str,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        // 1. Evaluate call arguments (with named arg & default param support) in CALLER context
        let regular_params: Vec<(ParamMode, String, TypeExpr, Option<Expr>)> = fdecl
            .params
            .iter()
            .filter_map(|p| match p {
                Param::Regular {
                    mode,
                    name,
                    ty,
                    default,
                    ..
                } => Some((*mode, name.clone(), ty.clone(), default.clone())),
                Param::Uses { .. } => None,
            })
            .collect();
        let mut ordered: Vec<Option<&Arg>> = vec![None; regular_params.len()];
        let mut pos_idx = 0usize;
        for a in args {
            if let Some(ref aname) = a.name {
                if let Some(idx) = regular_params.iter().position(|(_, n, _, _)| n == aname) {
                    ordered[idx] = Some(a);
                }
            } else {
                while pos_idx < ordered.len() && ordered[pos_idx].is_some() {
                    pos_idx += 1;
                }
                if pos_idx < ordered.len() {
                    ordered[pos_idx] = Some(a);
                    pos_idx += 1;
                }
            }
        }
        let mut eval_args: Vec<(String, ParamMode, Val)> = Vec::new();
        for (i, (mode, pname, _, def_expr)) in regular_params.iter().enumerate() {
            let av = if let Some(a) = ordered.get(i).copied().flatten() {
                if *mode == ParamMode::Mut {
                    let inner = match &a.value.kind {
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            expr,
                        } => expr.as_ref(),
                        _ => &a.value,
                    };
                    if let Some((ptr, ty)) = self.emit_lvalue_ptr(inner, fctx) {
                        Val { reg: ptr, ty }
                    } else {
                        self.emit_expr(&a.value, fctx)
                    }
                } else {
                    let v = self.emit_expr(&a.value, fctx);
                    if *mode == ParamMode::Take {
                        self.mark_expr_escaped(&a.value, fctx);
                    }
                    v
                }
            } else if let Some(de) = def_expr {
                self.emit_expr(de, fctx)
            } else {
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                }
            };
            eval_args.push((pname.clone(), *mode, av));
        }

        // 2. Build callee substitution map
        let mut callee_subst = base_subst.clone();
        let mut generic_names = HashSet::new();
        for (i, gp) in fdecl.generics.iter().enumerate() {
            if let GenericParam::Type { name, .. } = gp {
                generic_names.insert(name.clone());
                if let Some(TypeArg::Type(t)) = type_args.get(i) {
                    let cty = self.lower_type(t, &fctx.subst);
                    callee_subst.insert(name.clone(), cty);
                }
            }
        }
        for ((_, _, pty, _), (_, _, av)) in regular_params.iter().zip(eval_args.iter()) {
            self.unify_type_expr(pty, &av.ty, &generic_names, &mut callee_subst);
        }
        if let Some((_, ref rty)) = receiver {
            callee_subst.insert("Self".to_string(), rty.clone());
        }
        // Infer remaining method-level generics (e.g. `map[U]`, `flat_map[U]`, `min_by[K]`) from caller's block!
        if let Some(blk) = block {
            let elem_guess: Vec<CgTy> = if let Some(t) = callee_subst.get("T") {
                vec![t.clone()]
            } else {
                Vec::new()
            };
            let unresolved: Vec<String> = generic_names
                .iter()
                .filter(|g| !callee_subst.contains_key(*g))
                .cloned()
                .collect();
            if !unresolved.is_empty() {
                if let Some(blk_ret) = self.infer_block_ret_ty(blk, &elem_guess, fctx) {
                    for g in unresolved {
                        let inferred = if fdecl.name == "flat_map" {
                            match &blk_ret {
                                CgTy::DmArray(inner) | CgTy::FixedArray(inner, _) => {
                                    (**inner).clone()
                                }
                                other => other.clone(),
                            }
                        } else {
                            blk_ret.clone()
                        };
                        callee_subst.insert(g, inferred);
                    }
                }
            }
        }

        let ret_ty = fdecl
            .ret
            .as_ref()
            .map(|r| self.lower_type(&r.ty, &callee_subst))
            .unwrap_or(CgTy::Void);
        let end_lbl = self.fresh_lbl(&format!("inl_{}_end", sanitize_sym(&fdecl.name)));
        let res_slot = if !matches!(ret_ty, CgTy::Void) {
            let z = self.zero_val(&ret_ty);
            Some(self.alloc_and_init_slot(&z))
        } else {
            None
        };

        // 3. Save caller context & set up callee context
        let caller_locals = std::mem::take(&mut fctx.locals);
        let caller_narrowed = std::mem::take(&mut fctx.narrowed_option_origins);
        let caller_owner = fctx.owner.take();
        let caller_subst = std::mem::replace(&mut fctx.subst, callee_subst.clone());
        let caller_mod = std::mem::replace(&mut self.current_module, mod_ctx.to_string());
        let caller_loop_stack = std::mem::take(&mut fctx.loop_stack);
        let caller_inline_ret_stack = fctx.inline_ret_stack.clone();

        let callee_owner = receiver.as_ref().and_then(|(_, ty)| match ty {
            CgTy::Struct(s) => Some(s.clone()),
            other => Self::cgty_builtin_name(other).map(|s| s.to_string()),
        });
        fctx.owner = callee_owner;

        if let Some((rptr, rty)) = receiver {
            fctx.locals.insert(
                "self".to_string(),
                LocalSlot {
                    ptr: rptr,
                    ty: rty,
                },
            );
        }
        let base_drop_depth = fctx.drop_scopes.len();
        fctx.drop_scopes.push(Vec::new());
        for ((_, _, pty_ast, _), (pname, mode, av)) in regular_params.iter().zip(eval_args.into_iter())
        {
            let pty = self.lower_type(pty_ast, &callee_subst);
            let slot = if mode == ParamMode::Mut {
                LocalSlot {
                    ptr: av.reg,
                    ty: pty,
                }
            } else {
                let cv = self.coerce_val(av, &pty);
                self.alloc_and_init_slot(&cv)
            };
            if mode == ParamMode::Take {
                self.register_owned_local(&pname, &slot, fctx);
            }
            fctx.locals.insert(pname, slot);
        }

        // Push YieldTarget if a caller block was passed
        let pushed_yield = if let Some(blk) = block {
            fctx.yield_stack.push(YieldTarget {
                block: blk.clone(),
                caller_locals: caller_locals.clone(),
                caller_narrowed: caller_narrowed.clone(),
                caller_owner: caller_owner.clone(),
                caller_subst: caller_subst.clone(),
                caller_mod: caller_mod.clone(),
                caller_loop_stack: caller_loop_stack.clone(),
                caller_inline_ret_stack: caller_inline_ret_stack.clone(),
            });
            true
        } else {
            false
        };

        fctx.inline_ret_stack.push(InlineRetFrame {
            end_lbl: end_lbl.clone(),
            res_slot: res_slot.clone(),
            ret_ty: ret_ty.clone(),
            base_drop_depth,
        });

        // 4. Emit callee body inline!
        if let Some(body) = &fdecl.body {
            match body {
                FnBody::Expr(expr) => {
                    let prev_exp = fctx.expected_ty.replace(ret_ty.clone());
                    let v = self.emit_expr(expr, fctx);
                    fctx.expected_ty = prev_exp;
                    if !fctx.terminated {
                        if let Some(ref rslot) = res_slot {
                            self.mark_expr_escaped(expr, fctx);
                            self.mark_ptr_moved(&v.reg, fctx);
                            let c = self.coerce_val(v, &ret_ty);
                            self.store_into_ptr(&rslot.ptr, &c);
                        }
                    }
                }
                FnBody::Block(stmts) => {
                    let len = stmts.len();
                    for (idx, stmt) in stmts.iter().enumerate() {
                        if fctx.terminated {
                            break;
                        }
                        if idx + 1 == len && !matches!(ret_ty, CgTy::Void) {
                            if let StmtKind::Expr(e) = &stmt.kind {
                                let prev_exp = fctx.expected_ty.replace(ret_ty.clone());
                                let v = self.emit_expr(e, fctx);
                                fctx.expected_ty = prev_exp;
                                if !fctx.terminated {
                                    if let Some(ref rslot) = res_slot {
                                        self.mark_expr_escaped(e, fctx);
                                        self.mark_ptr_moved(&v.reg, fctx);
                                        let c = self.coerce_val(v, &ret_ty);
                                        self.store_into_ptr(&rslot.ptr, &c);
                                    }
                                }
                                continue;
                            }
                        }
                        self.emit_stmt(stmt, fctx);
                    }
                }
            }
        }

        // 5. Clean up callee scope & branch to `end_lbl`
        fctx.inline_ret_stack.pop();
        if pushed_yield {
            fctx.yield_stack.pop();
        }
        let callee_drops = fctx.drop_scopes.pop().unwrap_or_default();
        if !fctx.terminated {
            self.emit_drop_scope_vars(&callee_drops);
            writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{end_lbl}:").unwrap();

        // 6. Restore caller context
        fctx.locals = caller_locals;
        fctx.narrowed_option_origins = caller_narrowed;
        fctx.owner = caller_owner;
        fctx.subst = caller_subst;
        fctx.loop_stack = caller_loop_stack;
        self.current_module = caller_mod;

        if let Some(rslot) = res_slot {
            self.load_slot(&rslot)
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        }
    }

    fn emit_yield(&mut self, yargs: &[Expr], fctx: &mut FnEmitCtx) -> Val {
        // 1. Evaluate yield arguments in CALLEE context
        let mut arg_vals: Vec<Val> = Vec::with_capacity(yargs.len());
        for a in yargs {
            arg_vals.push(self.emit_expr(a, fctx));
        }

        // 2. Pop top YieldTarget
        let Some(yt) = fctx.yield_stack.pop() else {
            return Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            };
        };

        // 3. Swap to CALLER context (hiding callee's inline_ret_stack so `return` in caller block targets caller!)
        let callee_locals = std::mem::replace(&mut fctx.locals, yt.caller_locals.clone());
        let callee_narrowed =
            std::mem::replace(&mut fctx.narrowed_option_origins, yt.caller_narrowed.clone());
        let callee_owner = std::mem::replace(&mut fctx.owner, yt.caller_owner.clone());
        let callee_subst = std::mem::replace(&mut fctx.subst, yt.caller_subst.clone());
        let callee_mod = std::mem::replace(&mut self.current_module, yt.caller_mod.clone());
        let callee_loop_stack =
            std::mem::replace(&mut fctx.loop_stack, yt.caller_loop_stack.clone());
        let callee_inline_ret_stack =
            std::mem::replace(&mut fctx.inline_ret_stack, yt.caller_inline_ret_stack.clone());

        // 4. Bind block parameters (with auto-destructuring of single Tuple arg across `|k, v|`!)
        let mut bound_vals: Vec<Val> = Vec::new();
        if arg_vals.len() == 1 && yt.block.params.len() > 1 {
            if let CgTy::Tuple(elems) = arg_vals[0].ty.clone() {
                let lt = arg_vals[0].ty.llvm_name(self.opts.target);
                for (i, ety) in elems.iter().enumerate() {
                    bound_vals.push(self.load_agg_field(&lt, &arg_vals[0].reg, i, ety));
                }
            } else {
                bound_vals = arg_vals;
            }
        } else {
            bound_vals = arg_vals;
        }
        for (pname, bval) in yt.block.params.iter().zip(bound_vals.into_iter()) {
            if pname != "_" {
                let slot = self.alloc_and_init_slot(&bval);
                fctx.locals.insert(pname.clone(), slot);
            }
        }

        // 5. Wire `break` (exits yielding method) and `next` (continues to next iteration of yielding method)
        let yield_next_lbl = self.fresh_lbl("yield_next");
        let block_drop_depth = fctx.drop_scopes.len();
        let break_target = callee_inline_ret_stack
            .last()
            .map(|f| (f.end_lbl.clone(), f.base_drop_depth))
            .or_else(|| {
                fctx.loop_stack
                    .last()
                    .map(|(bl, bd, _, _)| (bl.clone(), *bd))
            })
            .unwrap_or_else(|| (yield_next_lbl.clone(), block_drop_depth));
        fctx.loop_stack.push((
            break_target.0,
            break_target.1,
            yield_next_lbl.clone(),
            block_drop_depth,
        ));

        let prev_exp = fctx.expected_ty.take();
        let res_val = self.emit_branch_stmts(&yt.block.body, fctx);
        fctx.expected_ty = prev_exp;
        fctx.loop_stack.pop();

        let block_res_slot = if !matches!(res_val.ty, CgTy::Void) {
            let z = self.zero_val(&res_val.ty);
            let s = self.alloc_and_init_slot(&z);
            if !fctx.terminated {
                self.store_into_ptr(&s.ptr, &res_val);
            }
            Some(s)
        } else {
            None
        };
        if !fctx.terminated {
            writeln!(self.body_ir, "  br label %{yield_next_lbl}").unwrap();
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{yield_next_lbl}:").unwrap();

        // 6. Restore CALLEE context and push YieldTarget back for the next `yield` in callee's loop!
        fctx.locals = callee_locals;
        fctx.narrowed_option_origins = callee_narrowed;
        fctx.owner = callee_owner;
        fctx.subst = callee_subst;
        fctx.loop_stack = callee_loop_stack;
        fctx.inline_ret_stack = callee_inline_ret_stack;
        self.current_module = callee_mod;
        fctx.yield_stack.push(yt);

        if let Some(s) = block_res_slot {
            self.load_slot(&s)
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        }
    }

    fn emit_call(
        &mut self,
        callee: &Expr,
        type_args: &[TypeArg],
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        // 0. Payload enum variant constructor: `Shape::Circle(2.5)` / `mod.Shape::Rect(3.0, 4.0)`
        if let ExprKind::Path { base, member } = &callee.kind {
            if let Some(ename) = self.resolve_type_expr_ident(base, Some(fctx)) {
                if let Some(elayout) = self.payload_enums.get(&ename).cloned() {
                    if let Some((tag, field_tys)) = elayout.variants.get(member).cloned() {
                        let pty = CgTy::PayloadEnum(ename.clone());
                        let out = self.zero_val(&pty);
                        let tgep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {tgep} = getelementptr inbounds %enum.{ename}, ptr {}, i32 0, i32 0",
                            out.reg
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  store i32 {tag}, ptr {tgep}").unwrap();
                        if !field_tys.is_empty() {
                            let tup_ty = CgTy::Tuple(field_tys.clone());
                            let tup_slot = self.zero_val(&tup_ty);
                            let tup_ll = tup_ty.llvm_name(self.opts.target);
                            for (i, (a, fty)) in args.iter().zip(field_tys.iter()).enumerate() {
                                let prev_exp = fctx.expected_ty.replace(fty.clone());
                                let av = self.emit_expr(&a.value, fctx);
                                fctx.expected_ty = prev_exp;
                                self.mark_expr_escaped(&a.value, fctx);
                                let cv = self.coerce_val(av, fty);
                                let fgep = self.fresh_tmp();
                                writeln!(
                                    self.body_ir,
                                    "  {fgep} = getelementptr inbounds {tup_ll}, ptr {}, i32 0, i32 {i}",
                                    tup_slot.reg
                                )
                                .unwrap();
                                self.store_into_ptr(&fgep, &cv);
                            }
                            let pgep = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {pgep} = getelementptr inbounds %enum.{ename}, ptr {}, i32 0, i32 1",
                                out.reg
                            )
                            .unwrap();
                            self.emit_memcpy(&pgep, &tup_slot.reg, &tup_ty);
                        }
                        return out;
                    }
                }
            }
        }

        // 1. Free function or built-in call (or local `Fn(...)` variable indirect call!)
        if let ExprKind::Ident(name) = &callee.kind {
            if let Some(slot) = fctx.locals.get(name).cloned() {
                if let CgTy::Fn { params, ret } = slot.ty.clone() {
                    let fn_val = self.load_slot(&slot);
                    return self.emit_indirect_call(fn_val, &params, &ret, args, fctx);
                }
            }
            // Option / Result constructors: `Some(v)`, `Ok(v)`, `Err(e)`
            if name == "Some" {
                let target_inner = match &fctx.expected_ty {
                    Some(CgTy::Option(t)) if !matches!(t.as_ref(), CgTy::Void) => {
                        Some(t.as_ref().clone())
                    }
                    _ => None,
                };
                let prev_exp = fctx.expected_ty.take();
                fctx.expected_ty = target_inner.clone();
                let v = if let Some(a0) = args.first() {
                    self.emit_expr(&a0.value, fctx)
                } else {
                    Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    }
                };
                fctx.expected_ty = prev_exp;
                let inner_val = if let Some(ti) = target_inner {
                    self.coerce_val(v, &ti)
                } else {
                    v
                };
                if let Some(a0) = args.first() {
                    if self.is_droppable(&inner_val.ty) {
                        self.mark_expr_escaped(&a0.value, fctx);
                    }
                }
                return self.make_some(inner_val);
            }
            if name == "Ok" {
                let (target_ok, target_err) = match &fctx.expected_ty {
                    Some(CgTy::Result(ok, err)) => (Some(ok.as_ref().clone()), err.as_ref().clone()),
                    _ => match &fctx.ret_ty {
                        CgTy::Result(ok, err) => (Some(ok.as_ref().clone()), err.as_ref().clone()),
                        _ => (None, CgTy::Void),
                    },
                };
                let prev_exp = fctx.expected_ty.take();
                fctx.expected_ty = target_ok.clone();
                let v = if let Some(a0) = args.first() {
                    self.emit_expr(&a0.value, fctx)
                } else {
                    Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    }
                };
                fctx.expected_ty = prev_exp;
                let ok_val = match target_ok {
                    Some(tok) if !matches!(tok, CgTy::Void) => self.coerce_val(v, &tok),
                    _ => v,
                };
                if let Some(a0) = args.first() {
                    if self.is_droppable(&ok_val.ty) {
                        self.mark_expr_escaped(&a0.value, fctx);
                    }
                }
                return self.make_result_ok(ok_val, target_err);
            }
            if name == "Err" {
                let (target_ok, target_err) = match &fctx.expected_ty {
                    Some(CgTy::Result(ok, err)) => (ok.as_ref().clone(), Some(err.as_ref().clone())),
                    _ => match &fctx.ret_ty {
                        CgTy::Result(ok, err) => (ok.as_ref().clone(), Some(err.as_ref().clone())),
                        _ => (CgTy::Void, None),
                    },
                };
                let prev_exp = fctx.expected_ty.take();
                fctx.expected_ty = target_err.clone();
                let ev = if let Some(a0) = args.first() {
                    self.emit_expr(&a0.value, fctx)
                } else {
                    Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    }
                };
                fctx.expected_ty = prev_exp;
                let err_val = match target_err {
                    Some(terr) if !matches!(terr, CgTy::Void) => self.coerce_val(ev, &terr),
                    _ => ev,
                };
                if let Some(a0) = args.first() {
                    if self.is_droppable(&err_val.ty) {
                        self.mark_expr_escaped(&a0.value, fctx);
                    }
                }
                return self.make_result_err(target_ok, err_val);
            }
            // `old(expr)` inside `ensures`
            if name == "old" && args.len() == 1 {
                let key = format!("{:?}", args[0].value.kind);
                if let Some(snap) = fctx.old_snapshots.get(&key).cloned() {
                    return snap;
                }
                return self.emit_expr(&args[0].value, fctx);
            }

            // `task_scope do |s| ... end` (Real POSIX pthreads structured concurrency!)
            if name == "task_scope" {
                if let Some(blk) = block {
                    return self.emit_task_scope(blk, fctx);
                }
            }

            // `region do |arena| ... end`
            if name == "region" {
                if let Some(blk) = block {
                    let sz = self.opts.target.size_ty();
                    let arena = self.fresh_tmp();
                    writeln!(self.body_ir, "  {arena} = call ptr @dm_region_new({sz} 4096)")
                        .unwrap();
                    let saved = fctx.locals.clone();
                    if let Some(p) = blk.params.first() {
                        let slot = self.alloc_and_init_slot(&Val {
                            reg: arena.clone(),
                            ty: CgTy::DmRegion,
                        });
                        fctx.locals.insert(p.clone(), slot);
                    }
                    let mut last = Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                    for (i, s) in blk.body.iter().enumerate() {
                        if fctx.terminated {
                            break;
                        }
                        if i + 1 == blk.body.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                last = self.emit_expr(e, fctx);
                                continue;
                            }
                        }
                        self.emit_stmt(s, fctx);
                    }
                    fctx.locals = saved;
                    if !fctx.terminated {
                        writeln!(self.body_ir, "  call void @dm_region_free(ptr {arena})").unwrap();
                    }
                    return last;
                }
            }

            // Ruby-style IO & assertions
            if matches!(name.as_str(), "puts" | "print" | "eputs" | "eprint") {
                if let Some(arg) = args.first() {
                    let v = self.emit_expr(&arg.value, fctx);
                    self.emit_io_print(name, v);
                } else if name == "puts" || name == "eputs" {
                    let empty = self.make_static_str("");
                    let rt = if name == "eputs" {
                        "@dm_rt_eputs_str"
                    } else {
                        "@dm_rt_puts_str"
                    };
                    writeln!(self.body_ir, "  call void {rt}(ptr {})", empty.reg).unwrap();
                }
                return Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
            }
            if name == "assert" && !args.is_empty() {
                let v = self.emit_expr(&args[0].value, fctx);
                let fname = fctx.fn_name.clone();
                self.emit_contract_assert("assert", &fname, &v);
                return Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
            }

            // Struct constructor `Point(x: 1, y: 2)` or `Box[Int64](val: 42)` or `Box(val: 42)`
            if self.structs.contains_key(name) {
                return self.emit_struct_init(name, args, fctx);
            }
            if self.generic_structs.contains_key(name) {
                if !type_args.is_empty() {
                    let mangled =
                        self.instantiate_struct_from_type_args(name, type_args, &fctx.subst);
                    return self.emit_struct_init(&mangled, args, fctx);
                } else {
                    return self.emit_inferred_generic_struct_init(name, args, fctx);
                }
            }

            // `self.method(args)` implicit call inside `impl`
            if let Some(owner) = fctx.owner.clone() {
                let self_ptr = fctx
                    .locals
                    .get("self")
                    .map(|s| s.ptr.clone())
                    .unwrap_or_else(|| "%self".to_string());
                if let Some((bmod, bmdecl, bsubst)) = self.find_block_method(&owner, name) {
                    let sty = self.owner_cgty(&owner);
                    return self.emit_inline_yield_call(
                        &bmdecl,
                        Some((self_ptr, sty)),
                        type_args,
                        args,
                        block,
                        &bsubst,
                        &bmod,
                        fctx,
                    );
                }
                if let Some(meta) = self
                    .method_metas
                    .get(&(owner.clone(), name.clone()))
                    .cloned()
                    .or_else(|| self.ensure_generic_method(&owner, name))
                {
                    return self.emit_direct_call_with_block(&meta, Some(&self_ptr), args, block, fctx);
                }
            }

            // Free block/yielding function (`def repeat(n: Int64); ... yield i ... end`)
            if let Some((bmod, bfdecl)) = self
                .module_block_fns
                .get(&(self.current_module.clone(), name.clone()))
                .cloned()
                .map(|f| (self.current_module.clone(), f))
                .or_else(|| self.block_fns.get(name).cloned())
            {
                return self.emit_inline_yield_call(
                    &bfdecl,
                    None,
                    type_args,
                    args,
                    block,
                    &HashMap::new(),
                    &bmod,
                    fctx,
                );
            }

            // Regular function: check module-local first (private + public), then global public
            if let Some(meta) = self
                .module_fn_metas
                .get(&(self.current_module.clone(), name.clone()))
                .cloned()
                .or_else(|| self.fn_metas.get(name).cloned())
            {
                return self.emit_direct_call_with_block(&meta, None, args, block, fctx);
            }

            // Generic or trait-polymorphic function -> monomorphize on demand!
            if let Some((gmod, gdecl)) = self
                .module_generic_fns
                .get(&(self.current_module.clone(), name.clone()))
                .cloned()
                .map(|g| (self.current_module.clone(), g))
                .or_else(|| self.generic_fns.get(name).cloned())
            {
                return self.emit_generic_fn_call(
                    &gdecl,
                    None,
                    type_args,
                    args,
                    fctx,
                    &gmod,
                );
            }
        }

        // 2. Method / Type constructor call: `base.method(args) [block]`
        if let ExprKind::FieldAccess {
            base,
            field,
            safe_nav,
        } = &callee.kind
        {
            if *safe_nav {
                let prev_exp = fctx.expected_ty.take();
                let bval = self.emit_expr(base, fctx);
                fctx.expected_ty = prev_exp;
                return self.emit_safe_nav(bval, field, args, block, fctx);
            }
            // Static namespace builtins: `File.*`, `Math.*`, `Bits.*`, `Simd.*`, `Clock.*`, `Env.*`, `Ffi.*`, `extern_spec` libs, and qualified module calls (`fs.read_string`)!
            if let ExprKind::Ident(bname) = &base.kind {
                match bname.as_str() {
                    "File"
                        if matches!(
                            field.as_str(),
                            "read" | "write" | "exists?" | "append" | "remove" | "size"
                        ) =>
                    {
                        return self.emit_file_call(field, args, fctx);
                    }
                    "Math" => return self.emit_math_call(field, args, fctx),
                    "Bits" => return self.emit_bits_call(field, args, fctx),
                    "Simd" => return self.emit_simd_call(field, args, fctx),
                    "Clock" => return self.emit_clock_call(field, args, fctx),
                    "Env" => return self.emit_env_call(field, args, fctx),
                    "Ffi" => return self.emit_ffi_call(field, args, fctx),
                    "Target" => return self.emit_target_call(field),
                    "Mem" => return self.emit_mem_call(field, type_args, args, fctx),
                    "Atomic" => return self.emit_atomic_call(field, args, fctx),
                    _ => {}
                }
                // Static methods on generic type param (e.g. `K.default` inside `impl[K, V]`)
                if let Some(sub_ty) = fctx.subst.get(bname).cloned() {
                    let concrete_name = match &sub_ty {
                        CgTy::Struct(s) => Some(s.clone()),
                        other => Self::cgty_builtin_name(other).map(|s| s.to_string()),
                    };
                    if let Some(cname) = concrete_name {
                        if let Some(meta) = self
                            .method_metas
                            .get(&(cname.clone(), field.clone()))
                            .cloned()
                            .or_else(|| self.ensure_generic_method(&cname, field))
                        {
                            return self.emit_direct_call(&meta, Some("null"), args, fctx);
                        }
                    }
                }
            }
            // Qualified module function call: e.g. `json.parse(s)`, `std.fs.read_string(p)`, `map.group_by(...) { ... }`
            if let Some(target_mod) = self.resolve_module_expr(base, Some(fctx)) {
                if let Some(bfdecl) = self
                    .module_block_fns
                    .get(&(target_mod.clone(), field.clone()))
                    .cloned()
                {
                    return self.emit_inline_yield_call(
                        &bfdecl,
                        None,
                        type_args,
                        args,
                        block,
                        &HashMap::new(),
                        &target_mod,
                        fctx,
                    );
                }
                if let Some(meta) = self
                    .module_fn_metas
                    .get(&(target_mod.clone(), field.clone()))
                    .cloned()
                {
                    return self.emit_direct_call_with_block(&meta, None, args, block, fctx);
                }
                if let Some(gdecl) = self
                    .module_generic_fns
                    .get(&(target_mod.clone(), field.clone()))
                    .cloned()
                {
                    return self.emit_generic_fn_call(
                        &gdecl,
                        Some(&target_mod),
                        type_args,
                        args,
                        fctx,
                        &target_mod,
                    );
                }
            }
            // Static methods / extern calls on bare or module-qualified types (e.g. `GraphNode.root(...)`, `sqlite.SqliteDb.open(...)`, `process.Command.new("true")`)
            if let Some(bname) = self.resolve_type_expr_ident(base, Some(fctx)) {
                if let Some(emeta) = self
                    .extern_fns
                    .get(&(bname.clone(), field.clone()))
                    .cloned()
                {
                    return self.emit_extern_call(&emeta, args, fctx);
                }
                let has_named = args.iter().any(|a| a.name.is_some());
                if !(field == "new" && has_named) {
                    if let Some(meta) = self
                        .method_metas
                        .get(&(bname.clone(), field.clone()))
                        .cloned()
                    {
                        return self.emit_direct_call_with_block(&meta, Some("null"), args, block, fctx);
                    }
                }
            }
            // Static methods on generic structs: e.g. `Box[Int64].wrap(42)`, `mod.Box[Int64].wrap(42)`
            if let ExprKind::Call {
                callee: inner_callee,
                type_args: base_targs,
                ..
            } = &base.kind
            {
                if let Some(bname) = self.resolve_type_expr_ident(inner_callee, Some(fctx)) {
                    if self.generic_structs.contains_key(&bname) {
                        let mangled = self.instantiate_struct_from_type_args(
                            &bname,
                            base_targs,
                            &fctx.subst,
                        );
                        let has_named = args.iter().any(|a| a.name.is_some());
                        if !(field == "new" && has_named) {
                            if let Some(meta) = self.ensure_generic_method(&mangled, field) {
                                return self.emit_direct_call(&meta, Some("null"), args, fctx);
                            }
                        }
                        if field == "new" {
                            return self.emit_struct_init(&mangled, args, fctx);
                        }
                    }
                }
            }
            // Constructors: `Struct.new(...)`, `Box.new(...)`, `StringBuf.with_capacity(...)`, `Array[T].new`, `Pool[T].new`, `FixedArray.filled(v)`
            if matches!(field.as_str(), "new" | "with_capacity" | "filled") {
                if let Some(v) = self.try_emit_type_constructor(base, args, fctx) {
                    return v;
                }
            }

            // If `base` is an Option[T] narrowed to T, still allow explicit `.unwrap()` / `.unwrap_or(...)` / `.some?` / `.none?`!
            if let Some(v) = self.try_emit_narrowed_option_method(base, field, fctx) {
                return v;
            }

            // Special receiver-mutating methods need lvalue pointer if available
            let bval = if let Some((ptr, ty)) = self.emit_lvalue_ptr(base, fctx) {
                if ty.is_aggregate() {
                    Val { reg: ptr, ty }
                } else {
                    self.load_slot(&LocalSlot { ptr, ty })
                }
            } else {
                self.emit_expr(base, fctx)
            };
            // Calling a `Fn(...)` struct field directly: e.g. `route.handler(req)`
            if let CgTy::Struct(ref sname) = bval.ty {
                if !self.method_metas.contains_key(&(sname.clone(), field.clone())) {
                    if let Some(layout) = self.structs.get(sname).cloned() {
                        if let Some((fidx, (_, CgTy::Fn { params, ret }))) = layout
                            .fields
                            .iter()
                            .enumerate()
                            .find(|(_, (n, _))| n == field)
                        {
                            let gep = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {gep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {fidx}",
                                bval.reg
                            )
                            .unwrap();
                            let fptr = self.fresh_tmp();
                            writeln!(self.body_ir, "  {fptr} = load ptr, ptr {gep}").unwrap();
                            let fn_val = Val {
                                reg: fptr,
                                ty: CgTy::Fn {
                                    params: params.clone(),
                                    ret: ret.clone(),
                                },
                            };
                            return self.emit_indirect_call(fn_val, params, ret, args, fctx);
                        }
                    }
                }
            }
            return self.emit_field_or_method(bval, field, args, block, fctx);
        }

        // Calling `@handler(args...)` (struct field of type `Fn`) or arbitrary expression returning `Fn`
        // (e.g. `handlers[i](x)`, `make_handler()(x)`, `(|x: Int64| x + 1)(41)`).
        let cval = self.emit_expr(callee, fctx);
        if let CgTy::Fn { params, ret } = cval.ty.clone() {
            return self.emit_indirect_call(cval, &params, &ret, args, fctx);
        }

        Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        }
    }

    fn emit_file_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "read" if !args.is_empty() => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let ps = self.string_to_str(&pv);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_file_read(ptr {}, ptr {})",
                    out.reg, ps.reg
                )
                .unwrap();
                out
            }
            "write" if args.len() >= 2 => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let cv = self.emit_expr(&args[1].value, fctx);
                let ps = self.string_to_str(&pv);
                let cs = self.string_to_str(&cv);
                let r = self.fresh_tmp();
                let b = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {r} = call i32 @dm_rt_file_write(ptr {}, ptr {})",
                    ps.reg, cs.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {b} = icmp ne i32 {r}, 0").unwrap();
                Val { reg: b, ty: CgTy::I1 }
            }
            "exists?" if !args.is_empty() => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let ps = self.string_to_str(&pv);
                let r = self.fresh_tmp();
                let b = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {r} = call i32 @dm_rt_file_exists(ptr {})",
                    ps.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {b} = icmp ne i32 {r}, 0").unwrap();
                Val { reg: b, ty: CgTy::I1 }
            }
            "append" if args.len() >= 2 => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let cv = self.emit_expr(&args[1].value, fctx);
                let ps = self.string_to_str(&pv);
                let cs = self.string_to_str(&cv);
                let r = self.fresh_tmp();
                let b = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {r} = call i32 @dm_rt_file_append(ptr {}, ptr {})",
                    ps.reg, cs.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {b} = icmp ne i32 {r}, 0").unwrap();
                Val { reg: b, ty: CgTy::I1 }
            }
            "remove" if !args.is_empty() => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let ps = self.string_to_str(&pv);
                let r = self.fresh_tmp();
                let b = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {r} = call i32 @dm_rt_file_remove(ptr {})",
                    ps.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {b} = icmp ne i32 {r}, 0").unwrap();
                Val { reg: b, ty: CgTy::I1 }
            }
            "size" if !args.is_empty() => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let ps = self.string_to_str(&pv);
                let r = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {r} = call i64 @dm_rt_file_size(ptr {})",
                    ps.reg
                )
                .unwrap();
                Val {
                    reg: r,
                    ty: CgTy::I64,
                }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::I1,
            },
        }
    }

    fn emit_math_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "sqrt" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let t = self.fresh_tmp();
                let fmf = self.fmf();
                writeln!(
                    self.body_ir,
                    "  {t} = call {fmf}double @llvm.sqrt.f64(double {})",
                    fv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::F64,
                }
            }
            "abs" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let t = self.fresh_tmp();
                let fmf = self.fmf();
                writeln!(
                    self.body_ir,
                    "  {t} = call {fmf}double @llvm.fabs.f64(double {})",
                    fv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::F64,
                }
            }
            "floor" | "ceil" | "round" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call double @llvm.{method}.f64(double {})",
                    fv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::F64,
                }
            }
            "cbrt" | "sin" | "cos" | "tan" | "exp" | "ln" | "log2" | "log10"
                if !args.is_empty() =>
            {
                let v = self.emit_expr(&args[0].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call double @dm_f64_{method}(double {})",
                    fv.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::F64,
                }
            }
            "atan2" | "pow" | "fmod" if args.len() >= 2 => {
                let v0 = self.emit_expr(&args[0].value, fctx);
                let v1 = self.emit_expr(&args[1].value, fctx);
                let f0 = self.coerce_val(v0, &CgTy::F64);
                let f1 = self.coerce_val(v1, &CgTy::F64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call double @dm_f64_{method}(double {}, double {})",
                    f0.reg, f1.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::F64,
                }
            }
            "nan?" | "is_nan?" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = fcmp uno double {}, {}",
                    fv.reg, fv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::I1,
                }
            }
            "finite?" | "is_finite?" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let a = self.fresh_tmp();
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {a} = call double @llvm.fabs.f64(double {})",
                    fv.reg
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  {t} = fcmp olt double {a}, 0x7FF0000000000000"
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::I1,
                }
            }
            "fmt_f64" if args.len() >= 2 => {
                let v = self.emit_expr(&args[0].value, fctx);
                let p = self.emit_expr(&args[1].value, fctx);
                let fv = self.coerce_val(v, &CgTy::F64);
                let pv = self.coerce_val(p, &CgTy::I32);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_f64_format(ptr {}, double {}, i32 {})",
                    out.reg, fv.reg, pv.reg
                )
                .unwrap();
                out
            }
            _ => Val {
                reg: "0.0".to_string(),
                ty: CgTy::F64,
            },
        }
    }

    fn emit_bits_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "popcount" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let uv = self.coerce_val(v, &CgTy::U64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i64 @llvm.ctpop.i64(i64 {})",
                    uv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::U64,
                }
            }
            "clz" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let uv = self.coerce_val(v, &CgTy::U64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i64 @llvm.ctlz.i64(i64 {}, i1 false)",
                    uv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::U64,
                }
            }
            "ctz" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let uv = self.coerce_val(v, &CgTy::U64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i64 @llvm.cttz.i64(i64 {}, i1 false)",
                    uv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::U64,
                }
            }
            "bswap64" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let uv = self.coerce_val(v, &CgTy::U64);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i64 @llvm.bswap.i64(i64 {})",
                    uv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::U64,
                }
            }
            "bswap32" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let uv = self.coerce_val(v, &CgTy::U32);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i32 @llvm.bswap.i32(i32 {})",
                    uv.reg
                )
                .unwrap();
                self.stats.intrinsics_lowered += 1;
                Val {
                    reg: t,
                    ty: CgTy::U32,
                }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::U64,
            },
        }
    }

    fn emit_generic_fn_call(
        &mut self,
        gdecl: &FnDecl,
        mod_prefix: Option<&str>,
        type_args: &[TypeArg],
        args: &[Arg],
        fctx: &mut FnEmitCtx,
        mod_ctx: &str,
    ) -> Val {
        let regular_params: Vec<(ParamMode, &str, &TypeExpr, Option<&Expr>)> = gdecl
            .params
            .iter()
            .filter_map(|p| match p {
                Param::Regular {
                    mode,
                    name,
                    ty,
                    default,
                    ..
                } => Some((*mode, name.as_str(), ty, default.as_ref())),
                Param::Uses { .. } => None,
            })
            .collect();
        let mut ordered: Vec<Option<&Arg>> = vec![None; regular_params.len()];
        let mut pos_idx = 0usize;
        for a in args {
            if let Some(ref aname) = a.name {
                if let Some(idx) = regular_params.iter().position(|(_, n, _, _)| n == aname) {
                    ordered[idx] = Some(a);
                }
            } else {
                while pos_idx < ordered.len() && ordered[pos_idx].is_some() {
                    pos_idx += 1;
                }
                if pos_idx < ordered.len() {
                    ordered[pos_idx] = Some(a);
                    pos_idx += 1;
                }
            }
        }
        let mut eval_args = Vec::new();
        for (i, (mode, _, _, def_expr)) in regular_params.iter().enumerate() {
            if let Some(a) = ordered.get(i).copied().flatten() {
                if *mode == ParamMode::Mut {
                    let inner = match &a.value.kind {
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            expr,
                        } => expr.as_ref(),
                        _ => &a.value,
                    };
                    if let Some((ptr, ty)) = self.emit_lvalue_ptr(inner, fctx) {
                        eval_args.push(Val { reg: ptr, ty });
                        continue;
                    }
                    let v = self.emit_expr(&a.value, fctx);
                    let slot = self.store_to_slot(&v);
                    eval_args.push(Val {
                        reg: slot.ptr,
                        ty: slot.ty,
                    });
                    continue;
                }
                eval_args.push(self.emit_expr(&a.value, fctx));
                if *mode == ParamMode::Take {
                    self.mark_expr_escaped(&a.value, fctx);
                }
            } else if let Some(de) = def_expr {
                eval_args.push(self.emit_expr(de, fctx));
            }
        }
        let mut subst = HashMap::new();
        let mut generic_names = HashSet::new();
        for (i, gp) in gdecl.generics.iter().enumerate() {
            if let GenericParam::Type { name: gp_name, .. } = gp {
                generic_names.insert(gp_name.clone());
                if let Some(TypeArg::Type(t)) = type_args.get(i) {
                    let cty = self.lower_type(t, &fctx.subst);
                    subst.insert(gp_name.clone(), cty);
                }
            }
        }
        for ((_, _, pty, _), av) in regular_params.iter().zip(eval_args.iter()) {
            self.unify_type_expr(pty, &av.ty, &generic_names, &mut subst);
        }
        let mut suffix_parts = Vec::new();
        if !gdecl.generics.is_empty() {
            for gp in &gdecl.generics {
                if let GenericParam::Type { name: gp_name, .. } = gp {
                    let cty = subst.get(gp_name).cloned().unwrap_or(CgTy::I64);
                    suffix_parts.push(cty.mangle());
                }
            }
        } else {
            for p in &gdecl.params {
                if let Param::Regular { ty, .. } = p {
                    let tname = self.type_ident(ty);
                    if self.traits.contains_key(&tname) {
                        if let Some(cty) = subst.get(&tname) {
                            suffix_parts.push(cty.mangle());
                        }
                    }
                }
            }
        }
        let mono_name = if let Some(mp) = mod_prefix {
            format!(
                "dm_mod_{}__{}__{}",
                sanitize_sym(mp),
                sanitize_sym(&gdecl.name),
                suffix_parts.join("_")
            )
        } else {
            format!(
                "dm_fn_{}__{}",
                sanitize_sym(&gdecl.name),
                suffix_parts.join("_")
            )
        };
        let meta = self.build_fn_meta(gdecl, None, Some(&mono_name), &subst);
        if self.monomorphized.insert(mono_name.clone()) {
            self.pending_monos
                .push((mono_name, gdecl.clone(), None, subst, mod_ctx.to_string()));
        }
        self.emit_direct_call_with_vals(&meta, None, eval_args, fctx)
    }

    fn emit_simd_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        let fmf = self.fmf();
        match method {
            "add_f64x4" | "sub_f64x4" | "mul_f64x4" | "min_f64x4" | "max_f64x4"
                if args.len() >= 2 =>
            {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vr = self.fresh_tmp();
                let out = self.alloc_agg(&CgTy::FixedArray(Box::new(CgTy::F64), 4));
                writeln!(self.body_ir, "  {va} = load <4 x double>, ptr {}, align 8", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x double>, ptr {}, align 8", b.reg).unwrap();
                match method {
                    "add_f64x4" => writeln!(self.body_ir, "  {vr} = fadd {fmf}<4 x double> {va}, {vb}").unwrap(),
                    "sub_f64x4" => writeln!(self.body_ir, "  {vr} = fsub {fmf}<4 x double> {va}, {vb}").unwrap(),
                    "mul_f64x4" => writeln!(self.body_ir, "  {vr} = fmul {fmf}<4 x double> {va}, {vb}").unwrap(),
                    "min_f64x4" => writeln!(self.body_ir, "  {vr} = call <4 x double> @llvm.minnum.v4f64(<4 x double> {va}, <4 x double> {vb})").unwrap(),
                    _ => writeln!(self.body_ir, "  {vr} = call <4 x double> @llvm.maxnum.v4f64(<4 x double> {va}, <4 x double> {vb})").unwrap(),
                }
                writeln!(self.body_ir, "  store <4 x double> {vr}, ptr {}, align 8", out.reg).unwrap();
                self.stats.intrinsics_lowered += 1;
                out
            }
            "fma_f64x4" if args.len() >= 3 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let c = self.emit_expr(&args[2].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vc = self.fresh_tmp();
                let vr = self.fresh_tmp();
                let out = self.alloc_agg(&CgTy::FixedArray(Box::new(CgTy::F64), 4));
                writeln!(self.body_ir, "  {va} = load <4 x double>, ptr {}, align 8", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x double>, ptr {}, align 8", b.reg).unwrap();
                writeln!(self.body_ir, "  {vc} = load <4 x double>, ptr {}, align 8", c.reg).unwrap();
                writeln!(self.body_ir, "  {vr} = call <4 x double> @llvm.fma.v4f64(<4 x double> {va}, <4 x double> {vb}, <4 x double> {vc})").unwrap();
                writeln!(self.body_ir, "  store <4 x double> {vr}, ptr {}, align 8", out.reg).unwrap();
                self.stats.intrinsics_lowered += 1;
                out
            }
            "hsum_f64x4" if !args.is_empty() => {
                let a = self.emit_expr(&args[0].value, fctx);
                let va = self.fresh_tmp();
                let r = self.fresh_tmp();
                writeln!(self.body_ir, "  {va} = load <4 x double>, ptr {}, align 8", a.reg).unwrap();
                writeln!(self.body_ir, "  {r} = call {fmf}double @llvm.vector.reduce.fadd.v4f64(double -0.0, <4 x double> {va})").unwrap();
                self.stats.intrinsics_lowered += 1;
                Val { reg: r, ty: CgTy::F64 }
            }
            "dot_f64x4" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vm = self.fresh_tmp();
                let r = self.fresh_tmp();
                writeln!(self.body_ir, "  {va} = load <4 x double>, ptr {}, align 8", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x double>, ptr {}, align 8", b.reg).unwrap();
                writeln!(self.body_ir, "  {vm} = fmul {fmf}<4 x double> {va}, {vb}").unwrap();
                writeln!(self.body_ir, "  {r} = call {fmf}double @llvm.vector.reduce.fadd.v4f64(double -0.0, <4 x double> {vm})").unwrap();
                self.stats.intrinsics_lowered += 1;
                Val { reg: r, ty: CgTy::F64 }
            }
            "add_f32x4" | "sub_f32x4" | "mul_f32x4" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vr = self.fresh_tmp();
                let out = self.alloc_agg(&CgTy::FixedArray(Box::new(CgTy::F32), 4));
                writeln!(self.body_ir, "  {va} = load <4 x float>, ptr {}, align 4", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x float>, ptr {}, align 4", b.reg).unwrap();
                let op = match method { "add_f32x4" => "fadd", "sub_f32x4" => "fsub", _ => "fmul" };
                writeln!(self.body_ir, "  {vr} = {op} {fmf}<4 x float> {va}, {vb}").unwrap();
                writeln!(self.body_ir, "  store <4 x float> {vr}, ptr {}, align 4", out.reg).unwrap();
                self.stats.intrinsics_lowered += 1;
                out
            }
            "fma_f32x4" if args.len() >= 3 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let c = self.emit_expr(&args[2].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vc = self.fresh_tmp();
                let vr = self.fresh_tmp();
                let out = self.alloc_agg(&CgTy::FixedArray(Box::new(CgTy::F32), 4));
                writeln!(self.body_ir, "  {va} = load <4 x float>, ptr {}, align 4", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x float>, ptr {}, align 4", b.reg).unwrap();
                writeln!(self.body_ir, "  {vc} = load <4 x float>, ptr {}, align 4", c.reg).unwrap();
                writeln!(self.body_ir, "  {vr} = call <4 x float> @llvm.fma.v4f32(<4 x float> {va}, <4 x float> {vb}, <4 x float> {vc})").unwrap();
                writeln!(self.body_ir, "  store <4 x float> {vr}, ptr {}, align 4", out.reg).unwrap();
                self.stats.intrinsics_lowered += 1;
                out
            }
            "hsum_f32x4" if !args.is_empty() => {
                let a = self.emit_expr(&args[0].value, fctx);
                let va = self.fresh_tmp();
                let r = self.fresh_tmp();
                writeln!(self.body_ir, "  {va} = load <4 x float>, ptr {}, align 4", a.reg).unwrap();
                writeln!(self.body_ir, "  {r} = call {fmf}float @llvm.vector.reduce.fadd.v4f32(float -0.0, <4 x float> {va})").unwrap();
                self.stats.intrinsics_lowered += 1;
                Val { reg: r, ty: CgTy::F32 }
            }
            "dot_f32x4" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vm = self.fresh_tmp();
                let r = self.fresh_tmp();
                writeln!(self.body_ir, "  {va} = load <4 x float>, ptr {}, align 4", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x float>, ptr {}, align 4", b.reg).unwrap();
                writeln!(self.body_ir, "  {vm} = fmul {fmf}<4 x float> {va}, {vb}").unwrap();
                writeln!(self.body_ir, "  {r} = call {fmf}float @llvm.vector.reduce.fadd.v4f32(float -0.0, <4 x float> {vm})").unwrap();
                self.stats.intrinsics_lowered += 1;
                Val { reg: r, ty: CgTy::F32 }
            }
            "add_i32x4" | "sub_i32x4" | "mul_i32x4" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vr = self.fresh_tmp();
                let out = self.alloc_agg(&CgTy::FixedArray(Box::new(CgTy::I32), 4));
                writeln!(self.body_ir, "  {va} = load <4 x i32>, ptr {}, align 4", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <4 x i32>, ptr {}, align 4", b.reg).unwrap();
                let op = match method { "add_i32x4" => "add", "sub_i32x4" => "sub", _ => "mul" };
                writeln!(self.body_ir, "  {vr} = {op} <4 x i32> {va}, {vb}").unwrap();
                writeln!(self.body_ir, "  store <4 x i32> {vr}, ptr {}, align 4", out.reg).unwrap();
                self.stats.intrinsics_lowered += 1;
                out
            }
            "hsum_i32x4" if !args.is_empty() => {
                let a = self.emit_expr(&args[0].value, fctx);
                let va = self.fresh_tmp();
                let r = self.fresh_tmp();
                writeln!(self.body_ir, "  {va} = load <4 x i32>, ptr {}, align 4", a.reg).unwrap();
                writeln!(self.body_ir, "  {r} = call i32 @llvm.vector.reduce.add.v4i32(<4 x i32> {va})").unwrap();
                self.stats.intrinsics_lowered += 1;
                Val { reg: r, ty: CgTy::I32 }
            }
            "add_u8x16" | "xor_u8x16" | "min_u8x16" | "max_u8x16" if args.len() >= 2 => {
                let a = self.emit_expr(&args[0].value, fctx);
                let b = self.emit_expr(&args[1].value, fctx);
                let va = self.fresh_tmp();
                let vb = self.fresh_tmp();
                let vr = self.fresh_tmp();
                let out = self.alloc_agg(&CgTy::FixedArray(Box::new(CgTy::U8), 16));
                writeln!(self.body_ir, "  {va} = load <16 x i8>, ptr {}, align 1", a.reg).unwrap();
                writeln!(self.body_ir, "  {vb} = load <16 x i8>, ptr {}, align 1", b.reg).unwrap();
                match method {
                    "add_u8x16" => writeln!(self.body_ir, "  {vr} = add <16 x i8> {va}, {vb}").unwrap(),
                    "xor_u8x16" => writeln!(self.body_ir, "  {vr} = xor <16 x i8> {va}, {vb}").unwrap(),
                    "min_u8x16" => writeln!(self.body_ir, "  {vr} = call <16 x i8> @llvm.umin.v16i8(<16 x i8> {va}, <16 x i8> {vb})").unwrap(),
                    _ => writeln!(self.body_ir, "  {vr} = call <16 x i8> @llvm.umax.v16i8(<16 x i8> {va}, <16 x i8> {vb})").unwrap(),
                }
                writeln!(self.body_ir, "  store <16 x i8> {vr}, ptr {}, align 1", out.reg).unwrap();
                self.stats.intrinsics_lowered += 1;
                out
            }
            _ => Val { reg: "0".to_string(), ty: CgTy::I64 },
        }
    }

    fn emit_clock_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "now_ms" => {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i64 @dm_rt_time_now_ms()").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I64,
                }
            }
            "monotonic_ns" => {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i64 @dm_rt_time_monotonic_ns()").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I64,
                }
            }
            "sleep_ms" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let ms = self.coerce_val(v, &CgTy::I64);
                let ns = self.fresh_tmp();
                writeln!(self.body_ir, "  {ns} = mul i64 {}, 1000000", ms.reg).unwrap();
                writeln!(self.body_ir, "  call void @dm_rt_sleep_ns(i64 {ns})").unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "sleep_ns" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let ns = self.coerce_val(v, &CgTy::I64);
                writeln!(self.body_ir, "  call void @dm_rt_sleep_ns(i64 {})", ns.reg).unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            },
        }
    }

    fn emit_target_call(&mut self, method: &str) -> Val {
        let spec = self.opts.target_spec();
        match method {
            "os" => self.make_static_str(spec.os.as_str()),
            "arch" => self.make_static_str(spec.arch.as_cfg_str()),
            "family" => self.make_static_str(spec.family()),
            "is_unix?" => Val {
                reg: if spec.os.is_unix() { "1" } else { "0" }.to_string(),
                ty: CgTy::I1,
            },
            "is_windows?" => Val {
                reg: if spec.os.is_windows() { "1" } else { "0" }.to_string(),
                ty: CgTy::I1,
            },
            "is_wasm?" => Val {
                reg: if spec.is_wasm() { "1" } else { "0" }.to_string(),
                ty: CgTy::I1,
            },
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            },
        }
    }

    fn emit_addr_arg_to_ptr(&mut self, arg: &Expr, fctx: &mut FnEmitCtx) -> String {
        let v = self.emit_expr(arg, fctx);
        if matches!(v.ty, CgTy::RawPtr | CgTy::Fn { .. }) {
            v.reg
        } else {
            let sz_cgty = if self.opts.target.is_64bit() {
                CgTy::U64
            } else {
                CgTy::U32
            };
            let iv = self.coerce_val(v, &sz_cgty);
            let sz_ll = self.opts.target.size_ty();
            let p = self.fresh_tmp();
            writeln!(self.body_ir, "  {p} = inttoptr {sz_ll} {} to ptr", iv.reg).unwrap();
            p
        }
    }

    fn emit_mem_call(
        &mut self,
        method: &str,
        type_args: &[TypeArg],
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        match method {
            "volatile_read_u8" if !args.is_empty() => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = load volatile i8, ptr {p}, align 1").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::U8,
                }
            }
            "volatile_read_u16" if !args.is_empty() => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = load volatile i16, ptr {p}, align 2").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::U16,
                }
            }
            "volatile_read_u32" if !args.is_empty() => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = load volatile i32, ptr {p}, align 4").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::U32,
                }
            }
            "volatile_read_u64" if !args.is_empty() => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let t = self.fresh_tmp();
                let align = if self.opts.target == TargetArch::X86 { 4 } else { 8 };
                writeln!(
                    self.body_ir,
                    "  {t} = load volatile i64, ptr {p}, align {align}"
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::U64,
                }
            }
            "volatile_write_u8" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::U8);
                writeln!(
                    self.body_ir,
                    "  store volatile i8 {}, ptr {p}, align 1",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "volatile_write_u16" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::U16);
                writeln!(
                    self.body_ir,
                    "  store volatile i16 {}, ptr {p}, align 2",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "volatile_write_u32" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::U32);
                writeln!(
                    self.body_ir,
                    "  store volatile i32 {}, ptr {p}, align 4",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "volatile_write_u64" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::U64);
                let align = if self.opts.target == TargetArch::X86 { 4 } else { 8 };
                writeln!(
                    self.body_ir,
                    "  store volatile i64 {}, ptr {p}, align {align}",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "compiler_fence" => {
                writeln!(self.body_ir, "  fence syncscope(\"singlethread\") seq_cst").unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "memory_fence" => {
                writeln!(self.body_ir, "  fence seq_cst").unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "volatile_zero" if args.len() >= 2 => {
                let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
                let len_v = self.emit_expr(&args[1].value, fctx);
                let sz_cgty = if self.opts.target.is_64bit() {
                    CgTy::U64
                } else {
                    CgTy::U32
                };
                let len_c = self.coerce_val(len_v, &sz_cgty);
                let sz_ll = self.opts.target.size_ty();
                writeln!(
                    self.body_ir,
                    "  call void @llvm.memset.p0.{sz_ll}(ptr {p}, i8 0, {sz_ll} {}, i1 true)",
                    len_c.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "size_of" => {
                let sz = type_args
                    .first()
                    .and_then(|ta| match ta {
                        TypeArg::Type(te) => Some(self.lower_type(te, &fctx.subst)),
                        TypeArg::ConstExpr(_) => None,
                    })
                    .map(|ct| ct.byte_size(self.opts.target, &self.structs, &self.payload_enums))
                    .unwrap_or(0);
                Val {
                    reg: sz.to_string(),
                    ty: CgTy::U64,
                }
            }
            "align_of" => {
                let al = type_args
                    .first()
                    .and_then(|ta| match ta {
                        TypeArg::Type(te) => Some(self.lower_type(te, &fctx.subst)),
                        TypeArg::ConstExpr(_) => None,
                    })
                    .map(|ct| ct.align_of(self.opts.target, &self.structs, &self.payload_enums))
                    .unwrap_or(1);
                Val {
                    reg: al.to_string(),
                    ty: CgTy::U64,
                }
            }
            "addr_of" if !args.is_empty() => {
                let inner = match &args[0].value.kind {
                    ExprKind::Unary {
                        op: UnaryOp::Mut,
                        expr,
                    } => expr.as_ref(),
                    _ => &args[0].value,
                };
                if let Some((ptr, _)) = self.emit_lvalue_ptr(inner, fctx) {
                    Val {
                        reg: ptr,
                        ty: CgTy::RawPtr,
                    }
                } else {
                    let v = self.emit_expr(inner, fctx);
                    let slot = self.store_to_slot(&v);
                    Val {
                        reg: slot.ptr,
                        ty: CgTy::RawPtr,
                    }
                }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            },
        }
    }

    fn emit_atomic_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "fence_acquire" => {
                writeln!(self.body_ir, "  fence acquire").unwrap();
                return Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
            }
            "fence_release" => {
                writeln!(self.body_ir, "  fence release").unwrap();
                return Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
            }
            "fence_seq_cst" => {
                writeln!(self.body_ir, "  fence seq_cst").unwrap();
                return Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                };
            }
            _ => {}
        }

        if args.is_empty() {
            return Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            };
        }

        let p = self.emit_addr_arg_to_ptr(&args[0].value, fctx);
        match method {
            "load_i64" | "load_i64_acquire" | "load_i64_relaxed"
            | "load_u64" | "load_u64_acquire" | "load_u64_relaxed" => {
                let ord = if method.ends_with("_acquire") {
                    "acquire"
                } else if method.ends_with("_relaxed") {
                    "monotonic"
                } else {
                    "seq_cst"
                };
                let ty = if method.contains("_u64") {
                    CgTy::U64
                } else {
                    CgTy::I64
                };
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = load atomic i64, ptr {p} {ord}, align 8"
                )
                .unwrap();
                Val { reg: t, ty }
            }
            "load_i32" | "load_i32_acquire" | "load_i32_relaxed" => {
                let ord = if method.ends_with("_acquire") {
                    "acquire"
                } else if method.ends_with("_relaxed") {
                    "monotonic"
                } else {
                    "seq_cst"
                };
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = load atomic i32, ptr {p} {ord}, align 4"
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I32,
                }
            }
            "store_i64" | "store_i64_release" | "store_i64_relaxed"
            | "store_u64" | "store_u64_release" | "store_u64_relaxed"
                if args.len() >= 2 =>
            {
                let ord = if method.ends_with("_release") {
                    "release"
                } else if method.ends_with("_relaxed") {
                    "monotonic"
                } else {
                    "seq_cst"
                };
                let target_ty = if method.contains("_u64") {
                    CgTy::U64
                } else {
                    CgTy::I64
                };
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &target_ty);
                writeln!(
                    self.body_ir,
                    "  store atomic i64 {}, ptr {p} {ord}, align 8",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "store_i32" | "store_i32_release" | "store_i32_relaxed" if args.len() >= 2 => {
                let ord = if method.ends_with("_release") {
                    "release"
                } else if method.ends_with("_relaxed") {
                    "monotonic"
                } else {
                    "seq_cst"
                };
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::I32);
                writeln!(
                    self.body_ir,
                    "  store atomic i32 {}, ptr {p} {ord}, align 4",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            "fetch_add_i64" | "fetch_sub_i64" | "exchange_i64"
            | "fetch_add_u64" | "fetch_sub_u64" | "exchange_u64"
                if args.len() >= 2 =>
            {
                let op = if method.starts_with("fetch_add") {
                    "add"
                } else if method.starts_with("fetch_sub") {
                    "sub"
                } else {
                    "xchg"
                };
                let ty = if method.ends_with("_u64") {
                    CgTy::U64
                } else {
                    CgTy::I64
                };
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &ty);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = atomicrmw {op} ptr {p}, i64 {} seq_cst, align 8",
                    cv.reg
                )
                .unwrap();
                Val { reg: t, ty }
            }
            "fetch_add_i32" | "fetch_sub_i32" | "exchange_i32" if args.len() >= 2 => {
                let op = if method.starts_with("fetch_add") {
                    "add"
                } else if method.starts_with("fetch_sub") {
                    "sub"
                } else {
                    "xchg"
                };
                let v = self.emit_expr(&args[1].value, fctx);
                let cv = self.coerce_val(v, &CgTy::I32);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = atomicrmw {op} ptr {p}, i32 {} seq_cst, align 4",
                    cv.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I32,
                }
            }
            "cas_i64" | "cas_u64" if args.len() >= 3 => {
                let ty = if method == "cas_u64" {
                    CgTy::U64
                } else {
                    CgTy::I64
                };
                let exp_v = self.emit_expr(&args[1].value, fctx);
                let exp_c = self.coerce_val(exp_v, &ty);
                let des_v = self.emit_expr(&args[2].value, fctx);
                let des_c = self.coerce_val(des_v, &ty);
                let res = self.fresh_tmp();
                let ok = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {res} = cmpxchg ptr {p}, i64 {}, i64 {} seq_cst seq_cst, align 8",
                    exp_c.reg, des_c.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {ok} = extractvalue {{ i64, i1 }} {res}, 1").unwrap();
                Val {
                    reg: ok,
                    ty: CgTy::I1,
                }
            }
            "cas_i32" if args.len() >= 3 => {
                let exp_v = self.emit_expr(&args[1].value, fctx);
                let exp_c = self.coerce_val(exp_v, &CgTy::I32);
                let des_v = self.emit_expr(&args[2].value, fctx);
                let des_c = self.coerce_val(des_v, &CgTy::I32);
                let res = self.fresh_tmp();
                let ok = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {res} = cmpxchg ptr {p}, i32 {}, i32 {} seq_cst seq_cst, align 4",
                    exp_c.reg, des_c.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {ok} = extractvalue {{ i32, i1 }} {res}, 1").unwrap();
                Val {
                    reg: ok,
                    ty: CgTy::I1,
                }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            },
        }
    }

    fn emit_lambda(
        &mut self,
        params: &[String],
        param_types: &[Option<TypeExpr>],
        ret_ty_ast: Option<&TypeExpr>,
        body: &Expr,
        block_body: Option<&[Stmt]>,
        outer_fctx: &FnEmitCtx,
    ) -> Val {
        let (exp_params, exp_ret): (Option<Vec<CgTy>>, Option<CgTy>) =
            match &outer_fctx.expected_ty {
                Some(CgTy::Fn {
                    params: ep,
                    ret: er,
                }) => (Some(ep.clone()), Some(er.as_ref().clone())),
                _ => (None, None),
            };

        let mut param_cgtys = Vec::with_capacity(params.len());
        for i in 0..params.len() {
            let pty = param_types
                .get(i)
                .and_then(|o| o.as_ref())
                .map(|te| self.lower_type(te, &outer_fctx.subst))
                .or_else(|| exp_params.as_ref().and_then(|ep| ep.get(i).cloned()))
                .unwrap_or(CgTy::I64);
            param_cgtys.push(pty);
        }

        let explicit_or_exp_ret: Option<CgTy> = ret_ty_ast
            .map(|te| self.lower_type(te, &outer_fctx.subst))
            .or(exp_ret);

        let lambda_id = self.lambda_counter;
        self.lambda_counter += 1;
        let llvm_name = format!("__dm_lambda_{lambda_id}");

        let saved_body = std::mem::take(&mut self.body_ir);
        let saved_allocas = std::mem::take(&mut self.entry_allocas);
        let saved_tmp = self.tmp_counter;
        let saved_lbl = self.lbl_counter;
        self.tmp_counter = 0;
        self.lbl_counter = 0;

        let initial_ret = explicit_or_exp_ret.clone().unwrap_or(CgTy::I64);
        let mut lctx = FnEmitCtx {
            fn_name: llvm_name.clone(),
            llvm_name: llvm_name.clone(),
            is_tail_recursive: false,
            is_verified: false,
            in_trusted_block: outer_fctx.in_trusted_block,
            immutable_param_bounds: HashMap::new(),
            owner: None,
            ret_ty: initial_ret.clone(),
            ret_binding: "result".to_string(),
            locals: HashMap::new(),
            old_snapshots: HashMap::new(),
            contracts: Vec::new(),
            defers: Vec::new(),
            drop_scopes: vec![Vec::new()],
            task_scopes: Vec::new(),
            loop_stack: Vec::new(),
            yield_stack: Vec::new(),
            inline_ret_stack: Vec::new(),
            narrowed_option_origins: HashMap::new(),
            terminated: false,
            subst: outer_fctx.subst.clone(),
            expected_ty: None,
        };

        for (pname, pty) in params.iter().zip(param_cgtys.iter()) {
            if pty.is_aggregate() {
                lctx.locals.insert(
                    pname.clone(),
                    LocalSlot {
                        ptr: format!("%arg_{pname}"),
                        ty: pty.clone(),
                    },
                );
            } else {
                let slot = self.fresh_tmp();
                let lt = pty.llvm_name(self.opts.target);
                writeln!(self.entry_allocas, "  {slot} = alloca {lt}").unwrap();
                writeln!(self.body_ir, "  store {lt} %arg_{pname}, ptr {slot}").unwrap();
                lctx.locals.insert(
                    pname.clone(),
                    LocalSlot {
                        ptr: slot,
                        ty: pty.clone(),
                    },
                );
            }
        }

        let final_ret_ty: CgTy;
        if let Some(stmts) = block_body {
            let inferred_ret = explicit_or_exp_ret.unwrap_or_else(|| {
                if stmts
                    .last()
                    .is_some_and(|s| matches!(s.kind, StmtKind::Expr(_) | StmtKind::Return { value: Some(_), .. }))
                {
                    CgTy::I64
                } else {
                    CgTy::Void
                }
            });
            lctx.ret_ty = inferred_ret.clone();
            let len = stmts.len();
            for (idx, stmt) in stmts.iter().enumerate() {
                if lctx.terminated {
                    break;
                }
                let is_tail = idx + 1 == len;
                if is_tail && !matches!(lctx.ret_ty, CgTy::Void) {
                    if let StmtKind::Expr(e) = &stmt.kind {
                        lctx.expected_ty = Some(lctx.ret_ty.clone());
                        let v = self.emit_expr(e, &mut lctx);
                        lctx.expected_ty = None;
                        self.mark_expr_escaped(e, &mut lctx);
                        self.emit_return_val(Some(v), &mut lctx);
                        continue;
                    }
                }
                self.emit_stmt(stmt, &mut lctx);
            }
            if !lctx.terminated {
                if matches!(lctx.ret_ty, CgTy::Void) {
                    self.emit_return_val(None, &mut lctx);
                } else {
                    let def = self.zero_val(&lctx.ret_ty);
                    self.emit_return_val(Some(def), &mut lctx);
                }
            }
            final_ret_ty = lctx.ret_ty.clone();
        } else {
            lctx.expected_ty = explicit_or_exp_ret.clone();
            let v = self.emit_expr(body, &mut lctx);
            lctx.expected_ty = None;
            final_ret_ty = explicit_or_exp_ret.unwrap_or_else(|| v.ty.clone());
            lctx.ret_ty = final_ret_ty.clone();
            self.mark_expr_escaped(body, &mut lctx);
            if matches!(final_ret_ty, CgTy::Void) {
                self.emit_return_val(None, &mut lctx);
            } else {
                self.emit_return_val(Some(v), &mut lctx);
            }
        }

        let ret_is_agg = final_ret_ty.is_aggregate();
        let ret_ll = if ret_is_agg || matches!(final_ret_ty, CgTy::Void) {
            "void".to_string()
        } else {
            final_ret_ty.llvm_name(self.opts.target)
        };
        let mut sig_parts = Vec::new();
        if ret_is_agg {
            sig_parts.push("ptr %_ret".to_string());
        }
        for (pname, pty) in params.iter().zip(param_cgtys.iter()) {
            if pty.is_aggregate() {
                sig_parts.push(format!("ptr %arg_{pname}"));
            } else {
                sig_parts.push(format!("{} %arg_{pname}", pty.llvm_name(self.opts.target)));
            }
        }

        let lambda_body = std::mem::replace(&mut self.body_ir, saved_body);
        let lambda_allocas = std::mem::replace(&mut self.entry_allocas, saved_allocas);
        self.tmp_counter = saved_tmp;
        self.lbl_counter = saved_lbl;

        writeln!(
            self.outlined_fns,
            "define internal {ret_ll} @{llvm_name}({}) #0 {{",
            sig_parts.join(", ")
        )
        .unwrap();
        writeln!(self.outlined_fns, "entry:").unwrap();
        self.outlined_fns.push_str(&lambda_allocas);
        self.outlined_fns.push_str(&lambda_body);
        writeln!(self.outlined_fns, "}}\n").unwrap();

        Val {
            reg: format!("@{llvm_name}"),
            ty: CgTy::Fn {
                params: param_cgtys,
                ret: Box::new(final_ret_ty),
            },
        }
    }

    fn emit_indirect_call(
        &mut self,
        fn_val: Val,
        params: &[CgTy],
        ret: &CgTy,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let mut call_parts = Vec::new();
        let ret_slot = if ret.is_aggregate() {
            let s = self.alloc_agg(ret);
            call_parts.push(format!("ptr {}", s.reg));
            Some(s)
        } else {
            None
        };
        for (i, pty) in params.iter().enumerate() {
            let aval = if let Some(a) = args.get(i) {
                let prev = fctx.expected_ty.replace(pty.clone());
                let v = self.emit_expr(&a.value, fctx);
                fctx.expected_ty = prev;
                v
            } else {
                self.zero_val(pty)
            };
            let cv = self.coerce_val(aval, pty);
            if pty.is_aggregate() {
                call_parts.push(format!("ptr {}", cv.reg));
            } else {
                call_parts.push(format!("{} {}", pty.llvm_name(self.opts.target), cv.reg));
            }
        }

        if let Some(rs) = ret_slot {
            writeln!(
                self.body_ir,
                "  call void {}({})",
                fn_val.reg,
                call_parts.join(", ")
            )
            .unwrap();
            rs
        } else if matches!(ret, CgTy::Void) {
            writeln!(
                self.body_ir,
                "  call void {}({})",
                fn_val.reg,
                call_parts.join(", ")
            )
            .unwrap();
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        } else {
            let t = self.fresh_tmp();
            let rll = ret.llvm_name(self.opts.target);
            writeln!(
                self.body_ir,
                "  {t} = call {rll} {}({})",
                fn_val.reg,
                call_parts.join(", ")
            )
            .unwrap();
            Val {
                reg: t,
                ty: ret.clone(),
            }
        }
    }

    fn emit_env_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        match method {
            "args_count" => {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = call i64 @dm_rt_args_count()").unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I64,
                }
            }
            "arg" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let iv = self.coerce_val(v, &CgTy::I64);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_args_get(ptr {}, i64 {})",
                    out.reg, iv.reg
                )
                .unwrap();
                out
            }
            "get" if !args.is_empty() => {
                let nv = self.emit_expr(&args[0].value, fctx);
                let ns = self.string_to_str(&nv);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_env_get(ptr {}, ptr {})",
                    out.reg, ns.reg
                )
                .unwrap();
                out
            }
            "has?" if !args.is_empty() => {
                let nv = self.emit_expr(&args[0].value, fctx);
                let ns = self.string_to_str(&nv);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call i1 @dm_rt_env_has(ptr {})",
                    ns.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I1,
                }
            }
            _ => Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            },
        }
    }

    fn emit_ffi_call(&mut self, method: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        let sz = self.opts.target.size_ty();
        match method {
            "null" => Val {
                reg: "null".to_string(),
                ty: CgTy::RawPtr,
            },
            "null?" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let p = self.coerce_val(v, &CgTy::RawPtr);
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = icmp eq ptr {}, null", p.reg).unwrap();
                Val {
                    reg: t,
                    ty: CgTy::I1,
                }
            }
            "from_cstr" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let p = self.coerce_val(v, &CgTy::RawPtr);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_ffi_from_cstr(ptr {}, ptr {})",
                    out.reg, p.reg
                )
                .unwrap();
                out
            }
            "bytes_from_ptr" if args.len() >= 2 => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let lv = self.emit_expr(&args[1].value, fctx);
                let p = self.coerce_val(pv, &CgTy::RawPtr);
                let n = self.coerce_size(lv);
                let out = self.alloc_agg(&CgTy::DmBytes);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_ffi_bytes_from_ptr(ptr {}, ptr {}, {sz} {})",
                    out.reg, p.reg, n.reg
                )
                .unwrap();
                out
            }
            "string_from_ptr" if args.len() >= 2 => {
                let pv = self.emit_expr(&args[0].value, fctx);
                let lv = self.emit_expr(&args[1].value, fctx);
                let p = self.coerce_val(pv, &CgTy::RawPtr);
                let n = self.coerce_size(lv);
                let out = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_ffi_string_from_ptr(ptr {}, ptr {}, {sz} {})",
                    out.reg, p.reg, n.reg
                )
                .unwrap();
                out
            }
            "cstr_len" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let p = self.coerce_val(v, &CgTy::RawPtr);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call {sz} @dm_rt_ffi_cstr_len(ptr {})",
                    p.reg
                )
                .unwrap();
                self.from_size_val(t)
            }
            "alloc" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let n = self.coerce_size(v);
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {t} = call ptr @dm_rt_ffi_alloc({sz} {})",
                    n.reg
                )
                .unwrap();
                Val {
                    reg: t,
                    ty: CgTy::RawPtr,
                }
            }
            "free" if !args.is_empty() => {
                let v = self.emit_expr(&args[0].value, fctx);
                let p = self.coerce_val(v, &CgTy::RawPtr);
                writeln!(self.body_ir, "  call void @dm_rt_ffi_free(ptr {})", p.reg).unwrap();
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            }
            _ => Val {
                reg: "null".to_string(),
                ty: CgTy::RawPtr,
            },
        }
    }

    fn emit_extern_call(
        &mut self,
        emeta: &ExternFnMeta,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let mut arg_vals: Vec<(Val, bool)> = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let is_mut = emeta
                .params
                .get(i)
                .is_some_and(|(m, _, _)| *m == ParamMode::Mut);
            if is_mut {
                let inner = match &a.value.kind {
                    ExprKind::Unary {
                        op: UnaryOp::Mut,
                        expr,
                    } => expr.as_ref(),
                    _ => &a.value,
                };
                if let Some((ptr, ty)) = self.emit_lvalue_ptr(inner, fctx) {
                    arg_vals.push((Val { reg: ptr, ty }, true));
                    continue;
                }
            }
            let v = self.emit_expr(&a.value, fctx);
            if emeta
                .params
                .get(i)
                .is_some_and(|(m, _, _)| *m == ParamMode::Take)
            {
                self.mark_expr_escaped(&a.value, fctx);
            }
            arg_vals.push((v, false));
        }

        let is_dm_rt = emeta.lib_name == "dm_rt";
        let use_sret = matches!(emeta.ret, CgTy::Struct(_))
            && emeta
                .ret
                .byte_size(self.opts.target, &self.structs, &self.payload_enums)
                > 16;
        let mut call_parts = Vec::new();
        let sret_slot = if use_sret {
            let s = self.alloc_agg(&emeta.ret);
            call_parts.push(format!(
                "ptr sret({}) {}",
                emeta.ret.llvm_name(self.opts.target),
                s.reg
            ));
            Some(s)
        } else {
            None
        };

        let mut eval_param_vals: Vec<(ParamMode, String, Val)> = Vec::new();
        for ((mode, pname, pty), (aval, is_lvalue)) in emeta.params.iter().zip(arg_vals.into_iter()) {
            if *mode == ParamMode::Mut {
                if !is_dm_rt
                    && matches!(aval.ty, CgTy::DmBytes | CgTy::DmStr)
                    && matches!(pty, CgTy::RawPtr | CgTy::DmBytes)
                {
                    let p = self.coerce_val(aval, &CgTy::RawPtr);
                    call_parts.push(format!("ptr {}", p.reg));
                } else if is_dm_rt
                    && matches!(pty, CgTy::RawPtr)
                    && matches!(aval.ty, CgTy::DmBytes | CgTy::DmStr)
                {
                    let p = self.coerce_val(aval, &CgTy::RawPtr);
                    call_parts.push(format!("ptr {}", p.reg));
                } else if is_lvalue || aval.ty.is_aggregate() {
                    call_parts.push(format!("ptr {}", aval.reg));
                } else {
                    let cv = self.coerce_val(aval, pty);
                    let s = self.store_to_slot(&cv);
                    call_parts.push(format!("ptr {}", s.ptr));
                }
            } else if matches!(pty, CgTy::RawPtr)
                || (!is_dm_rt && matches!(pty, CgTy::DmBytes | CgTy::DmStr))
            {
                let cv = self.coerce_val(aval, &CgTy::RawPtr);
                call_parts.push(format!("ptr {}", cv.reg));
                eval_param_vals.push((*mode, pname.clone(), cv));
            } else if pty.is_aggregate() {
                let cv = self.coerce_val(aval, pty);
                call_parts.push(format!("ptr {}", cv.reg));
                eval_param_vals.push((*mode, pname.clone(), cv));
            } else {
                let cv = self.coerce_val(aval, pty);
                call_parts.push(format!("{} {}", pty.llvm_name(self.opts.target), cv.reg));
                eval_param_vals.push((*mode, pname.clone(), cv));
            }
        }

        let ret_val = if let Some(rs) = sret_slot {
            writeln!(
                self.body_ir,
                "  call void @{}({})",
                emeta.c_name,
                call_parts.join(", ")
            )
            .unwrap();
            rs
        } else if matches!(emeta.ret, CgTy::Void) {
            writeln!(
                self.body_ir,
                "  call void @{}({})",
                emeta.c_name,
                call_parts.join(", ")
            )
            .unwrap();
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        } else if matches!(emeta.ret, CgTy::Struct(_)) {
            let tmp = self.fresh_tmp();
            let lt = emeta.ret.llvm_name(self.opts.target);
            writeln!(
                self.body_ir,
                "  {tmp} = call {lt} @{}({})",
                emeta.c_name,
                call_parts.join(", ")
            )
            .unwrap();
            let out = self.alloc_agg(&emeta.ret);
            writeln!(self.body_ir, "  store {lt} {tmp}, ptr {}", out.reg).unwrap();
            out
        } else {
            let t = self.fresh_tmp();
            let rll = if emeta.ret.is_aggregate() {
                "ptr".to_string()
            } else {
                emeta.ret.llvm_name(self.opts.target)
            };
            writeln!(
                self.body_ir,
                "  {t} = call {rll} @{}({})",
                emeta.c_name,
                call_parts.join(", ")
            )
            .unwrap();
            Val {
                reg: t,
                ty: emeta.ret.clone(),
            }
        };

        if let Some(fact) = self
            .analysis
            .extern_ensures
            .get(&(emeta.lib_name.clone(), emeta.method_name.clone()))
            .cloned()
        {
            self.emit_callee_ensures_assumes(&fact, &ret_val, &eval_param_vals);
        }
        ret_val
    }

    fn extract_dotted_mod_name(expr: &Expr) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.clone()),
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => {
                let prefix = Self::extract_dotted_mod_name(base)?;
                Some(format!("{prefix}.{field}"))
            }
            _ => None,
        }
    }

    fn is_local_root(expr: &Expr, fctx: &FnEmitCtx) -> bool {
        match &expr.kind {
            ExprKind::Ident(s) => {
                fctx.locals.contains_key(s) || fctx.narrowed_option_origins.contains_key(s)
            }
            ExprKind::FieldAccess { base, .. } => Self::is_local_root(base, fctx),
            _ => false,
        }
    }

    fn resolve_module_expr(&self, expr: &Expr, fctx: Option<&FnEmitCtx>) -> Option<String> {
        if let Some(ctx) = fctx {
            if Self::is_local_root(expr, ctx) {
                return None;
            }
        }
        let dotted = Self::extract_dotted_mod_name(expr)?;
        if let Some(target) = self.import_aliases.get(&dotted) {
            return Some(target.clone());
        }
        if self.import_aliases.values().any(|m| m == &dotted)
            || self.known_module_names.contains(&dotted)
        {
            return Some(dotted);
        }
        None
    }

    fn is_const_name(&self, name: &str) -> bool {
        self.module_const_decls
            .contains_key(&(self.current_module.clone(), name.to_string()))
            || self.const_decls.contains_key(name)
            || self.consts.contains_key(name)
    }

    fn emit_module_const(
        &mut self,
        target_mod: &str,
        name: &str,
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        let key = (target_mod.to_string(), name.to_string());
        let (cty_ast, cexpr) = self.module_const_decls.get(&key).cloned()?;
        let cty = self.lower_type(&cty_ast, &HashMap::new());
        if cty.is_int() {
            if let Some(&cval) = self.module_consts.get(&key) {
                return Some(Val {
                    reg: cval.to_string(),
                    ty: cty,
                });
            }
        }
        let prev_mod = std::mem::replace(&mut self.current_module, target_mod.to_string());
        let prev_exp = fctx.expected_ty.replace(cty.clone());
        let v = self.emit_expr(&cexpr, fctx);
        fctx.expected_ty = prev_exp;
        self.current_module = prev_mod;
        Some(self.coerce_val(v, &cty))
    }

    fn emit_const_ident_val(&mut self, name: &str, fctx: &mut FnEmitCtx) -> Option<Val> {
        let cur_mod = self.current_module.clone();
        if let Some(v) = self.emit_module_const(&cur_mod, name, fctx) {
            return Some(v);
        }
        if let Some((cty_ast, cexpr)) = self.const_decls.get(name).cloned() {
            let cty = self.lower_type(&cty_ast, &HashMap::new());
            if cty.is_int() {
                if let Some(&cval) = self.consts.get(name) {
                    return Some(Val {
                        reg: cval.to_string(),
                        ty: cty,
                    });
                }
            }
            let prev = fctx.expected_ty.replace(cty.clone());
            let v = self.emit_expr(&cexpr, fctx);
            fctx.expected_ty = prev;
            return Some(self.coerce_val(v, &cty));
        }
        if let Some(&cval) = self.consts.get(name) {
            return Some(Val {
                reg: cval.to_string(),
                ty: CgTy::I64,
            });
        }
        None
    }

    fn pattern_needs_match_check(&self, pat: &Pattern) -> bool {
        match pat {
            Pattern::Wildcard => false,
            Pattern::Ident(name) => self.is_const_name(name),
            _ => true,
        }
    }

    /// Resolves `TypeName` or module-qualified `mod_alias.TypeName` / `std.foo.TypeName` to `TypeName`.
    fn resolve_type_expr_ident(&self, expr: &Expr, fctx: Option<&FnEmitCtx>) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(s) => {
                if fctx.is_some_and(|ctx| {
                    ctx.locals.contains_key(s) || ctx.narrowed_option_origins.contains_key(s)
                }) {
                    None
                } else {
                    Some(s.clone())
                }
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => {
                if self.resolve_module_expr(base, fctx).is_some() {
                    Some(field.clone())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn try_emit_type_constructor(
        &mut self,
        base: &Expr,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        if let Some(name) = self.resolve_type_expr_ident(base, Some(fctx)) {
            if self.structs.contains_key(&name) {
                return Some(self.emit_struct_init(&name, args, fctx));
            }
            if self.generic_structs.contains_key(&name) {
                return Some(self.emit_inferred_generic_struct_init(&name, args, fctx));
            }
            if name == "StringBuf" {
                let out = self.alloc_agg(&CgTy::DmStringBuf);
                if let Some(a0) = args.first() {
                    let cap = self.emit_expr(&a0.value, fctx);
                    let cap_sz = self.coerce_size(cap);
                    let sz = self.opts.target.size_ty();
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_strbuf_with_capacity(ptr {}, {sz} {})",
                        out.reg, cap_sz.reg
                    )
                    .unwrap();
                } else {
                    writeln!(self.body_ir, "  call void @dm_rt_strbuf_new(ptr {})", out.reg)
                        .unwrap();
                }
                return Some(out);
            }
            if name == "FixedArray" {
                let prev_exp = fctx.expected_ty.take();
                let fill_val = args
                    .first()
                    .map(|a| self.emit_expr(&a.value, fctx))
                    .unwrap_or(Val {
                        reg: "0".to_string(),
                        ty: CgTy::U8,
                    });
                fctx.expected_ty = prev_exp;
                let (elem_ty, n) = match &fctx.expected_ty {
                    Some(CgTy::FixedArray(e, n)) => ((**e).clone(), *n),
                    _ => (fill_val.ty.clone(), 256),
                };
                let ty = CgTy::FixedArray(Box::new(elem_ty.clone()), n);
                let is_trivial_zero = args.is_empty()
                    || (!elem_ty.is_aggregate()
                        && matches!(fill_val.reg.as_str(), "0" | "0.0" | "false" | "null"));
                if is_trivial_zero || n == 0 {
                    return Some(self.zero_val(&ty));
                }
                let out = self.alloc_agg(&ty);
                let coerced = self.coerce_val(fill_val, &elem_ty);
                let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
                let idx_slot = self.store_to_slot(&Val {
                    reg: "0".to_string(),
                    ty: CgTy::I64,
                });
                let cond_l = self.fresh_lbl("fa_fill_cond");
                let body_l = self.fresh_lbl("fa_fill_body");
                let end_l = self.fresh_lbl("fa_fill_end");
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{cond_l}:").unwrap();
                let cur = self.load_slot(&idx_slot);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {n}", cur.reg).unwrap();
                writeln!(self.body_ir, "  br i1 {cmp}, label %{body_l}, label %{end_l}").unwrap();
                writeln!(self.body_ir, "{body_l}:").unwrap();
                let eptr = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {eptr} = getelementptr inbounds [{n} x {elem_ll}], ptr {}, i64 0, i64 {}",
                    out.reg, cur.reg
                )
                .unwrap();
                if elem_ty.is_aggregate() {
                    let esz = elem_ty
                        .byte_size(self.opts.target, &self.structs, &self.payload_enums)
                        .max(1);
                    let sz_ty = self.opts.target.size_ty();
                    writeln!(
                        self.body_ir,
                        "  call void @llvm.memcpy.p0.p0.{sz_ty}(ptr {eptr}, ptr {}, {sz_ty} {esz}, i1 false)",
                        coerced.reg
                    )
                    .unwrap();
                } else if !matches!(elem_ty, CgTy::Void) {
                    writeln!(self.body_ir, "  store {elem_ll} {}, ptr {eptr}", coerced.reg).unwrap();
                }
                let next_i = self.fresh_tmp();
                writeln!(self.body_ir, "  {next_i} = add i64 {}, 1", cur.reg).unwrap();
                writeln!(self.body_ir, "  store i64 {next_i}, ptr {}", idx_slot.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
                writeln!(self.body_ir, "{end_l}:").unwrap();
                return Some(out);
            }
            return None;
        }
        match &base.kind {
            ExprKind::Call {
                callee, type_args, ..
            } => {
                if let Some(name) = self.resolve_type_expr_ident(callee, Some(fctx)) {
                    if name == "Array" {
                        let elem_ty = type_args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, &fctx.subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        let arr_ty = CgTy::DmArray(Box::new(elem_ty.clone()));
                        let out = self.alloc_agg(&arr_ty);
                        let esz = elem_ty
                            .byte_size(self.opts.target, &self.structs, &self.payload_enums)
                            .max(1);
                        let sz = self.opts.target.size_ty();
                        if let Some(a0) = args.first() {
                            let cap = self.emit_expr(&a0.value, fctx);
                            let c = self.coerce_size(cap);
                            writeln!(
                                self.body_ir,
                                "  call void @dm_rt_array_with_capacity(ptr {}, {sz} {esz}, {sz} {})",
                                out.reg, c.reg
                            )
                            .unwrap();
                        } else {
                            writeln!(
                                self.body_ir,
                                "  call void @dm_rt_array_new(ptr {}, {sz} {esz})",
                                out.reg
                            )
                            .unwrap();
                        }
                        return Some(out);
                    }
                    if name == "Pool" {
                        let elem_ty = type_args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, &fctx.subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        let pool_ty = CgTy::DmPool(Box::new(elem_ty.clone()));
                        let out = self.alloc_agg(&pool_ty);
                        let esz = elem_ty
                            .byte_size(self.opts.target, &self.structs, &self.payload_enums)
                            .max(1);
                        let sz = self.opts.target.size_ty();
                        writeln!(
                            self.body_ir,
                            "  call void @dm_rt_pool_new(ptr {}, {sz} {esz})",
                            out.reg
                        )
                        .unwrap();
                        return Some(out);
                    }
                    if self.generic_structs.contains_key(&name) {
                        let mangled =
                            self.instantiate_struct_from_type_args(&name, type_args, &fctx.subst);
                        return Some(self.emit_struct_init(&mangled, args, fctx));
                    }
                    if name == "Handle" {
                        let elem_ty = type_args
                            .first()
                            .and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, &fctx.subst)),
                                _ => None,
                            })
                            .unwrap_or(CgTy::I64);
                        let h_ty = CgTy::DmHandle(Box::new(elem_ty));
                        return Some(self.zero_val(&h_ty));
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn emit_inferred_generic_struct_init(
        &mut self,
        base_name: &str,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let st_decl = self.generic_structs[base_name].clone();
        let eval_args: Vec<(Option<String>, Val)> = args
            .iter()
            .map(|a| {
                let v = self.emit_expr(&a.value, fctx);
                (a.name.clone(), v)
            })
            .collect();
        let mut generic_names = HashSet::new();
        for gp in &st_decl.generics {
            if let GenericParam::Type { name, .. } = gp {
                generic_names.insert(name.clone());
            }
        }
        let mut subst = HashMap::new();
        for (pos, (aname, val)) in eval_args.iter().enumerate() {
            let field = if let Some(n) = aname {
                st_decl.fields.iter().find(|f| &f.name == n)
            } else {
                st_decl.fields.get(pos)
            };
            if let Some(f) = field {
                self.unify_type_expr(&f.ty, &val.ty, &generic_names, &mut subst);
            }
        }
        let concrete: Vec<CgTy> = st_decl
            .generics
            .iter()
            .filter_map(|gp| match gp {
                GenericParam::Type { name, .. } => {
                    Some(subst.get(name).cloned().unwrap_or(CgTy::I64))
                }
                _ => None,
            })
            .collect();
        let mangled = self.instantiate_struct(base_name, &concrete);
        let layout = self.structs[&mangled].clone();
        let sty = CgTy::Struct(mangled.clone());
        let out = self.zero_val(&sty);
        for (pos, (aname, val)) in eval_args.into_iter().enumerate() {
            let fidx = if let Some(ref n) = aname {
                layout.fields.iter().position(|(fnm, _)| fnm == n)
            } else {
                Some(pos)
            };
            if let Some(idx) = fidx {
                if let Some((_, fty)) = layout.fields.get(idx) {
                    if self.is_droppable(fty) {
                        if let Some(arg) = args.get(pos) {
                            self.mark_expr_escaped(&arg.value, fctx);
                        }
                    }
                    let c = self.coerce_val(val, fty);
                    let gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %struct.{mangled}, ptr {}, i32 0, i32 {idx}",
                        out.reg
                    )
                    .unwrap();
                    self.store_into_ptr(&gep, &c);
                }
            }
        }
        out
    }

    fn emit_struct_init(&mut self, name: &str, args: &[Arg], fctx: &mut FnEmitCtx) -> Val {
        let layout = self.structs[name].clone();
        let sty = CgTy::Struct(name.to_string());
        let out = self.zero_val(&sty);

        for (pos, arg) in args.iter().enumerate() {
            let fidx = if let Some(ref aname) = arg.name {
                layout.fields.iter().position(|(n, _)| n == aname)
            } else {
                Some(pos)
            };
            let target_fty = fidx.and_then(|idx| layout.fields.get(idx).map(|(_, t)| t.clone()));
            let prev_exp = fctx.expected_ty.take();
            fctx.expected_ty = target_fty;
            let val = self.emit_expr(&arg.value, fctx);
            fctx.expected_ty = prev_exp;
            if let Some(idx) = fidx {
                if let Some((_, fty)) = layout.fields.get(idx) {
                    if self.is_droppable(fty) {
                        self.mark_expr_escaped(&arg.value, fctx);
                    }
                    let c = self.coerce_val(val, fty);
                    let gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %struct.{name}, ptr {}, i32 0, i32 {idx}",
                        out.reg
                    )
                    .unwrap();
                    self.store_into_ptr(&gep, &c);
                }
            }
        }
        out
    }

    fn emit_field_or_method(
        &mut self,
        bval: Val,
        field: &str,
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        // 1. Ruby `n.times do |i| ... end`
        if field == "times" && bval.ty.is_int() {
            if let Some(blk) = block {
                return self.emit_times_loop(bval, blk, fctx);
            }
        }

        // 2. Integer numeric conversions `.to_i8`, `.to_i16`, `.to_i32`, `.to_i64`, `.to_u8`, `.to_u16`, `.to_u32`, `.to_u64`, `.to_f32`, `.to_f64`, `.abs`
        if bval.ty.is_int() {
            match field {
                "to_i8" => return self.coerce_val(bval, &CgTy::I8),
                "to_i16" => return self.coerce_val(bval, &CgTy::I16),
                "to_i32" => return self.coerce_val(bval, &CgTy::I32),
                "to_i64" | "to_int" => return self.coerce_val(bval, &CgTy::I64),
                "to_u8" => return self.coerce_val(bval, &CgTy::U8),
                "to_u16" => return self.coerce_val(bval, &CgTy::U16),
                "to_u32" => return self.coerce_val(bval, &CgTy::U32),
                "to_u64" | "to_size" => return self.coerce_val(bval, &CgTy::U64),
                "to_f32" => return self.coerce_val(bval, &CgTy::F32),
                "to_f64" => return self.coerce_val(bval, &CgTy::F64),
                "abs" => {
                    if bval.ty.is_unsigned() {
                        return bval;
                    }
                    let target_ty = match bval.ty {
                        CgTy::I8 | CgTy::I16 | CgTy::I32 | CgTy::I64 => bval.ty.clone(),
                        _ => CgTy::I64,
                    };
                    let iv = self.coerce_val(bval, &target_ty);
                    let lt = target_ty.llvm_name(self.opts.target);
                    let is_neg = self.fresh_tmp();
                    let neg = self.fresh_tmp();
                    let res = self.fresh_tmp();
                    writeln!(self.body_ir, "  {is_neg} = icmp slt {lt} {}, 0", iv.reg).unwrap();
                    writeln!(self.body_ir, "  {neg} = sub {lt} 0, {}", iv.reg).unwrap();
                    writeln!(
                        self.body_ir,
                        "  {res} = select i1 {is_neg}, {lt} {neg}, {lt} {}",
                        iv.reg
                    )
                    .unwrap();
                    return Val {
                        reg: res,
                        ty: target_ty,
                    };
                }
                _ => {}
            }
        }

        // 2b. Float64/Float32 methods (`.abs`, `.floor`, `.ceil`, `.round`, `.sqrt`, `.to_i64`, etc.)
        if bval.ty.is_float() {
            let fv = self.coerce_val(bval.clone(), &CgTy::F64);
            match field {
                "sqrt" => {
                    let t = self.fresh_tmp();
                    let fmf = self.fmf();
                    writeln!(
                        self.body_ir,
                        "  {t} = call {fmf}double @llvm.sqrt.f64(double {})",
                        fv.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::F64,
                    };
                }
                "abs" => {
                    let t = self.fresh_tmp();
                    let fmf = self.fmf();
                    writeln!(
                        self.body_ir,
                        "  {t} = call {fmf}double @llvm.fabs.f64(double {})",
                        fv.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::F64,
                    };
                }
                "floor" | "ceil" | "round" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call double @llvm.{field}.f64(double {})",
                        fv.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::F64,
                    };
                }
                "cbrt" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call double @dm_f64_cbrt(double {})",
                        fv.reg
                    )
                    .unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::F64,
                    };
                }
                "nan?" | "is_nan?" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = fcmp uno double {}, {}",
                        fv.reg, fv.reg
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::I1,
                    };
                }
                "finite?" | "is_finite?" => {
                    let a = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {a} = call double @llvm.fabs.f64(double {})",
                        fv.reg
                    )
                    .unwrap();
                    writeln!(
                        self.body_ir,
                        "  {t} = fcmp olt double {a}, 0x7FF0000000000000"
                    )
                    .unwrap();
                    self.stats.intrinsics_lowered += 1;
                    return Val {
                        reg: t,
                        ty: CgTy::I1,
                    };
                }
                "to_i8" => return self.coerce_val(fv, &CgTy::I8),
                "to_i16" => return self.coerce_val(fv, &CgTy::I16),
                "to_i32" => return self.coerce_val(fv, &CgTy::I32),
                "to_i64" | "to_int" => return self.coerce_val(fv, &CgTy::I64),
                "to_u8" => return self.coerce_val(fv, &CgTy::U8),
                "to_u16" => return self.coerce_val(fv, &CgTy::U16),
                "to_u32" => return self.coerce_val(fv, &CgTy::U32),
                "to_u64" | "to_size" => return self.coerce_val(fv, &CgTy::U64),
                "to_f32" => return self.coerce_val(fv, &CgTy::F32),
                "to_f64" => return fv,
                _ => {}
            }
        }

        // 2c. RawPtr methods (`.null?`)
        if matches!(bval.ty, CgTy::RawPtr) {
            if matches!(field, "null?" | "is_null?") {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = icmp eq ptr {}, null", bval.reg).unwrap();
                return Val {
                    reg: t,
                    ty: CgTy::I1,
                };
            }
        }

        // 3. String / Str / Bytes methods (Ruby-style!)
        if matches!(bval.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes) {
            let sv = self.string_to_str(&bval);
            let sz = self.opts.target.size_ty();
            match field {
                "size" | "len" | "byte_len" => {
                    let gep = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 1",
                        sv.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {t} = load {sz}, ptr {gep}").unwrap();
                    return self.from_size_val(t);
                }
                "empty?" => {
                    let gep = self.fresh_tmp();
                    let l = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 1",
                        sv.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {l} = load {sz}, ptr {gep}").unwrap();
                    writeln!(self.body_ir, "  {t} = icmp eq {sz} {l}, 0").unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "blank?" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_str_is_blank(ptr {})",
                        sv.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "as_str" => return sv,
                "bytes" | "as_bytes" => {
                    return Val {
                        reg: sv.reg,
                        ty: CgTy::DmBytes,
                    };
                }
                "to_array" => {
                    let out = self.alloc_agg(&CgTy::DmArray(Box::new(CgTy::U8)));
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_bytes_to_array(ptr {}, ptr {})",
                        out.reg, sv.reg
                    )
                    .unwrap();
                    return out;
                }
                "as_cstr" => {
                    let t = self.fresh_tmp();
                    if matches!(bval.ty, CgTy::DmString) {
                        writeln!(
                            self.body_ir,
                            "  {t} = call ptr @dm_string_as_cstr(ptr {})",
                            bval.reg
                        )
                        .unwrap();
                    } else {
                        let backing = self.alloc_agg(&CgTy::DmString);
                        writeln!(
                            self.body_ir,
                            "  {t} = call ptr @dm_rt_str_to_cstr(ptr {}, ptr {})",
                            backing.reg, sv.reg
                        )
                        .unwrap();
                        let tmp_name = format!("__cstr_backing_{}", self.tmp_counter);
                        self.register_owned_local(
                            &tmp_name,
                            &LocalSlot {
                                ptr: backing.reg.clone(),
                                ty: CgTy::DmString,
                            },
                            fctx,
                        );
                    }
                    return Val {
                        reg: t,
                        ty: CgTy::RawPtr,
                    };
                }
                "as_ptr" => {
                    let t = self.fresh_tmp();
                    if matches!(bval.ty, CgTy::DmString) {
                        writeln!(
                            self.body_ir,
                            "  {t} = call ptr @dm_string_as_cstr(ptr {})",
                            bval.reg
                        )
                        .unwrap();
                    } else {
                        let gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 0",
                            sv.reg
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  {t} = load ptr, ptr {gep}").unwrap();
                    }
                    return Val {
                        reg: t,
                        ty: CgTy::RawPtr,
                    };
                }
                "trim" => {
                    let out = self.alloc_agg(&CgTy::DmStr);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_trim(ptr {}, ptr {})",
                        out.reg, sv.reg
                    )
                    .unwrap();
                    return out;
                }
                "upcase" => {
                    let out = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_upcase(ptr {}, ptr {})",
                        out.reg, sv.reg
                    )
                    .unwrap();
                    return out;
                }
                "downcase" => {
                    let out = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_downcase(ptr {}, ptr {})",
                        out.reg, sv.reg
                    )
                    .unwrap();
                    return out;
                }
                "to_string" | "clone" => {
                    let out = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_to_string(ptr {}, ptr {})",
                        out.reg, sv.reg
                    )
                    .unwrap();
                    return out;
                }
                "to_i64" | "to_int" | "parse_i64" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i64 @dm_rt_str_parse_i64(ptr {})",
                        sv.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I64 };
                }
                "to_f64" | "parse_f64" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call double @dm_rt_str_parse_f64(ptr {})",
                        sv.reg
                    )
                    .unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::F64,
                    };
                }
                "casecmp?" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_str_eq_ci(ptr {}, ptr {})",
                        sv.reg, as_.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "starts_with?" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_str_starts_with(ptr {}, ptr {})",
                        sv.reg, as_.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "ends_with?" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_str_ends_with(ptr {}, ptr {})",
                        sv.reg, as_.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "contains?" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_str_contains(ptr {}, ptr {})",
                        sv.reg, as_.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "index_of" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    if matches!(av.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes) {
                        let as_ = self.string_to_str(&av);
                        let t = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {t} = call i64 @dm_rt_str_index_of_str(ptr {}, ptr {})",
                            sv.reg, as_.reg
                        )
                        .unwrap();
                        return Val { reg: t, ty: CgTy::I64 };
                    }
                    let ch = self.coerce_val(av, &CgTy::I32);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i64 @dm_rt_str_index_of_char(ptr {}, i32 {})",
                        sv.reg, ch.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I64 };
                }
                "index_of_str" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i64 @dm_rt_str_index_of_str(ptr {}, ptr {})",
                        sv.reg, as_.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I64 };
                }
                "rindex_of" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    if matches!(av.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes) {
                        let as_ = self.string_to_str(&av);
                        let t = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {t} = call i64 @dm_rt_str_rindex_of_str(ptr {}, ptr {})",
                            sv.reg, as_.reg
                        )
                        .unwrap();
                        return Val { reg: t, ty: CgTy::I64 };
                    }
                    let ch = self.coerce_val(av, &CgTy::I32);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i64 @dm_rt_str_rindex_of_char(ptr {}, i32 {})",
                        sv.reg, ch.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I64 };
                }
                "strip_prefix" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let out = self.alloc_agg(&CgTy::DmStr);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_strip_prefix(ptr {}, ptr {}, ptr {})",
                        out.reg, sv.reg, as_.reg
                    )
                    .unwrap();
                    return out;
                }
                "strip_suffix" if !args.is_empty() => {
                    let av = self.emit_expr(&args[0].value, fctx);
                    let as_ = self.string_to_str(&av);
                    let out = self.alloc_agg(&CgTy::DmStr);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_strip_suffix(ptr {}, ptr {}, ptr {})",
                        out.reg, sv.reg, as_.reg
                    )
                    .unwrap();
                    return out;
                }
                "slice" if args.len() >= 2 => {
                    let s0 = self.emit_expr(&args[0].value, fctx);
                    let s1 = self.emit_expr(&args[1].value, fctx);
                    let a = self.coerce_size(s0);
                    let b = self.coerce_size(s1);
                    let out = self.alloc_agg(&CgTy::DmStr);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_slice(ptr {}, ptr {}, {sz} {}, {sz} {})",
                        out.reg, sv.reg, a.reg, b.reg
                    )
                    .unwrap();
                    return out;
                }
                "take_chars" | "take_graphemes" if !args.is_empty() => {
                    let n = self.emit_expr(&args[0].value, fctx);
                    let ns = self.coerce_size(n);
                    let out = self.alloc_agg(&CgTy::DmStr);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_str_take_chars(ptr {}, ptr {}, {sz} {})",
                        out.reg, sv.reg, ns.reg
                    )
                    .unwrap();
                    return out;
                }
                "byte_at" if !args.is_empty() => {
                    let i = self.emit_expr(&args[0].value, fctx);
                    let is = self.coerce_size(i);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i8 @dm_rt_str_byte_at(ptr {}, {sz} {})",
                        sv.reg, is.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::U8 };
                }
                _ => {}
            }
        }

        // 4. StringBuf methods
        if matches!(bval.ty, CgTy::DmStringBuf) {
            match field {
                "push!" if !args.is_empty() => {
                    let v = self.emit_expr(&args[0].value, fctx);
                    self.emit_strbuf_push_val(&bval.reg, v);
                    return Val { reg: "0".to_string(), ty: CgTy::Void };
                }
                "push_byte!" if !args.is_empty() => {
                    let v = self.emit_expr(&args[0].value, fctx);
                    let b = self.coerce_val(v, &CgTy::U8);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_strbuf_push_byte(ptr {}, i8 {})",
                        bval.reg, b.reg
                    )
                    .unwrap();
                    return Val { reg: "0".to_string(), ty: CgTy::Void };
                }
                "freeze" => {
                    let out = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_strbuf_freeze(ptr {}, ptr {})",
                        out.reg, bval.reg
                    )
                    .unwrap();
                    return out;
                }
                "as_str" => {
                    let out = self.alloc_agg(&CgTy::DmStr);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_strbuf_as_str(ptr {}, ptr {})",
                        out.reg, bval.reg
                    )
                    .unwrap();
                    return out;
                }
                "clear!" => {
                    writeln!(self.body_ir, "  call void @dm_strbuf_clear(ptr {})", bval.reg)
                        .unwrap();
                    return Val { reg: "0".to_string(), ty: CgTy::Void };
                }
                "size" | "len" => {
                    let sz = self.opts.target.size_ty();
                    let gep = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmStringBuf, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {t} = load {sz}, ptr {gep}").unwrap();
                    return self.from_size_val(t);
                }
                "empty?" => {
                    let sz = self.opts.target.size_ty();
                    let gep = self.fresh_tmp();
                    let l = self.fresh_tmp();
                    let b = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmStringBuf, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {l} = load {sz}, ptr {gep}").unwrap();
                    writeln!(self.body_ir, "  {b} = icmp eq {sz} {l}, 0").unwrap();
                    return Val { reg: b, ty: CgTy::I1 };
                }
                _ => {}
            }
        }

        // 5. Array[T] methods & Ruby-style inlined blocks!
        if let CgTy::DmArray(elem_ty) = bval.ty.clone() {
            let sz = self.opts.target.size_ty();
            match field {
                "size" | "len" => {
                    let gep = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {t} = load {sz}, ptr {gep}").unwrap();
                    return self.from_size_val(t);
                }
                "empty?" => {
                    let gep = self.fresh_tmp();
                    let l = self.fresh_tmp();
                    let b = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {l} = load {sz}, ptr {gep}").unwrap();
                    writeln!(self.body_ir, "  {b} = icmp eq {sz} {l}, 0").unwrap();
                    return Val { reg: b, ty: CgTy::I1 };
                }
                "push!" if !args.is_empty() => {
                    let v = self.emit_expr(&args[0].value, fctx);
                    if self.is_droppable(&elem_ty) {
                        self.mark_expr_escaped(&args[0].value, fctx);
                    }
                    let cv = self.coerce_val(v, &elem_ty);
                    let s = self.store_to_slot(&cv);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_array_push(ptr {}, ptr {})",
                        bval.reg, s.ptr
                    )
                    .unwrap();
                    return Val { reg: "0".to_string(), ty: CgTy::Void };
                }
                "as_mut_ptr" | "as_ptr" => {
                    let gep = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 0",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {t} = load ptr, ptr {gep}").unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::RawPtr,
                    };
                }
                "as_bytes" => {
                    let out = self.alloc_agg(&CgTy::DmBytes);
                    let d_gep = self.fresh_tmp();
                    let d_ptr = self.fresh_tmp();
                    let l_gep = self.fresh_tmp();
                    let l_val = self.fresh_tmp();
                    let out_p = self.fresh_tmp();
                    let out_l = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {d_gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 0",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {d_ptr} = load ptr, ptr {d_gep}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {l_gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {l_val} = load {sz}, ptr {l_gep}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {out_p} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 0",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store ptr {d_ptr}, ptr {out_p}").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {out_l} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 1",
                        out.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  store {sz} {l_val}, ptr {out_l}").unwrap();
                    return out;
                }
                "resize!" if !args.is_empty() => {
                    let n = self.emit_expr(&args[0].value, fctx);
                    let ns = self.coerce_size(n);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_array_resize_u8(ptr {}, {sz} {})",
                        bval.reg, ns.reg
                    )
                    .unwrap();
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                "pop!" => {
                    let out = self.alloc_agg(&elem_ty);
                    writeln!(
                        self.body_ir,
                        "  %_pop_ok_{} = call i1 @dm_array_pop(ptr {}, ptr {})",
                        self.tmp_counter, bval.reg, out.reg
                    )
                    .unwrap();
                    self.tmp_counter += 1;
                    return self.load_slot(&LocalSlot {
                        ptr: out.reg,
                        ty: *elem_ty,
                    });
                }
                "reverse!" => {
                    writeln!(self.body_ir, "  call void @dm_array_reverse(ptr {})", bval.reg)
                        .unwrap();
                    return Val { reg: "0".to_string(), ty: CgTy::Void };
                }
                "clear!" => {
                    writeln!(self.body_ir, "  call void @dm_array_clear(ptr {})", bval.reg)
                        .unwrap();
                    return Val { reg: "0".to_string(), ty: CgTy::Void };
                }
                "first" => {
                    let ptr = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {ptr} = call ptr @dm_array_get_ptr(ptr {}, {sz} 0)",
                        bval.reg
                    )
                    .unwrap();
                    return self.load_slot(&LocalSlot {
                        ptr,
                        ty: *elem_ty,
                    });
                }
                "last" => {
                    let len_gep = self.fresh_tmp();
                    let len = self.fresh_tmp();
                    let idx = self.fresh_tmp();
                    let ptr = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {len_gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                        bval.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {len} = load {sz}, ptr {len_gep}").unwrap();
                    writeln!(self.body_ir, "  {idx} = sub {sz} {len}, 1").unwrap();
                    writeln!(
                        self.body_ir,
                        "  {ptr} = call ptr @dm_array_get_ptr(ptr {}, {sz} {idx})",
                        bval.reg
                    )
                    .unwrap();
                    return self.load_slot(&LocalSlot {
                        ptr,
                        ty: *elem_ty,
                    });
                }
                "sum" => {
                    return self.emit_array_sum(&bval.reg, &elem_ty);
                }
                "each" | "each_with_index" | "each_mut" => {
                    if let Some(blk) = block {
                        return self.emit_array_each(&bval.reg, &elem_ty, field, blk, fctx);
                    }
                }
                "map" => {
                    if let Some(blk) = block {
                        return self.emit_array_map(&bval.reg, &elem_ty, blk, fctx);
                    }
                }
                "flat_map" => {
                    if let Some(blk) = block {
                        return self.emit_array_flat_map(&bval.reg, &elem_ty, blk, fctx);
                    }
                }
                "select" => {
                    if let Some(blk) = block {
                        return self.emit_array_filter(&bval.reg, &elem_ty, true, blk, fctx);
                    }
                }
                "reject" => {
                    if let Some(blk) = block {
                        return self.emit_array_filter(&bval.reg, &elem_ty, false, blk, fctx);
                    }
                }
                "count" => {
                    if let Some(blk) = block {
                        return self.emit_array_pred(&bval.reg, &elem_ty, "count", blk, fctx);
                    } else {
                        let len_gep = self.fresh_tmp();
                        let len = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {len_gep} = getelementptr inbounds %DmArray, ptr {}, i32 0, i32 1",
                            bval.reg
                        )
                        .unwrap();
                        writeln!(self.body_ir, "  {len} = load {sz}, ptr {len_gep}").unwrap();
                        let u64v = self.from_size_val(len);
                        return self.coerce_val(u64v, &CgTy::I64);
                    }
                }
                "any?" | "all?" | "none?" => {
                    if let Some(blk) = block {
                        return self.emit_array_pred(&bval.reg, &elem_ty, field, blk, fctx);
                    }
                }
                "find" => {
                    if let Some(blk) = block {
                        return self.emit_array_find(&bval.reg, &elem_ty, blk, fctx);
                    }
                }
                "reduce" | "inject" => {
                    if let Some(blk) = block {
                        return self.emit_array_reduce(&bval.reg, &elem_ty, args, blk, fctx);
                    }
                }
                "take" if !args.is_empty() => {
                    let n = self.emit_expr(&args[0].value, fctx);
                    return self.emit_array_take_drop(&bval.reg, &elem_ty, n, true);
                }
                "drop" if !args.is_empty() => {
                    let n = self.emit_expr(&args[0].value, fctx);
                    return self.emit_array_take_drop(&bval.reg, &elem_ty, n, false);
                }
                "to_a" => {
                    return self.emit_array_take_drop(
                        &bval.reg,
                        &elem_ty,
                        Val {
                            reg: "0".to_string(),
                            ty: CgTy::I64,
                        },
                        false,
                    );
                }
                "contains?" if !args.is_empty() => {
                    let needle = self.emit_expr(&args[0].value, fctx);
                    return self.emit_array_contains(&bval.reg, &elem_ty, needle, fctx);
                }
                _ => {}
            }
        }

        // 5b. FixedArray[T, N] methods (`as_mut_ptr`, `as_ptr`, `size`, `len`)
        if let CgTy::FixedArray(_, n) = bval.ty.clone() {
            match field {
                "as_mut_ptr" | "as_ptr" => {
                    return Val {
                        reg: bval.reg,
                        ty: CgTy::RawPtr,
                    };
                }
                "size" | "len" => {
                    return Val {
                        reg: n.to_string(),
                        ty: CgTy::U64,
                    };
                }
                _ => {}
            }
        }

        // 6. Pool[T] methods
        if let CgTy::DmPool(elem_ty) = bval.ty.clone() {
            let sz = self.opts.target.size_ty();
            match field {
                "size" | "len" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call {sz} @dm_pool_len(ptr {})",
                        bval.reg
                    )
                    .unwrap();
                    return self.from_size_val(t);
                }
                "insert!" if !args.is_empty() => {
                    let v = self.emit_expr(&args[0].value, fctx);
                    if self.is_droppable(&elem_ty) {
                        self.mark_expr_escaped(&args[0].value, fctx);
                    }
                    let cv = self.coerce_val(v, &elem_ty);
                    let s = self.store_to_slot(&cv);
                    let h = self.alloc_agg(&CgTy::DmHandle(elem_ty));
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_pool_insert(ptr {}, ptr {}, ptr {})",
                        h.reg, bval.reg, s.ptr
                    )
                    .unwrap();
                    return h;
                }
                "contains?" if !args.is_empty() => {
                    let h = self.emit_expr(&args[0].value, fctx);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_pool_contains(ptr {}, ptr {})",
                        bval.reg, h.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "remove!" if !args.is_empty() => {
                    let h = self.emit_expr(&args[0].value, fctx);
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call i1 @dm_rt_pool_remove(ptr {}, ptr {})",
                        bval.reg, h.reg
                    )
                    .unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                _ => {}
            }
        }

        // 7. Handle[T] fields `.idx` / `.gen`
        if matches!(bval.ty, CgTy::DmHandle(_)) {
            if field == "idx" || field == "gen" {
                let idx = if field == "idx" { 0 } else { 1 };
                let gep = self.fresh_tmp();
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {gep} = getelementptr inbounds %DmHandle, ptr {}, i32 0, i32 {idx}",
                    bval.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {t} = load i32, ptr {gep}").unwrap();
                return Val { reg: t, ty: CgTy::U32 };
            }
        }

        // 8. Region methods (`arena.alloc_string(s)`, `arena.used`)
        if matches!(bval.ty, CgTy::DmRegion) {
            let sz = self.opts.target.size_ty();
            match field {
                "alloc_string" if !args.is_empty() => {
                    let sv_raw = self.emit_expr(&args[0].value, fctx);
                    let sv = self.string_to_str(&sv_raw);
                    let out = self.alloc_agg(&CgTy::DmString);
                    writeln!(
                        self.body_ir,
                        "  call void @dm_rt_region_alloc_string(ptr {}, ptr {}, ptr {})",
                        out.reg, bval.reg, sv.reg
                    )
                    .unwrap();
                    return out;
                }
                "used" => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call {sz} @dm_region_used(ptr {})",
                        bval.reg
                    )
                    .unwrap();
                    return self.from_size_val(t);
                }
                _ => {}
            }
        }

        // 8b. Option[T] methods: .some?, .none?, .unwrap, .unwrap_or
        if let CgTy::Option(inner) = bval.ty.clone() {
            let opt_ll = bval.ty.llvm_name(self.opts.target);
            match field {
                "some?" | "is_some?" => {
                    let tag = self.load_tag_i8(&opt_ll, &bval.reg);
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = icmp ne i8 {tag}, 0").unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "none?" | "is_none?" => {
                    let tag = self.load_tag_i8(&opt_ll, &bval.reg);
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = icmp eq i8 {tag}, 0").unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "unwrap" => {
                    let tag = self.load_tag_i8(&opt_ll, &bval.reg);
                    let is_some = self.fresh_tmp();
                    writeln!(self.body_ir, "  {is_some} = icmp ne i8 {tag}, 0").unwrap();
                    let fname = fctx.fn_name.clone();
                    self.emit_contract_assert(
                        "unwrap",
                        &fname,
                        &Val {
                            reg: is_some,
                            ty: CgTy::I1,
                        },
                    );
                    return self.load_agg_field(&opt_ll, &bval.reg, 1, &inner);
                }
                "unwrap_or" if !args.is_empty() => {
                    return self.emit_option_or_result_unwrap_or(bval, &inner, &args[0].value, fctx);
                }
                _ => {}
            }
        }

        // 8c. Result[T, E] methods: .ok?, .err?, .unwrap, .unwrap_or, .unwrap_err
        if let CgTy::Result(ok, err) = bval.ty.clone() {
            let res_ll = bval.ty.llvm_name(self.opts.target);
            match field {
                "ok?" | "is_ok?" => {
                    let tag = self.load_tag_i8(&res_ll, &bval.reg);
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = icmp ne i8 {tag}, 0").unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "err?" | "is_err?" => {
                    let tag = self.load_tag_i8(&res_ll, &bval.reg);
                    let t = self.fresh_tmp();
                    writeln!(self.body_ir, "  {t} = icmp eq i8 {tag}, 0").unwrap();
                    return Val { reg: t, ty: CgTy::I1 };
                }
                "unwrap" => {
                    let tag = self.load_tag_i8(&res_ll, &bval.reg);
                    let is_ok = self.fresh_tmp();
                    writeln!(self.body_ir, "  {is_ok} = icmp ne i8 {tag}, 0").unwrap();
                    let fname = fctx.fn_name.clone();
                    self.emit_contract_assert(
                        "unwrap",
                        &fname,
                        &Val {
                            reg: is_ok,
                            ty: CgTy::I1,
                        },
                    );
                    return self.load_agg_field(&res_ll, &bval.reg, 1, &ok);
                }
                "unwrap_err" => {
                    let tag = self.load_tag_i8(&res_ll, &bval.reg);
                    let is_err = self.fresh_tmp();
                    writeln!(self.body_ir, "  {is_err} = icmp eq i8 {tag}, 0").unwrap();
                    let fname = fctx.fn_name.clone();
                    self.emit_contract_assert(
                        "unwrap_err",
                        &fname,
                        &Val {
                            reg: is_err,
                            ty: CgTy::I1,
                        },
                    );
                    return self.load_agg_field(&res_ll, &bval.reg, 2, &err);
                }
                "unwrap_or" if !args.is_empty() => {
                    return self.emit_option_or_result_unwrap_or(bval, &ok, &args[0].value, fctx);
                }
                _ => {}
            }
        }

        // 8d. Structured concurrency: TaskScope.spawn { ... } and TaskHandle.join
        if matches!(bval.ty, CgTy::TaskScope) && field == "spawn" {
            if let Some(blk) = block {
                return self.emit_task_spawn(blk, fctx);
            }
        }
        if let CgTy::TaskHandle(res_ty) = bval.ty.clone() {
            if field == "join" {
                let g0 = self.fresh_tmp();
                let tptr_slot = self.fresh_tmp();
                let g1 = self.fresh_tmp();
                let env_ptr = self.fresh_tmp();
                let t = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {g0} = getelementptr inbounds {{ ptr, ptr }}, ptr {}, i32 0, i32 0",
                    bval.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {tptr_slot} = load ptr, ptr {g0}").unwrap();
                writeln!(
                    self.body_ir,
                    "  {g1} = getelementptr inbounds {{ ptr, ptr }}, ptr {}, i32 0, i32 1",
                    bval.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {env_ptr} = load ptr, ptr {g1}").unwrap();
                writeln!(self.body_ir, "  {t} = load ptr, ptr {tptr_slot}").unwrap();
                writeln!(self.body_ir, "  call void @dm_task_join(ptr {t})").unwrap();
                writeln!(self.body_ir, "  store ptr null, ptr {tptr_slot}").unwrap();
                if matches!(res_ty.as_ref(), CgTy::Void) {
                    return Val {
                        reg: "0".to_string(),
                        ty: CgTy::Void,
                    };
                }
                if res_ty.is_aggregate() {
                    let out = self.alloc_agg(&res_ty);
                    self.emit_memcpy(&out.reg, &env_ptr, &res_ty);
                    return out;
                } else {
                    let r = self.fresh_tmp();
                    let lt = res_ty.llvm_name(self.opts.target);
                    writeln!(self.body_ir, "  {r} = load {lt}, ptr {env_ptr}").unwrap();
                    return Val {
                        reg: r,
                        ty: *res_ty,
                    };
                }
            }
        }

        // 9. Struct field read OR method call on struct
        if let CgTy::Struct(sname) = bval.ty.clone() {
            if let Some((bmod, bmdecl, bsubst)) = self.find_block_method(&sname, field) {
                return self.emit_inline_yield_call(
                    &bmdecl,
                    Some((bval.reg, CgTy::Struct(sname))),
                    &[],
                    args,
                    block,
                    &bsubst,
                    &bmod,
                    fctx,
                );
            }
            if let Some(meta) = self
                .method_metas
                .get(&(sname.clone(), field.to_string()))
                .cloned()
                .or_else(|| self.ensure_generic_method(&sname, field))
            {
                return self.emit_direct_call_with_block(&meta, Some(&bval.reg), args, block, fctx);
            }
            if let Some(layout) = self.structs.get(&sname).cloned() {
                if let Some((idx, (_, fty))) = layout
                    .fields
                    .iter()
                    .enumerate()
                    .find(|(_, (n, _))| n == field)
                {
                    let gep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %struct.{sname}, ptr {}, i32 0, i32 {idx}",
                        bval.reg
                    )
                    .unwrap();
                    return self.load_slot(&LocalSlot {
                        ptr: gep,
                        ty: fty.clone(),
                    });
                }
            }
        }

        // 9b. Methods defined on Enum / PayloadEnum types
        if let CgTy::Enum(ename) | CgTy::PayloadEnum(ename) = &bval.ty {
            if let Some(meta) = self
                .method_metas
                .get(&(ename.clone(), field.to_string()))
                .cloned()
            {
                let self_ptr = if bval.ty.is_aggregate() {
                    bval.reg.clone()
                } else {
                    self.store_to_slot(&bval).ptr
                };
                return self.emit_direct_call_with_block(&meta, Some(&self_ptr), args, block, fctx);
            }
        }

        // 10. Trait / impl / extend methods defined on primitive or builtin types
        if let Some(prim_name) = Self::cgty_builtin_name(&bval.ty) {
            if let Some((bmod, bmdecl, bsubst)) = self.find_block_method(prim_name, field) {
                let self_ptr = if bval.ty.is_aggregate() {
                    bval.reg.clone()
                } else {
                    self.store_to_slot(&bval).ptr
                };
                return self.emit_inline_yield_call(
                    &bmdecl,
                    Some((self_ptr, bval.ty)),
                    &[],
                    args,
                    block,
                    &bsubst,
                    &bmod,
                    fctx,
                );
            }
            let found = self
                .method_metas
                .get(&(prim_name.to_string(), field.to_string()))
                .cloned()
                .or_else(|| {
                    if prim_name == "String" {
                        self.method_metas
                            .get(&("Str".to_string(), field.to_string()))
                            .cloned()
                    } else {
                        None
                    }
                });
            if let Some(meta) = found {
                let self_ptr = if bval.ty.is_aggregate() {
                    if meta.is_method_of.as_deref() == Some("Str")
                        && matches!(bval.ty, CgTy::DmString)
                    {
                        self.string_to_str(&bval).reg
                    } else {
                        bval.reg.clone()
                    }
                } else {
                    self.store_to_slot(&bval).ptr
                };
                return self.emit_direct_call_with_block(&meta, Some(&self_ptr), args, block, fctx);
            }
        }

        Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        }
    }

    fn emit_direct_call_with_block(
        &mut self,
        meta: &FnMeta,
        self_ptr: Option<&str>,
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        if let Some(blk) = block {
            if args.len() < meta.params.len()
                && matches!(meta.params[args.len()].2, CgTy::Fn { .. })
            {
                let mut extended = args.to_vec();
                extended.push(Arg {
                    name: None,
                    value: Expr {
                        kind: ExprKind::Lambda {
                            params: blk.params.clone(),
                            param_types: vec![None; blk.params.len()],
                            ret_ty: None,
                            body: Box::new(Expr {
                                kind: ExprKind::Nil,
                                span: blk.span,
                            }),
                            block_body: Some(blk.body.clone()),
                        },
                        span: blk.span,
                    },
                    span: blk.span,
                });
                return self.emit_direct_call(meta, self_ptr, &extended, fctx);
            }
        }
        self.emit_direct_call(meta, self_ptr, args, fctx)
    }

    fn emit_direct_call(
        &mut self,
        meta: &FnMeta,
        self_ptr: Option<&str>,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        // Order positional & named arguments, filling omitted params from `param_defaults`!
        let mut ordered: Vec<Option<&Arg>> = vec![None; meta.params.len()];
        let mut pos_idx = 0usize;
        for a in args {
            if let Some(ref aname) = a.name {
                if let Some(idx) = meta.params.iter().position(|(_, n, _)| n == aname) {
                    ordered[idx] = Some(a);
                }
            } else {
                while pos_idx < ordered.len() && ordered[pos_idx].is_some() {
                    pos_idx += 1;
                }
                if pos_idx < ordered.len() {
                    ordered[pos_idx] = Some(a);
                    pos_idx += 1;
                }
            }
        }
        let mut arg_vals = Vec::with_capacity(meta.params.len());
        for (i, (mode, _, pty)) in meta.params.iter().enumerate() {
            if let Some(a) = ordered.get(i).copied().flatten() {
                if *mode == ParamMode::Mut {
                    let inner = match &a.value.kind {
                        ExprKind::Unary {
                            op: UnaryOp::Mut,
                            expr,
                        } => expr.as_ref(),
                        _ => &a.value,
                    };
                    if let Some((ptr, ty)) = self.emit_lvalue_ptr(inner, fctx) {
                        arg_vals.push(Val { reg: ptr, ty });
                        continue;
                    }
                    let prev = fctx.expected_ty.replace(pty.clone());
                    let v = self.emit_expr(&a.value, fctx);
                    fctx.expected_ty = prev;
                    let cv = self.coerce_val(v, pty);
                    let slot = self.store_to_slot(&cv);
                    arg_vals.push(Val {
                        reg: slot.ptr,
                        ty: slot.ty,
                    });
                    continue;
                }
                let prev = fctx.expected_ty.replace(pty.clone());
                let v = self.emit_expr(&a.value, fctx);
                fctx.expected_ty = prev;
                if *mode == ParamMode::Take {
                    self.mark_expr_escaped(&a.value, fctx);
                }
                arg_vals.push(v);
            } else if let Some(def_expr) = meta.param_defaults.get(i).and_then(|d| d.as_ref()) {
                let prev = fctx.expected_ty.replace(pty.clone());
                let v = self.emit_expr(def_expr, fctx);
                fctx.expected_ty = prev;
                if *mode == ParamMode::Take {
                    self.mark_expr_escaped(def_expr, fctx);
                }
                arg_vals.push(v);
            } else {
                arg_vals.push(self.zero_val(pty));
            }
        }
        self.emit_direct_call_with_vals(meta, self_ptr, arg_vals, fctx)
    }

    fn emit_direct_call_with_vals(
        &mut self,
        meta: &FnMeta,
        self_ptr: Option<&str>,
        arg_vals: Vec<Val>,
        fctx: &FnEmitCtx,
    ) -> Val {
        let mut call_parts = Vec::new();
        let ret_slot = if meta.ret.is_aggregate() {
            let s = self.alloc_agg(&meta.ret);
            call_parts.push(format!("ptr {}", s.reg));
            Some(s)
        } else {
            None
        };
        if let Some(sp) = self_ptr {
            call_parts.push(format!("ptr {sp}"));
        }
        let mut eval_param_vals: Vec<(ParamMode, String, Val)> = Vec::new();
        for ((mode, pname, pty), aval) in meta.params.iter().zip(arg_vals.into_iter()) {
            if *mode == ParamMode::Mut {
                if aval.ty.is_aggregate() || aval.reg.starts_with('%') {
                    call_parts.push(format!("ptr {}", aval.reg));
                } else {
                    let s = self.store_to_slot(&aval);
                    call_parts.push(format!("ptr {}", s.ptr));
                }
            } else if pty.is_aggregate() {
                let cv = self.coerce_val(aval, pty);
                call_parts.push(format!("ptr {}", cv.reg));
                eval_param_vals.push((*mode, pname.clone(), cv));
            } else {
                let cv = self.coerce_val(aval, pty);
                call_parts.push(format!("{} {}", pty.llvm_name(self.opts.target), cv.reg));
                eval_param_vals.push((*mode, pname.clone(), cv));
            }
        }

        let is_tail = fctx.is_tail_recursive
            && meta.llvm_name == fctx.llvm_name
            && ret_slot.is_none()
            && self_ptr.is_none()
            && meta
                .params
                .iter()
                .all(|(m, _, t)| *m != ParamMode::Mut && !t.is_aggregate());
        let call_kw = if is_tail { "tail call" } else { "call" };

        let ret_val = if let Some(rs) = ret_slot {
            writeln!(
                self.body_ir,
                "  call void @{}({})",
                meta.llvm_name,
                call_parts.join(", ")
            )
            .unwrap();
            rs
        } else if matches!(meta.ret, CgTy::Void) {
            writeln!(
                self.body_ir,
                "  {call_kw} void @{}({})",
                meta.llvm_name,
                call_parts.join(", ")
            )
            .unwrap();
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        } else {
            let t = self.fresh_tmp();
            let rll = meta.ret.llvm_name(self.opts.target);
            writeln!(
                self.body_ir,
                "  {t} = {call_kw} {rll} @{}({})",
                meta.llvm_name,
                call_parts.join(", ")
            )
            .unwrap();
            Val {
                reg: t,
                ty: meta.ret.clone(),
            }
        };

        if !is_tail {
            if let Some(fact) = self.analysis.callee_ensures.get(&meta.analysis_key).cloned() {
                self.emit_callee_ensures_assumes(&fact, &ret_val, &eval_param_vals);
            }
        }
        ret_val
    }

    fn emit_io_print(&mut self, func: &str, v: Val) {
        match v.ty {
            CgTy::DmString | CgTy::DmStr | CgTy::DmStringBuf | CgTy::DmBytes => {
                let sv = self.string_to_str(&v);
                let rt = match func {
                    "print" => "@dm_rt_print_str",
                    "eputs" => "@dm_rt_eputs_str",
                    "eprint" => "@dm_rt_eprint_str",
                    _ => "@dm_rt_puts_str",
                };
                writeln!(self.body_ir, "  call void {rt}(ptr {})", sv.reg).unwrap();
            }
            CgTy::Char => {
                let buf = self.alloc_agg(&CgTy::DmStringBuf);
                writeln!(self.body_ir, "  call void @dm_rt_strbuf_new(ptr {})", buf.reg).unwrap();
                writeln!(
                    self.body_ir,
                    "  call void @dm_strbuf_push_char(ptr {}, i32 {})",
                    buf.reg, v.reg
                )
                .unwrap();
                let sv = self.string_to_str(&buf);
                let rt = match func {
                    "print" => "@dm_rt_print_str",
                    "eputs" => "@dm_rt_eputs_str",
                    "eprint" => "@dm_rt_eprint_str",
                    _ => "@dm_rt_puts_str",
                };
                writeln!(self.body_ir, "  call void {rt}(ptr {})", sv.reg).unwrap();
                writeln!(self.body_ir, "  call void @dm_strbuf_drop(ptr {})", buf.reg).unwrap();
            }
            CgTy::I1 => {
                let z = self.fresh_tmp();
                writeln!(self.body_ir, "  {z} = zext i1 {} to i32", v.reg).unwrap();
                writeln!(self.body_ir, "  call void @dm_puts_bool(i32 {z})").unwrap();
            }
            CgTy::F32 | CgTy::F64 => {
                let f = self.coerce_val(v, &CgTy::F64);
                writeln!(self.body_ir, "  call void @dm_puts_f64(double {})", f.reg).unwrap();
            }
            _ if v.ty.is_unsigned() => {
                let u = self.coerce_val(v, &CgTy::U64);
                writeln!(self.body_ir, "  call void @dm_puts_u64(i64 {})", u.reg).unwrap();
            }
            _ => {
                let i = self.coerce_val(v, &CgTy::I64);
                writeln!(self.body_ir, "  call void @dm_puts_i64(i64 {})", i.reg).unwrap();
            }
        }
    }

    // ==================== Inlined Ruby Loops ====================

    fn emit_times_loop(&mut self, count: Val, blk: &Block, fctx: &mut FnEmitCtx) -> Val {
        let n = self.coerce_val(count, &CgTy::I64);
        let idx_slot = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });
        let cond_lbl = self.fresh_lbl("times_cond");
        let body_lbl = self.fresh_lbl("times_body");
        let step_lbl = self.fresh_lbl("times_step");
        let end_lbl = self.fresh_lbl("times_end");

        writeln!(self.body_ir, "  br label %{cond_lbl}").unwrap();
        writeln!(self.body_ir, "{cond_lbl}:").unwrap();
        let cur = self.load_slot(&idx_slot);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            cur.reg, n.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_lbl}, label %{end_lbl}"
        )
        .unwrap();

        writeln!(self.body_ir, "{body_lbl}:").unwrap();
        let saved_param = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p) = blk.params.first() {
            fctx.locals.insert(p.clone(), idx_slot.clone());
        }
        let drop_depth = fctx.drop_scopes.len();
        fctx.drop_scopes.push(Vec::new());
        fctx.loop_stack
            .push((end_lbl.clone(), drop_depth, step_lbl.clone(), drop_depth));
        for s in &blk.body {
            self.emit_stmt(s, fctx);
        }
        fctx.loop_stack.pop();
        let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();
        if let Some(p) = blk.params.first() {
            fctx.locals.remove(p);
        }
        if let Some((p, s)) = saved_param {
            fctx.locals.insert(p, s);
        }
        if !fctx.terminated {
            self.emit_drop_scope_vars(&iter_drops);
            writeln!(self.body_ir, "  br label %{step_lbl}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{step_lbl}:").unwrap();
        let cur2 = self.load_slot(&idx_slot);
        let next = self.fresh_tmp();
        let loop_md = self.alloc_loop_vectorize_md();
        if !loop_md.is_empty() {
            self.stats.vector_loops_annotated += 1;
        }
        let step_flags = if self.opts.opt_level != OptLevel::O0 {
            self.stats.nsw_nuw_ops += 1;
            " nsw nuw"
        } else {
            ""
        };
        writeln!(self.body_ir, "  {next} = add{step_flags} i64 {}, 1", cur2.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {next}, ptr {}", idx_slot.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_lbl}{loop_md}").unwrap();

        writeln!(self.body_ir, "{end_lbl}:").unwrap();
        Val {
            reg: "0".to_string(),
            ty: CgTy::Void,
        }
    }

    fn can_direct_gep_array_elem(elem_ty: &CgTy) -> bool {
        elem_ty.is_int()
            || elem_ty.is_float()
            || matches!(
                elem_ty,
                CgTy::RawPtr | CgTy::DmString | CgTy::DmStr | CgTy::DmBytes | CgTy::Struct(_)
            )
    }

    fn hoist_array_data_and_len(&mut self, arr_ptr: &str) -> (String, String) {
        let sz = self.opts.target.size_ty();
        let data_gep = self.fresh_tmp();
        let data_ptr = self.fresh_tmp();
        let len_gep = self.fresh_tmp();
        let len_val = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {data_gep} = getelementptr inbounds %DmArray, ptr {arr_ptr}, i32 0, i32 0"
        )
        .unwrap();
        writeln!(self.body_ir, "  {data_ptr} = load ptr, ptr {data_gep}").unwrap();
        writeln!(
            self.body_ir,
            "  {len_gep} = getelementptr inbounds %DmArray, ptr {arr_ptr}, i32 0, i32 1"
        )
        .unwrap();
        writeln!(self.body_ir, "  {len_val} = load {sz}, ptr {len_gep}").unwrap();
        (data_ptr, len_val)
    }

    fn emit_array_sum(&mut self, arr_ptr: &str, elem_ty: &CgTy) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let acc_ty = if elem_ty.is_float() { CgTy::F64 } else { CgTy::I64 };
        let zero = self.zero_val(&acc_ty);
        let acc = self.alloc_and_init_slot(&zero);
        let idx = self.alloc_and_init_slot(&Val { reg: "0".to_string(), ty: CgTy::I64 });
        let cond_l = self.fresh_lbl("sum_c");
        let body_l = self.fresh_lbl("sum_b");
        let end_l = self.fresh_lbl("sum_e");
        let len64 = self.from_size_val(len);
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);
        let loop_md = self.alloc_loop_vectorize_md();
        if !loop_md.is_empty() {
            self.stats.vector_loops_annotated += 1;
        }

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {}", i.reg, len64.reg).unwrap();
        writeln!(self.body_ir, "  br i1 {cmp}, label %{body_l}, label %{end_l}").unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let isz = self.coerce_size(i.clone());
        let eptr = self.fresh_tmp();
        if direct_gep {
            writeln!(
                self.body_ir,
                "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                isz.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  {eptr} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} {})",
                isz.reg
            )
            .unwrap();
        }
        let ev = self.load_slot(&LocalSlot { ptr: eptr, ty: elem_ty.clone() });
        let cur = self.load_slot(&acc);
        let sum = self.emit_binop(BinOp::Add, cur, ev);
        self.store_into_ptr(&acc.ptr, &sum);
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}{loop_md}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&acc)
    }

    fn emit_array_each(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        mode: &str,
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let idx = self.alloc_and_init_slot(&Val { reg: "0".to_string(), ty: CgTy::I64 });
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let cond_l = self.fresh_lbl("each_c");
        let body_l = self.fresh_lbl("each_b");
        let step_l = self.fresh_lbl("each_s");
        let end_l = self.fresh_lbl("each_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(self.body_ir, "  {cmp} = icmp slt i64 {}, {}", i.reg, len64.reg).unwrap();
        writeln!(self.body_ir, "  br i1 {cmp}, label %{body_l}, label %{end_l}").unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let isz = self.coerce_size(i.clone());
        let eptr = self.fresh_tmp();
        if direct_gep {
            writeln!(
                self.body_ir,
                "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                isz.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  {eptr} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} {})",
                isz.reg
            )
            .unwrap();
        }

        let saved_p0 = blk.params.first().and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        let saved_p1 = blk.params.get(1).and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));

        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: eptr,
                    ty: elem_ty.clone(),
                },
            );
        }
        if mode == "each_with_index" {
            if let Some(p1) = blk.params.get(1) {
                fctx.locals.insert(p1.clone(), idx.clone());
            }
        }
        let drop_depth = fctx.drop_scopes.len();
        fctx.drop_scopes.push(Vec::new());
        fctx.loop_stack
            .push((end_l.clone(), drop_depth, step_l.clone(), drop_depth));
        for s in &blk.body {
            self.emit_stmt(s, fctx);
        }
        fctx.loop_stack.pop();
        let iter_drops = fctx.drop_scopes.pop().unwrap_or_default();

        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some(p1) = blk.params.get(1) {
            fctx.locals.remove(p1);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        if let Some((p, s)) = saved_p1 {
            fctx.locals.insert(p, s);
        }

        if !fctx.terminated {
            self.emit_drop_scope_vars(&iter_drops);
            writeln!(self.body_ir, "  br label %{step_l}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{step_l}:").unwrap();
        let i2 = self.load_slot(&idx);
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i2.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        Val { reg: "0".to_string(), ty: CgTy::Void }
    }

    fn emit_array_map(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len.clone());
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        // Allocate %DmArray up front (LLVM struct layout is identical for all element types!),
        // emit the loop body into a staging buffer to capture the EXACT mapped element type `U`,
        // then initialize `out_arr` with `sizeof(U)` before the loop!
        let out_arr_reg = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {out_arr_reg} = alloca %DmArray").unwrap();

        let idx = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });
        let cond_l = self.fresh_lbl("map_c");
        let body_l = self.fresh_lbl("map_b");
        let end_l = self.fresh_lbl("map_e");

        let pre_loop_ir = std::mem::take(&mut self.body_ir);

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            i.reg, len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let isz = self.coerce_size(i.clone());
        let eptr = self.fresh_tmp();
        if direct_gep {
            writeln!(
                self.body_ir,
                "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                isz.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  {eptr} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} {})",
                isz.reg
            )
            .unwrap();
        }
        let saved_p0 = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: eptr,
                    ty: elem_ty.clone(),
                },
            );
        }
        let prev_exp = fctx.expected_ty.take();
        let mapped = self.emit_branch_stmts(&blk.body, fctx);
        fctx.expected_ty = prev_exp;
        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        let res_elem_ty = if matches!(mapped.ty, CgTy::Void) {
            elem_ty.clone()
        } else {
            mapped.ty.clone()
        };
        if !fctx.terminated {
            let mc = self.coerce_val(mapped, &res_elem_ty);
            let ms = self.store_to_slot(&mc);
            writeln!(
                self.body_ir,
                "  call void @dm_array_push(ptr {out_arr_reg}, ptr {})",
                ms.ptr
            )
            .unwrap();
            let ni = self.fresh_tmp();
            writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
            writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
            writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{end_l}:").unwrap();

        let loop_ir = std::mem::replace(&mut self.body_ir, pre_loop_ir);
        let esz = res_elem_ty
            .byte_size(self.opts.target, &self.structs, &self.payload_enums)
            .max(1);
        writeln!(
            self.body_ir,
            "  call void @dm_rt_array_with_capacity(ptr {out_arr_reg}, {sz} {esz}, {sz} {len})"
        )
        .unwrap();
        self.body_ir.push_str(&loop_ir);

        Val {
            reg: out_arr_reg,
            ty: CgTy::DmArray(Box::new(res_elem_ty)),
        }
    }

    fn emit_array_flat_map(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let out_arr_reg = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {out_arr_reg} = alloca %DmArray").unwrap();

        let idx = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });
        let cond_l = self.fresh_lbl("fmap_c");
        let body_l = self.fresh_lbl("fmap_b");
        let end_l = self.fresh_lbl("fmap_e");

        let pre_loop_ir = std::mem::take(&mut self.body_ir);

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            i.reg, len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let isz = self.coerce_size(i.clone());
        let eptr = self.fresh_tmp();
        if direct_gep {
            writeln!(
                self.body_ir,
                "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                isz.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  {eptr} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} {})",
                isz.reg
            )
            .unwrap();
        }
        let saved_p0 = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: eptr,
                    ty: elem_ty.clone(),
                },
            );
        }
        let prev_exp = fctx.expected_ty.take();
        let sub_arr = self.emit_branch_stmts(&blk.body, fctx);
        fctx.expected_ty = prev_exp;
        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        let res_elem_ty = match &sub_arr.ty {
            CgTy::DmArray(t) | CgTy::FixedArray(t, _) => (**t).clone(),
            _ => elem_ty.clone(),
        };
        if !fctx.terminated {
            self.emit_push_spread_into_array(&out_arr_reg, &res_elem_ty, &sub_arr);
            if self.is_droppable(&sub_arr.ty) {
                self.emit_drop_call(&sub_arr.reg, &sub_arr.ty);
            }

            let ni = self.fresh_tmp();
            writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
            writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
            writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{end_l}:").unwrap();

        let loop_ir = std::mem::replace(&mut self.body_ir, pre_loop_ir);
        let esz = res_elem_ty
            .byte_size(self.opts.target, &self.structs, &self.payload_enums)
            .max(1);
        writeln!(
            self.body_ir,
            "  call void @dm_rt_array_new(ptr {out_arr_reg}, {sz} {esz})"
        )
        .unwrap();
        self.body_ir.push_str(&loop_ir);

        Val {
            reg: out_arr_reg,
            ty: CgTy::DmArray(Box::new(res_elem_ty)),
        }
    }

    fn emit_array_filter(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        keep_when_true: bool,
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let out_arr = self.alloc_agg(&CgTy::DmArray(Box::new(elem_ty.clone())));
        let esz = elem_ty
            .byte_size(self.opts.target, &self.structs, &self.payload_enums)
            .max(1);
        writeln!(
            self.body_ir,
            "  call void @dm_rt_array_new(ptr {}, {sz} {esz})",
            out_arr.reg
        )
        .unwrap();

        let idx = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });
        let cond_l = self.fresh_lbl("sel_c");
        let body_l = self.fresh_lbl("sel_b");
        let keep_l = self.fresh_lbl("sel_k");
        let step_l = self.fresh_lbl("sel_s");
        let end_l = self.fresh_lbl("sel_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            i.reg, len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let isz = self.coerce_size(i.clone());
        let eptr = self.fresh_tmp();
        if direct_gep {
            writeln!(
                self.body_ir,
                "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                isz.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  {eptr} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} {})",
                isz.reg
            )
            .unwrap();
        }
        let saved_p0 = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: eptr.clone(),
                    ty: elem_ty.clone(),
                },
            );
        }
        let prev_exp = fctx.expected_ty.take();
        let cond_val = self.emit_branch_stmts(&blk.body, fctx);
        fctx.expected_ty = prev_exp;
        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        if !fctx.terminated {
            let ci1 = self.coerce_to_i1(&cond_val);
            if keep_when_true {
                writeln!(
                    self.body_ir,
                    "  br i1 {}, label %{keep_l}, label %{step_l}",
                    ci1.reg
                )
                .unwrap();
            } else {
                writeln!(
                    self.body_ir,
                    "  br i1 {}, label %{step_l}, label %{keep_l}",
                    ci1.reg
                )
                .unwrap();
            }
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{keep_l}:").unwrap();
        if matches!(elem_ty, CgTy::DmString) {
            let cloned = self.alloc_agg(&CgTy::DmString);
            writeln!(
                self.body_ir,
                "  call void @dm_rt_string_clone(ptr {}, ptr {eptr})",
                cloned.reg
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  call void @dm_array_push(ptr {}, ptr {})",
                out_arr.reg, cloned.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  call void @dm_array_push(ptr {}, ptr {eptr})",
                out_arr.reg
            )
            .unwrap();
        }
        writeln!(self.body_ir, "  br label %{step_l}").unwrap();

        writeln!(self.body_ir, "{step_l}:").unwrap();
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        out_arr
    }

    fn emit_array_pred(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        op: &str,
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let acc_init = match op {
            "count" => Val {
                reg: "0".to_string(),
                ty: CgTy::I64,
            },
            "any?" => Val {
                reg: "false".to_string(),
                ty: CgTy::I1,
            },
            _ => Val {
                reg: "true".to_string(),
                ty: CgTy::I1,
            },
        };
        let acc = self.alloc_and_init_slot(&acc_init);
        let idx = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });

        let cond_l = self.fresh_lbl("pred_c");
        let body_l = self.fresh_lbl("pred_b");
        let step_l = self.fresh_lbl("pred_s");
        let end_l = self.fresh_lbl("pred_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            i.reg, len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let isz = self.coerce_size(i.clone());
        let eptr = self.fresh_tmp();
        if direct_gep {
            writeln!(
                self.body_ir,
                "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                isz.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  {eptr} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} {})",
                isz.reg
            )
            .unwrap();
        }
        let saved_p0 = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: eptr,
                    ty: elem_ty.clone(),
                },
            );
        }
        let prev_exp = fctx.expected_ty.take();
        let pval = self.emit_branch_stmts(&blk.body, fctx);
        fctx.expected_ty = prev_exp;
        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        if !fctx.terminated {
            let pi1 = self.coerce_to_i1(&pval);
            match op {
                "count" => {
                    let inc = self.fresh_tmp();
                    let cur = self.load_slot(&acc);
                    let nxt = self.fresh_tmp();
                    writeln!(self.body_ir, "  {inc} = zext i1 {} to i64", pi1.reg).unwrap();
                    writeln!(self.body_ir, "  {nxt} = add i64 {}, {inc}", cur.reg).unwrap();
                    writeln!(self.body_ir, "  store i64 {nxt}, ptr {}", acc.ptr).unwrap();
                    writeln!(self.body_ir, "  br label %{step_l}").unwrap();
                }
                "any?" => {
                    let hit_l = self.fresh_lbl("pred_any_hit");
                    writeln!(
                        self.body_ir,
                        "  br i1 {}, label %{hit_l}, label %{step_l}",
                        pi1.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{hit_l}:").unwrap();
                    writeln!(self.body_ir, "  store i1 true, ptr {}", acc.ptr).unwrap();
                    writeln!(self.body_ir, "  br label %{end_l}").unwrap();
                }
                "none?" => {
                    let hit_l = self.fresh_lbl("pred_none_hit");
                    writeln!(
                        self.body_ir,
                        "  br i1 {}, label %{hit_l}, label %{step_l}",
                        pi1.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{hit_l}:").unwrap();
                    writeln!(self.body_ir, "  store i1 false, ptr {}", acc.ptr).unwrap();
                    writeln!(self.body_ir, "  br label %{end_l}").unwrap();
                }
                _ => {
                    let fail_l = self.fresh_lbl("pred_all_fail");
                    writeln!(
                        self.body_ir,
                        "  br i1 {}, label %{step_l}, label %{fail_l}",
                        pi1.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{fail_l}:").unwrap();
                    writeln!(self.body_ir, "  store i1 false, ptr {}", acc.ptr).unwrap();
                    writeln!(self.body_ir, "  br label %{end_l}").unwrap();
                }
            }
        }
        fctx.terminated = false;
        writeln!(self.body_ir, "{step_l}:").unwrap();
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&acc)
    }

    fn emit_array_find(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let opt_ty = CgTy::Option(Box::new(elem_ty.clone()));
        let res = self.zero_val(&opt_ty);
        let idx = self.alloc_and_init_slot(&Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        });

        let cond_l = self.fresh_lbl("find_c");
        let body_l = self.fresh_lbl("find_b");
        let hit_l = self.fresh_lbl("find_h");
        let step_l = self.fresh_lbl("find_s");
        let end_l = self.fresh_lbl("find_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            i.reg, len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let isz = self.coerce_size(i.clone());
        let eptr = self.fresh_tmp();
        if direct_gep {
            writeln!(
                self.body_ir,
                "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                isz.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  {eptr} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} {})",
                isz.reg
            )
            .unwrap();
        }
        let saved_p0 = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(
                p0.clone(),
                LocalSlot {
                    ptr: eptr.clone(),
                    ty: elem_ty.clone(),
                },
            );
        }
        let prev_exp = fctx.expected_ty.take();
        let pval = self.emit_branch_stmts(&blk.body, fctx);
        fctx.expected_ty = prev_exp;
        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        if !fctx.terminated {
            let pi1 = self.coerce_to_i1(&pval);
            writeln!(
                self.body_ir,
                "  br i1 {}, label %{hit_l}, label %{step_l}",
                pi1.reg
            )
            .unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{hit_l}:").unwrap();
        let found_val = if matches!(elem_ty, CgTy::DmString) {
            let cloned = self.alloc_agg(&CgTy::DmString);
            writeln!(
                self.body_ir,
                "  call void @dm_rt_string_clone(ptr {}, ptr {eptr})",
                cloned.reg
            )
            .unwrap();
            cloned
        } else {
            self.load_slot(&LocalSlot {
                ptr: eptr,
                ty: elem_ty.clone(),
            })
        };
        let some_v = self.make_some(found_val);
        self.store_into_ptr(&res.reg, &some_v);
        writeln!(self.body_ir, "  br label %{end_l}").unwrap();

        writeln!(self.body_ir, "{step_l}:").unwrap();
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        res
    }

    fn emit_array_reduce(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        args: &[Arg],
        blk: &Block,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let (acc, start_idx) = if let Some(init_arg) = args.first() {
            let iv = self.emit_expr(&init_arg.value, fctx);
            if self.is_droppable(&iv.ty) {
                self.mark_expr_escaped(&init_arg.value, fctx);
            }
            (self.alloc_and_init_slot(&iv), "0".to_string())
        } else {
            let z = self.zero_val(elem_ty);
            let slot = self.alloc_and_init_slot(&z);
            let has_first = self.fresh_tmp();
            let init_l = self.fresh_lbl("red_init");
            let cont_l = self.fresh_lbl("red_cont");
            writeln!(self.body_ir, "  {has_first} = icmp sgt i64 {}, 0", len64.reg).unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {has_first}, label %{init_l}, label %{cont_l}"
            )
            .unwrap();
            writeln!(self.body_ir, "{init_l}:").unwrap();
            let p0 = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {p0} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} 0)"
            )
            .unwrap();
            let v0 = self.load_slot(&LocalSlot {
                ptr: p0,
                ty: elem_ty.clone(),
            });
            self.store_into_ptr(&slot.ptr, &v0);
            writeln!(self.body_ir, "  br label %{cont_l}").unwrap();
            writeln!(self.body_ir, "{cont_l}:").unwrap();
            (slot, "1".to_string())
        };

        let idx = self.alloc_and_init_slot(&Val {
            reg: start_idx,
            ty: CgTy::I64,
        });
        let cond_l = self.fresh_lbl("red_c");
        let body_l = self.fresh_lbl("red_b");
        let end_l = self.fresh_lbl("red_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {}",
            i.reg, len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let isz = self.coerce_size(i.clone());
        let eptr = self.fresh_tmp();
        if direct_gep {
            writeln!(
                self.body_ir,
                "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                isz.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  {eptr} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} {})",
                isz.reg
            )
            .unwrap();
        }
        let saved_p0 = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        let saved_p1 = blk
            .params
            .get(1)
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(p0.clone(), acc.clone());
        }
        if let Some(p1) = blk.params.get(1) {
            fctx.locals.insert(
                p1.clone(),
                LocalSlot {
                    ptr: eptr,
                    ty: elem_ty.clone(),
                },
            );
        }
        let prev_exp = fctx.expected_ty.replace(acc.ty.clone());
        let next_acc = self.emit_branch_stmts(&blk.body, fctx);
        fctx.expected_ty = prev_exp;
        if let Some(p0) = blk.params.first() {
            fctx.locals.remove(p0);
        }
        if let Some(p1) = blk.params.get(1) {
            fctx.locals.remove(p1);
        }
        if let Some((p, s)) = saved_p0 {
            fctx.locals.insert(p, s);
        }
        if let Some((p, s)) = saved_p1 {
            fctx.locals.insert(p, s);
        }
        if !fctx.terminated {
            let coerced = self.coerce_val(next_acc, &acc.ty);
            if self.is_droppable(&acc.ty) && coerced.reg != acc.ptr {
                self.emit_drop_call(&acc.ptr, &acc.ty);
            }
            self.store_into_ptr(&acc.ptr, &coerced);

            let ni = self.fresh_tmp();
            writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
            writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
            writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&acc)
    }

    fn emit_array_take_drop(
        &mut self,
        arr_ptr: &str,
        elem_ty: &CgTy,
        n_val: Val,
        is_take: bool,
    ) -> Val {
        let sz = self.opts.target.size_ty();
        let (data_ptr, len) = self.hoist_array_data_and_len(arr_ptr);
        let len64 = self.from_size_val(len);
        let n64 = self.coerce_val(n_val, &CgTy::I64);
        // Clamp n to [0, len64]
        let neg_cmp = self.fresh_tmp();
        let n_pos = self.fresh_tmp();
        let hi_cmp = self.fresh_tmp();
        let n_clamped = self.fresh_tmp();
        writeln!(self.body_ir, "  {neg_cmp} = icmp slt i64 {}, 0", n64.reg).unwrap();
        writeln!(
            self.body_ir,
            "  {n_pos} = select i1 {neg_cmp}, i64 0, i64 {}",
            n64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {hi_cmp} = icmp sgt i64 {n_pos}, {}",
            len64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {n_clamped} = select i1 {hi_cmp}, i64 {}, i64 {n_pos}",
            len64.reg
        )
        .unwrap();

        let (start_reg, end_reg) = if is_take {
            ("0".to_string(), n_clamped)
        } else {
            (n_clamped, len64.reg)
        };

        let out_arr = self.alloc_agg(&CgTy::DmArray(Box::new(elem_ty.clone())));
        let esz = elem_ty
            .byte_size(self.opts.target, &self.structs, &self.payload_enums)
            .max(1);
        writeln!(
            self.body_ir,
            "  call void @dm_rt_array_new(ptr {}, {sz} {esz})",
            out_arr.reg
        )
        .unwrap();

        let idx = self.alloc_and_init_slot(&Val {
            reg: start_reg,
            ty: CgTy::I64,
        });
        let elem_slot_ll = elem_ty.llvm_slot_name(self.opts.target);
        let direct_gep = Self::can_direct_gep_array_elem(elem_ty);

        let cond_l = self.fresh_lbl("td_c");
        let body_l = self.fresh_lbl("td_b");
        let end_l = self.fresh_lbl("td_e");

        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();
        writeln!(self.body_ir, "{cond_l}:").unwrap();
        let i = self.load_slot(&idx);
        let cmp = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cmp} = icmp slt i64 {}, {end_reg}",
            i.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{body_l}, label %{end_l}"
        )
        .unwrap();

        writeln!(self.body_ir, "{body_l}:").unwrap();
        let isz = self.coerce_size(i.clone());
        let eptr = self.fresh_tmp();
        if direct_gep {
            writeln!(
                self.body_ir,
                "  {eptr} = getelementptr inbounds {elem_slot_ll}, ptr {data_ptr}, {sz} {}",
                isz.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  {eptr} = call ptr @dm_array_get_ptr(ptr {arr_ptr}, {sz} {})",
                isz.reg
            )
            .unwrap();
        }
        if matches!(elem_ty, CgTy::DmString) {
            let cloned = self.alloc_agg(&CgTy::DmString);
            writeln!(
                self.body_ir,
                "  call void @dm_rt_string_clone(ptr {}, ptr {eptr})",
                cloned.reg
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  call void @dm_array_push(ptr {}, ptr {})",
                out_arr.reg, cloned.reg
            )
            .unwrap();
        } else {
            writeln!(
                self.body_ir,
                "  call void @dm_array_push(ptr {}, ptr {eptr})",
                out_arr.reg
            )
            .unwrap();
        }
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        out_arr
    }

    // ==================== Option / Result / Error Operators / If / Match ====================

    fn load_tag_i8(&mut self, agg_ll: &str, ptr: &str) -> String {
        let gep = self.fresh_tmp();
        let tag = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {gep} = getelementptr inbounds {agg_ll}, ptr {ptr}, i32 0, i32 0"
        )
        .unwrap();
        writeln!(self.body_ir, "  {tag} = load i8, ptr {gep}").unwrap();
        tag
    }

    fn load_agg_field(&mut self, agg_ll: &str, ptr: &str, field_idx: usize, fty: &CgTy) -> Val {
        if matches!(fty, CgTy::Void) {
            return Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            };
        }
        let gep = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {gep} = getelementptr inbounds {agg_ll}, ptr {ptr}, i32 0, i32 {field_idx}"
        )
        .unwrap();
        self.load_slot(&LocalSlot {
            ptr: gep,
            ty: fty.clone(),
        })
    }

    fn make_some(&mut self, val: Val) -> Val {
        let opt_ty = CgTy::Option(Box::new(val.ty.clone()));
        let opt_ll = opt_ty.llvm_name(self.opts.target);
        let out = self.zero_val(&opt_ty);
        let tgep = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {tgep} = getelementptr inbounds {opt_ll}, ptr {}, i32 0, i32 0",
            out.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store i8 1, ptr {tgep}").unwrap();
        if !matches!(val.ty, CgTy::Void) {
            let vgep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {vgep} = getelementptr inbounds {opt_ll}, ptr {}, i32 0, i32 1",
                out.reg
            )
            .unwrap();
            self.store_into_ptr(&vgep, &val);
        }
        out
    }

    fn make_result_ok(&mut self, ok_val: Val, err_ty: CgTy) -> Val {
        let res_ty = CgTy::Result(Box::new(ok_val.ty.clone()), Box::new(err_ty));
        let res_ll = res_ty.llvm_name(self.opts.target);
        let out = self.zero_val(&res_ty);
        let tgep = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {tgep} = getelementptr inbounds {res_ll}, ptr {}, i32 0, i32 0",
            out.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store i8 1, ptr {tgep}").unwrap();
        if !matches!(ok_val.ty, CgTy::Void) {
            let vgep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {vgep} = getelementptr inbounds {res_ll}, ptr {}, i32 0, i32 1",
                out.reg
            )
            .unwrap();
            self.store_into_ptr(&vgep, &ok_val);
        }
        out
    }

    fn make_result_err(&mut self, ok_ty: CgTy, err_val: Val) -> Val {
        let res_ty = CgTy::Result(Box::new(ok_ty), Box::new(err_val.ty.clone()));
        let res_ll = res_ty.llvm_name(self.opts.target);
        let out = self.zero_val(&res_ty);
        if !matches!(err_val.ty, CgTy::Void) {
            let egep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {egep} = getelementptr inbounds {res_ll}, ptr {}, i32 0, i32 2",
                out.reg
            )
            .unwrap();
            self.store_into_ptr(&egep, &err_val);
        }
        out
    }

    fn emit_option_or_result_unwrap_or(
        &mut self,
        bval: Val,
        payload_ty: &CgTy,
        fallback_expr: &Expr,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        if matches!(payload_ty, CgTy::Void) {
            return self.emit_expr(fallback_expr, fctx);
        }
        let agg_ll = bval.ty.llvm_name(self.opts.target);
        let tag = self.load_tag_i8(&agg_ll, &bval.reg);
        let is_ok = self.fresh_tmp();
        writeln!(self.body_ir, "  {is_ok} = icmp ne i8 {tag}, 0").unwrap();

        let res_slot = self.alloc_agg(payload_ty);
        let ok_lbl = self.fresh_lbl("uor_ok");
        let fb_lbl = self.fresh_lbl("uor_fb");
        let end_lbl = self.fresh_lbl("uor_end");
        writeln!(
            self.body_ir,
            "  br i1 {is_ok}, label %{ok_lbl}, label %{fb_lbl}"
        )
        .unwrap();

        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
        let pv = self.load_agg_field(&agg_ll, &bval.reg, 1, payload_ty);
        self.store_into_ptr(&res_slot.reg, &pv);
        writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();

        writeln!(self.body_ir, "{fb_lbl}:").unwrap();
        let prev_exp = fctx.expected_ty.replace(payload_ty.clone());
        let fv = self.emit_expr(fallback_expr, fctx);
        fctx.expected_ty = prev_exp;
        if !fctx.terminated {
            if self.is_droppable(payload_ty) {
                self.mark_expr_escaped(fallback_expr, fctx);
            }
            let cfv = self.coerce_val(fv, payload_ty);
            self.store_into_ptr(&res_slot.reg, &cfv);
            writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{end_lbl}:").unwrap();
        self.load_slot(&LocalSlot {
            ptr: res_slot.reg,
            ty: payload_ty.clone(),
        })
    }

    fn emit_coalesce(&mut self, left: &Expr, right: &Expr, fctx: &mut FnEmitCtx) -> Val {
        let prev_exp = fctx.expected_ty.take();
        let lv = self.emit_expr(left, fctx);
        fctx.expected_ty = prev_exp;
        match lv.ty.clone() {
            CgTy::Option(inner) => {
                if matches!(inner.as_ref(), CgTy::Void) {
                    return self.emit_expr(right, fctx);
                }
                self.emit_option_or_result_unwrap_or(lv, &inner, right, fctx)
            }
            CgTy::Result(ok, _) => {
                if matches!(ok.as_ref(), CgTy::Void) {
                    return self.emit_expr(right, fctx);
                }
                self.emit_option_or_result_unwrap_or(lv, &ok, right, fctx)
            }
            _ => lv,
        }
    }

    fn emit_safe_nav(
        &mut self,
        bval: Val,
        field: &str,
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let CgTy::Option(inner) = bval.ty.clone() else {
            return self.emit_field_or_method(bval, field, args, block, fctx);
        };
        if matches!(inner.as_ref(), CgTy::Void) {
            return self.zero_val(&CgTy::Option(Box::new(CgTy::Void)));
        }
        let opt_ll = bval.ty.llvm_name(self.opts.target);
        let tag = self.load_tag_i8(&opt_ll, &bval.reg);
        let is_some = self.fresh_tmp();
        writeln!(self.body_ir, "  {is_some} = icmp ne i8 {tag}, 0").unwrap();

        let some_lbl = self.fresh_lbl("snav_some");
        let none_lbl = self.fresh_lbl("snav_none");
        let end_lbl = self.fresh_lbl("snav_end");
        writeln!(
            self.body_ir,
            "  br i1 {is_some}, label %{some_lbl}, label %{none_lbl}"
        )
        .unwrap();

        writeln!(self.body_ir, "{some_lbl}:").unwrap();
        let inner_val = self.load_agg_field(&opt_ll, &bval.reg, 1, &inner);
        let rval = self.emit_field_or_method(inner_val, field, args, block, fctx);
        let out_ty = if matches!(rval.ty, CgTy::Option(_)) {
            rval.ty.clone()
        } else {
            CgTy::Option(Box::new(rval.ty.clone()))
        };
        let out_slot = self.alloc_agg(&out_ty);
        if !fctx.terminated {
            let wrapped = if matches!(rval.ty, CgTy::Option(_)) {
                rval
            } else {
                self.make_some(rval)
            };
            self.store_into_ptr(&out_slot.reg, &wrapped);
            writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{none_lbl}:").unwrap();
        let lt = out_ty.llvm_name(self.opts.target);
        writeln!(
            self.body_ir,
            "  store {lt} zeroinitializer, ptr {}",
            out_slot.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();

        writeln!(self.body_ir, "{end_lbl}:").unwrap();
        out_slot
    }

    fn emit_try_expr(&mut self, inner: &Expr, fctx: &mut FnEmitCtx) -> Val {
        let prev_exp = fctx.expected_ty.take();
        let v = self.emit_expr(inner, fctx);
        fctx.expected_ty = prev_exp;
        match v.ty.clone() {
            CgTy::Result(ok, err) => {
                let res_ll = v.ty.llvm_name(self.opts.target);
                let tag = self.load_tag_i8(&res_ll, &v.reg);
                let is_ok = self.fresh_tmp();
                writeln!(self.body_ir, "  {is_ok} = icmp ne i8 {tag}, 0").unwrap();
                let ok_lbl = self.fresh_lbl("try_ok");
                let err_lbl = self.fresh_lbl("try_err");
                writeln!(
                    self.body_ir,
                    "  br i1 {is_ok}, label %{ok_lbl}, label %{err_lbl}"
                )
                .unwrap();

                writeln!(self.body_ir, "{err_lbl}:").unwrap();
                let eval = self.load_agg_field(&res_ll, &v.reg, 2, &err);
                let ret_err = if let CgTy::Result(ret_ok, ret_err_ty) = fctx.ret_ty.clone() {
                    let cev = self.coerce_val(eval, &ret_err_ty);
                    self.make_result_err(*ret_ok, cev)
                } else {
                    self.zero_val(&fctx.ret_ty.clone())
                };
                if self.is_droppable(&err) {
                    self.mark_expr_escaped(inner, fctx);
                    self.mark_ptr_moved(&v.reg, fctx);
                }
                self.emit_return_val(Some(ret_err), fctx);

                writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                fctx.terminated = false;
                self.load_agg_field(&res_ll, &v.reg, 1, &ok)
            }
            CgTy::Option(inner_ty) => {
                let opt_ll = v.ty.llvm_name(self.opts.target);
                let tag = self.load_tag_i8(&opt_ll, &v.reg);
                let is_some = self.fresh_tmp();
                writeln!(self.body_ir, "  {is_some} = icmp ne i8 {tag}, 0").unwrap();
                let ok_lbl = self.fresh_lbl("try_some");
                let none_lbl = self.fresh_lbl("try_none");
                writeln!(
                    self.body_ir,
                    "  br i1 {is_some}, label %{ok_lbl}, label %{none_lbl}"
                )
                .unwrap();

                writeln!(self.body_ir, "{none_lbl}:").unwrap();
                let none_ret = self.zero_val(&fctx.ret_ty.clone());
                self.emit_return_val(Some(none_ret), fctx);

                writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                fctx.terminated = false;
                self.load_agg_field(&opt_ll, &v.reg, 1, &inner_ty)
            }
            _ => v,
        }
    }

    fn emit_or_control(&mut self, inner: &Expr, fallback: &OrFallback, fctx: &mut FnEmitCtx) -> Val {
        let prev_exp = fctx.expected_ty.take();
        let v = self.emit_expr(inner, fctx);
        fctx.expected_ty = prev_exp;

        let (is_ok, payload_ty, agg_ll) = match v.ty.clone() {
            CgTy::Option(t) => {
                let ll = v.ty.llvm_name(self.opts.target);
                let tag = self.load_tag_i8(&ll, &v.reg);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp ne i8 {tag}, 0").unwrap();
                (Val { reg: cmp, ty: CgTy::I1 }, *t, Some(ll))
            }
            CgTy::Result(ok, _) => {
                let ll = v.ty.llvm_name(self.opts.target);
                let tag = self.load_tag_i8(&ll, &v.reg);
                let cmp = self.fresh_tmp();
                writeln!(self.body_ir, "  {cmp} = icmp ne i8 {tag}, 0").unwrap();
                (Val { reg: cmp, ty: CgTy::I1 }, *ok, Some(ll))
            }
            other => (self.coerce_to_i1(&v), other, None),
        };

        if let OrFallback::Expr(fb_expr) = fallback {
            if agg_ll.is_some() {
                if matches!(payload_ty, CgTy::Void) {
                    return self.emit_expr(fb_expr, fctx);
                }
                return self.emit_option_or_result_unwrap_or(v, &payload_ty, fb_expr, fctx);
            }
        }

        if let OrFallback::Block(stmts) = fallback {
            let ok_lbl = self.fresh_lbl("or_ok");
            let fail_lbl = self.fresh_lbl("or_fail");
            let merge_lbl = self.fresh_lbl("or_merge");
            let mut res_slot = if !matches!(payload_ty, CgTy::Void) {
                Some(self.alloc_agg(&payload_ty))
            } else {
                None
            };
            writeln!(
                self.body_ir,
                "  br i1 {}, label %{ok_lbl}, label %{fail_lbl}",
                is_ok.reg
            )
            .unwrap();

            writeln!(self.body_ir, "{ok_lbl}:").unwrap();
            let ok_val = if let Some(ref ll) = agg_ll {
                self.load_agg_field(ll, &v.reg, 1, &payload_ty)
            } else {
                v.clone()
            };
            if let Some(ref rs) = res_slot {
                self.store_into_ptr(&rs.reg, &ok_val);
            }
            writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();

            writeln!(self.body_ir, "{fail_lbl}:").unwrap();
            fctx.terminated = false;
            let prev_exp = if !matches!(payload_ty, CgTy::Void) {
                fctx.expected_ty.replace(payload_ty.clone())
            } else {
                fctx.expected_ty.clone()
            };
            let fb_val = self.emit_branch_stmts(stmts, fctx);
            fctx.expected_ty = prev_exp;
            if !fctx.terminated {
                if let Some(ref rs) = res_slot {
                    if !matches!(fb_val.ty, CgTy::Void) {
                        let c = self.coerce_val(fb_val, &rs.ty);
                        self.store_into_ptr(&rs.reg, &c);
                    }
                } else if !matches!(fb_val.ty, CgTy::Void) {
                    let s = self.alloc_and_init_slot(&fb_val);
                    res_slot = Some(Val {
                        reg: s.ptr,
                        ty: s.ty,
                    });
                }
                writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();
            }
            fctx.terminated = false;
            writeln!(self.body_ir, "{merge_lbl}:").unwrap();
            return if let Some(rs) = res_slot {
                self.load_slot(&LocalSlot {
                    ptr: rs.reg,
                    ty: rs.ty,
                })
            } else {
                Val {
                    reg: "0".to_string(),
                    ty: CgTy::Void,
                }
            };
        }

        let ok_lbl = self.fresh_lbl("or_ok");
        let fail_lbl = self.fresh_lbl("or_fail");
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{ok_lbl}, label %{fail_lbl}",
            is_ok.reg
        )
        .unwrap();

        writeln!(self.body_ir, "{fail_lbl}:").unwrap();
        match fallback {
            OrFallback::Return(opt_e) => {
                let prev = fctx.expected_ty.replace(fctx.ret_ty.clone());
                let rv = opt_e.as_ref().map(|e| {
                    let r = self.emit_expr(e, fctx);
                    self.mark_expr_escaped(e, fctx);
                    r
                });
                fctx.expected_ty = prev;
                self.emit_return_val(rv, fctx);
            }
            OrFallback::Break => {
                if let Some((break_lbl, drop_depth, _, _)) = fctx.loop_stack.last().cloned() {
                    self.emit_drop_scopes_from(fctx, drop_depth);
                    writeln!(self.body_ir, "  br label %{break_lbl}").unwrap();
                    fctx.terminated = true;
                }
            }
            OrFallback::Next => {
                if let Some((_, _, cont_lbl, drop_depth)) = fctx.loop_stack.last().cloned() {
                    self.emit_drop_scopes_from(fctx, drop_depth);
                    writeln!(self.body_ir, "  br label %{cont_lbl}").unwrap();
                    fctx.terminated = true;
                }
            }
            OrFallback::Expr(fb_expr) => {
                let _ = self.emit_expr(fb_expr, fctx);
                if !fctx.terminated {
                    writeln!(self.body_ir, "  br label %{ok_lbl}").unwrap();
                }
            }
            OrFallback::Block(_) => unreachable!(),
        }

        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
        fctx.terminated = false;
        if let Some(ll) = agg_ll {
            self.load_agg_field(&ll, &v.reg, 1, &payload_ty)
        } else {
            v
        }
    }

    fn bind_runtime_pattern(
        &mut self,
        pat: &Pattern,
        val: Val,
        fctx: &mut FnEmitCtx,
        saved: &mut Vec<(String, Option<LocalSlot>)>,
    ) {
        self.bind_runtime_pattern_inner(pat, val, fctx, saved, false);
    }

    fn bind_runtime_pattern_inner(
        &mut self,
        pat: &Pattern,
        val: Val,
        fctx: &mut FnEmitCtx,
        saved: &mut Vec<(String, Option<LocalSlot>)>,
        skip_consts: bool,
    ) {
        match pat {
            Pattern::Wildcard | Pattern::Literal(_) => {}
            Pattern::Ident(name) => {
                if skip_consts && self.is_const_name(name) {
                    return;
                }
                saved.push((name.clone(), fctx.locals.get(name).cloned()));
                let slot = self.alloc_and_init_slot(&val);
                fctx.locals.insert(name.clone(), slot);
            }
            Pattern::Tuple(pats) => {
                if let CgTy::Tuple(elems) = val.ty.clone() {
                    let lt = val.ty.llvm_name(self.opts.target);
                    for (i, p) in pats.iter().enumerate() {
                        if let Some(ety) = elems.get(i) {
                            let ev = self.load_agg_field(&lt, &val.reg, i, ety);
                            self.bind_runtime_pattern_inner(p, ev, fctx, saved, skip_consts);
                        }
                    }
                }
            }
            Pattern::Variant { path, args } => {
                let vname = path.last().map(|s| s.as_str()).unwrap_or("");
                match val.ty.clone() {
                    CgTy::Option(inner) => {
                        if vname == "Some" {
                            if let Some(p0) = args.first() {
                                let opt_ll = val.ty.llvm_name(self.opts.target);
                                let pv = self.load_agg_field(&opt_ll, &val.reg, 1, &inner);
                                self.bind_runtime_pattern_inner(p0, pv, fctx, saved, skip_consts);
                            }
                        }
                    }
                    CgTy::Result(ok, err) => {
                        if let Some(p0) = args.first() {
                            let res_ll = val.ty.llvm_name(self.opts.target);
                            if vname == "Ok" {
                                let pv = self.load_agg_field(&res_ll, &val.reg, 1, &ok);
                                self.bind_runtime_pattern_inner(p0, pv, fctx, saved, skip_consts);
                            } else if vname == "Err" {
                                let pv = self.load_agg_field(&res_ll, &val.reg, 2, &err);
                                self.bind_runtime_pattern_inner(p0, pv, fctx, saved, skip_consts);
                            }
                        }
                    }
                    CgTy::PayloadEnum(ename) => {
                        if !args.is_empty() {
                            if let Some((_, ftys)) = self
                                .payload_enums
                                .get(&ename)
                                .and_then(|l| l.variants.get(vname))
                                .cloned()
                            {
                                if !ftys.is_empty() {
                                    let tup_ty = CgTy::Tuple(ftys.clone());
                                    let tup_slot = self.alloc_agg(&tup_ty);
                                    let pgep = self.fresh_tmp();
                                    writeln!(
                                        self.body_ir,
                                        "  {pgep} = getelementptr inbounds %enum.{ename}, ptr {}, i32 0, i32 1",
                                        val.reg
                                    )
                                    .unwrap();
                                    self.emit_memcpy(&tup_slot.reg, &pgep, &tup_ty);
                                    let tup_ll = tup_ty.llvm_name(self.opts.target);
                                    for (idx, (p, fty)) in args.iter().zip(ftys.iter()).enumerate()
                                    {
                                        let fv =
                                            self.load_agg_field(&tup_ll, &tup_slot.reg, idx, fty);
                                        self.bind_runtime_pattern_inner(
                                            p,
                                            fv,
                                            fctx,
                                            saved,
                                            skip_consts,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Pattern::Or(_) | Pattern::Range { .. } => {}
        }
    }

    fn restore_pattern_bindings(
        fctx: &mut FnEmitCtx,
        saved: Vec<(String, Option<LocalSlot>)>,
    ) {
        for (name, old) in saved.into_iter().rev() {
            if let Some(s) = old {
                fctx.locals.insert(name, s);
            } else {
                fctx.locals.remove(&name);
            }
        }
    }

    fn emit_if(
        &mut self,
        cond: &IfCond,
        then_branch: &[Stmt],
        elsifs: &[(IfCond, Vec<Stmt>)],
        else_branch: Option<&[Stmt]>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let (ci1, binding_info) = match cond {
            IfCond::Expr(e) => {
                let prev = fctx.expected_ty.take();
                let cv = self.emit_expr(e, fctx);
                fctx.expected_ty = prev;
                (self.coerce_to_i1(&cv), None)
            }
            IfCond::Binding { pattern, value } => {
                let prev = fctx.expected_ty.take();
                let cv = self.emit_expr(value, fctx);
                fctx.expected_ty = prev;
                match cv.ty.clone() {
                    CgTy::Option(inner) => {
                        let ll = cv.ty.llvm_name(self.opts.target);
                        let tag = self.load_tag_i8(&ll, &cv.reg);
                        let cmp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {cmp} = icmp ne i8 {tag}, 0").unwrap();
                        (
                            Val { reg: cmp, ty: CgTy::I1 },
                            Some((pattern.clone(), cv, Some((*inner, ll)))),
                        )
                    }
                    CgTy::Result(ok, _) => {
                        let ll = cv.ty.llvm_name(self.opts.target);
                        let tag = self.load_tag_i8(&ll, &cv.reg);
                        let cmp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {cmp} = icmp ne i8 {tag}, 0").unwrap();
                        (
                            Val { reg: cmp, ty: CgTy::I1 },
                            Some((pattern.clone(), cv, Some((*ok, ll)))),
                        )
                    }
                    _ => (self.coerce_to_i1(&cv), Some((pattern.clone(), cv, None))),
                }
            }
        };

        let then_lbl = self.fresh_lbl("if_then");
        let else_lbl = self.fresh_lbl("if_else");
        let merge_lbl = self.fresh_lbl("if_merge");

        writeln!(
            self.body_ir,
            "  br i1 {}, label %{then_lbl}, label %{else_lbl}",
            ci1.reg
        )
        .unwrap();

        let (then_narrows, else_narrows) = match cond {
            IfCond::Expr(e) => (
                Self::extract_narrowings_when_true(e),
                Self::extract_narrowings_when_false(e),
            ),
            IfCond::Binding { .. } => (Vec::new(), Vec::new()),
        };

        // Emit `then`
        writeln!(self.body_ir, "{then_lbl}:").unwrap();
        fctx.terminated = false;
        let mut saved_binds = Vec::new();
        if let Some((pat, cv, wrapped)) = binding_info {
            let payload = if let Some((inner_ty, ll)) = wrapped {
                self.load_agg_field(&ll, &cv.reg, 1, &inner_ty)
            } else {
                cv
            };
            self.bind_runtime_pattern(&pat, payload, fctx, &mut saved_binds);
        }
        let then_narrow_saved = self.push_option_narrowings(&then_narrows, fctx);
        let mut then_val = self.emit_branch_stmts(then_branch, fctx);
        Self::pop_option_narrowings(then_narrow_saved, fctx);
        Self::restore_pattern_bindings(fctx, saved_binds);
        if let Some(exp) = fctx.expected_ty.clone() {
            if !matches!(exp, CgTy::Void) && !matches!(then_val.ty, CgTy::Void) {
                if matches!(exp, CgTy::Option(_) | CgTy::Result(_, _))
                    || matches!(then_val.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
                        && matches!(exp, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
                {
                    then_val = self.coerce_val(then_val, &exp);
                }
            }
        } else if matches!(then_val.ty, CgTy::DmString)
            && matches!(fctx.ret_ty, CgTy::DmStr | CgTy::DmBytes)
        {
            then_val = self.string_to_str(&then_val);
        } else if matches!(then_val.ty, CgTy::DmStr | CgTy::DmBytes)
            && matches!(fctx.ret_ty, CgTy::DmString)
        {
            then_val = self.coerce_val(then_val, &CgTy::DmString);
        }
        let then_term = fctx.terminated;
        let then_was_untyped_none =
            !then_term && matches!(&then_val.ty, CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Void));
        let took_then_flag = if then_was_untyped_none {
            let f = self.fresh_tmp();
            writeln!(self.entry_allocas, "  {f} = alloca i1").unwrap();
            writeln!(self.body_ir, "  store i1 true, ptr {f}").unwrap();
            Some(f)
        } else {
            None
        };
        let then_end_slot = if !then_term && !matches!(then_val.ty, CgTy::Void) && !then_was_untyped_none {
            Some(self.alloc_and_init_slot(&then_val))
        } else {
            None
        };
        if !then_term {
            writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();
        }

        // Emit `else` / `elsif`
        writeln!(self.body_ir, "{else_lbl}:").unwrap();
        fctx.terminated = false;
        let else_narrow_saved = self.push_option_narrowings(&else_narrows, fctx);
        let else_val = if !elsifs.is_empty() {
            let (ec, eb) = &elsifs[0];
            self.emit_if(ec, eb, &elsifs[1..], else_branch, fctx)
        } else if let Some(eb) = else_branch {
            self.emit_branch_stmts(eb, fctx)
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        };
        Self::pop_option_narrowings(else_narrow_saved, fctx);
        let else_term = fctx.terminated;
        let mut res_slot = then_end_slot;
        let mut upgraded_slot: Option<LocalSlot> = None;
        if !else_term {
            if let Some(ref flag) = took_then_flag {
                writeln!(self.body_ir, "  store i1 false, ptr {flag}").unwrap();
                let target_opt_ty = if matches!(else_val.ty, CgTy::Option(_)) {
                    else_val.ty.clone()
                } else if !matches!(else_val.ty, CgTy::Void) {
                    CgTy::Option(Box::new(else_val.ty.clone()))
                } else {
                    CgTy::Option(Box::new(CgTy::Void))
                };
                let c = self.coerce_val(else_val, &target_opt_ty);
                let s = self.alloc_and_init_slot(&c);
                upgraded_slot = Some(s);
            } else if let Some(ref slot) = res_slot {
                let c = self.coerce_val(else_val, &slot.ty);
                self.store_into_ptr(&slot.ptr, &c);
            } else if then_term && !matches!(else_val.ty, CgTy::Void) {
                let mut ev = else_val;
                if let Some(exp) = fctx.expected_ty.clone() {
                    if !matches!(exp, CgTy::Void)
                        && (matches!(exp, CgTy::Option(_) | CgTy::Result(_, _))
                            || matches!(ev.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
                                && matches!(exp, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes))
                    {
                        ev = self.coerce_val(ev, &exp);
                    }
                } else if matches!(ev.ty, CgTy::DmString)
                    && matches!(fctx.ret_ty, CgTy::DmStr | CgTy::DmBytes)
                {
                    ev = self.string_to_str(&ev);
                } else if matches!(ev.ty, CgTy::DmStr | CgTy::DmBytes)
                    && matches!(fctx.ret_ty, CgTy::DmString)
                {
                    ev = self.coerce_val(ev, &CgTy::DmString);
                }
                res_slot = Some(self.alloc_and_init_slot(&ev));
            }
            writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();
        }

        if then_term && else_term {
            fctx.terminated = true;
            return Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            };
        }

        fctx.terminated = false;
        writeln!(self.body_ir, "{merge_lbl}:").unwrap();
        // Post-guard narrowing: `if x == nil; return ...; end` or `if x == nil || y == nil; return; end`
        if elsifs.is_empty() {
            if then_term && !else_term {
                for vname in &else_narrows {
                    let _ = self.narrow_option_local(vname, fctx);
                }
            } else if else_term && !then_term {
                for vname in &then_narrows {
                    let _ = self.narrow_option_local(vname, fctx);
                }
            }
        }
        if let (Some(flag), Some(uslot)) = (took_then_flag, upgraded_slot) {
            let fv = self.fresh_tmp();
            let zero_lbl = self.fresh_lbl("if_zero_none");
            let done_lbl = self.fresh_lbl("if_done_none");
            writeln!(self.body_ir, "  {fv} = load i1, ptr {flag}").unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {fv}, label %{zero_lbl}, label %{done_lbl}"
            )
            .unwrap();
            writeln!(self.body_ir, "{zero_lbl}:").unwrap();
            let lt = uslot.ty.llvm_name(self.opts.target);
            writeln!(
                self.body_ir,
                "  store {lt} zeroinitializer, ptr {}",
                uslot.ptr
            )
            .unwrap();
            writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
            writeln!(self.body_ir, "{done_lbl}:").unwrap();
            return self.load_slot(&uslot);
        }
        if let Some(slot) = res_slot {
            self.load_slot(&slot)
        } else if then_was_untyped_none {
            self.zero_val(&CgTy::Option(Box::new(CgTy::Void)))
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        }
    }

    fn emit_branch_stmts(&mut self, stmts: &[Stmt], fctx: &mut FnEmitCtx) -> Val {
        let saved_narrowed = fctx.narrowed_option_origins.clone();
        let saved_narrowed_slots: Vec<(String, Option<LocalSlot>)> = fctx
            .locals
            .iter()
            .filter(|(_, s)| matches!(s.ty, CgTy::Option(_)))
            .map(|(k, v)| (k.clone(), Some(v.clone())))
            .collect();
        fctx.drop_scopes.push(Vec::new());
        let mut last = Val {
            reg: "0".to_string(),
            ty: CgTy::Void,
        };
        for (i, s) in stmts.iter().enumerate() {
            if fctx.terminated {
                break;
            }
            if i + 1 == stmts.len() {
                if let StmtKind::Expr(e) = &s.kind {
                    last = self.emit_expr(e, fctx);
                    self.mark_expr_escaped(e, fctx);
                    self.mark_ptr_moved(&last.reg, fctx);
                    continue;
                }
            }
            self.emit_stmt(s, fctx);
        }
        let branch_drops = fctx.drop_scopes.pop().unwrap_or_default();
        if !fctx.terminated {
            self.emit_drop_scope_vars(&branch_drops);
        }
        // Restore any Option locals narrowed strictly inside this branch so narrowing doesn't leak out
        for (k, orig) in saved_narrowed_slots {
            if !saved_narrowed.contains_key(&k) && fctx.narrowed_option_origins.contains_key(&k) {
                if let Some(s) = orig {
                    fctx.locals.insert(k.clone(), s);
                }
                fctx.narrowed_option_origins.remove(&k);
            }
        }
        last
    }

    // ==================== Structured Concurrency (`task_scope` on pthreads) ====================

    fn emit_task_scope(&mut self, blk: &Block, fctx: &mut FnEmitCtx) -> Val {
        fctx.task_scopes.push(Vec::new());
        fctx.drop_scopes.push(Vec::new());
        let saved_param = blk
            .params
            .first()
            .and_then(|p| fctx.locals.get(p).cloned().map(|s| (p.clone(), s)));
        if let Some(p) = blk.params.first() {
            fctx.locals.insert(
                p.clone(),
                LocalSlot {
                    ptr: "null".to_string(),
                    ty: CgTy::TaskScope,
                },
            );
        }
        let mut last = Val {
            reg: "0".to_string(),
            ty: CgTy::Void,
        };
        for (i, s) in blk.body.iter().enumerate() {
            if fctx.terminated {
                break;
            }
            if i + 1 == blk.body.len() {
                if let StmtKind::Expr(e) = &s.kind {
                    last = self.emit_expr(e, fctx);
                    self.mark_expr_escaped(e, fctx);
                    self.mark_ptr_moved(&last.reg, fctx);
                    continue;
                }
            }
            self.emit_stmt(s, fctx);
        }
        if let Some(p) = blk.params.first() {
            fctx.locals.remove(p);
        }
        if let Some((p, s)) = saved_param {
            fctx.locals.insert(p, s);
        }
        let tptr_slots = fctx.task_scopes.pop().unwrap_or_default();
        let scope_drops = fctx.drop_scopes.pop().unwrap_or_default();
        if !fctx.terminated {
            for slot in tptr_slots.iter().rev() {
                let t = self.fresh_tmp();
                writeln!(self.body_ir, "  {t} = load ptr, ptr {slot}").unwrap();
                writeln!(self.body_ir, "  call void @dm_task_join(ptr {t})").unwrap();
                writeln!(self.body_ir, "  store ptr null, ptr {slot}").unwrap();
            }
            self.emit_drop_scope_vars(&scope_drops);
        }
        last
    }

    fn emit_task_spawn(&mut self, blk: &Block, fctx: &mut FnEmitCtx) -> Val {
        let mut ref_names: HashSet<String> = HashSet::new();
        for s in &blk.body {
            Self::collect_stmt_idents(s, &mut ref_names);
        }
        let mut captures: Vec<(String, LocalSlot)> = ref_names
            .into_iter()
            .filter_map(|n| {
                let slot = fctx.locals.get(&n)?;
                if matches!(slot.ty, CgTy::TaskScope | CgTy::TaskHandle(_) | CgTy::Void) {
                    return None;
                }
                Some((n, slot.clone()))
            })
            .collect();
        captures.sort_by(|a, b| a.0.cmp(&b.0));

        let task_id = self.task_counter;
        self.task_counter += 1;
        let env_ty_name = format!("%task_env_{task_id}");
        let task_fn_name = format!("dm_task_{task_id}");

        let parent_body = std::mem::take(&mut self.body_ir);
        let parent_allocas = std::mem::take(&mut self.entry_allocas);

        let mut task_fctx = FnEmitCtx {
            fn_name: task_fn_name.clone(),
            llvm_name: task_fn_name.clone(),
            is_tail_recursive: false,
            is_verified: false,
            in_trusted_block: false,
            immutable_param_bounds: HashMap::new(),
            owner: None,
            ret_ty: CgTy::Void,
            ret_binding: "result".to_string(),
            locals: HashMap::new(),
            old_snapshots: HashMap::new(),
            contracts: Vec::new(),
            defers: Vec::new(),
            drop_scopes: vec![Vec::new()],
            task_scopes: Vec::new(),
            loop_stack: Vec::new(),
            yield_stack: Vec::new(),
            inline_ret_stack: Vec::new(),
            narrowed_option_origins: HashMap::new(),
            terminated: false,
            subst: fctx.subst.clone(),
            expected_ty: None,
        };

        for (i, (cname, slot)) in captures.iter().enumerate() {
            let gep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 {}",
                i + 1
            )
            .unwrap();
            task_fctx.locals.insert(
                cname.clone(),
                LocalSlot {
                    ptr: gep,
                    ty: slot.ty.clone(),
                },
            );
        }

        let mut res_val = Val {
            reg: "0".to_string(),
            ty: CgTy::Void,
        };
        for (i, s) in blk.body.iter().enumerate() {
            if task_fctx.terminated {
                break;
            }
            if i + 1 == blk.body.len() {
                if let StmtKind::Expr(e) = &s.kind {
                    res_val = self.emit_expr(e, &mut task_fctx);
                    self.mark_expr_escaped(e, &mut task_fctx);
                    self.mark_ptr_moved(&res_val.reg, &mut task_fctx);
                    continue;
                }
            }
            self.emit_stmt(s, &mut task_fctx);
        }
        let res_ty = res_val.ty.clone();
        if !task_fctx.terminated {
            if !matches!(res_ty, CgTy::Void) {
                let res_gep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {res_gep} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 0"
                )
                .unwrap();
                self.store_into_ptr(&res_gep, &res_val);
            }
            self.emit_auto_join_all_task_scopes(&task_fctx);
            self.emit_drop_all_scopes(&task_fctx);
            writeln!(self.body_ir, "  ret ptr null").unwrap();
        }

        let task_body = std::mem::replace(&mut self.body_ir, parent_body);
        let task_allocas = std::mem::replace(&mut self.entry_allocas, parent_allocas);

        let mut env_fields = vec![res_ty.llvm_slot_name(self.opts.target)];
        for (_, slot) in &captures {
            env_fields.push(slot.ty.llvm_slot_name(self.opts.target));
        }
        self.extra_types
            .push(format!("{env_ty_name} = type {{ {} }}", env_fields.join(", ")));

        writeln!(
            self.outlined_fns,
            "\ndefine internal ptr @{task_fn_name}(ptr %env) #0 {{"
        )
        .unwrap();
        writeln!(self.outlined_fns, "entry:").unwrap();
        self.outlined_fns.push_str(&task_allocas);
        self.outlined_fns.push_str(&task_body);
        writeln!(self.outlined_fns, "}}").unwrap();

        // Allocate stack env struct in parent and populate captured outer locals
        let env_ptr = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {env_ptr} = alloca {env_ty_name}").unwrap();
        writeln!(
            self.body_ir,
            "  store {env_ty_name} zeroinitializer, ptr {env_ptr}"
        )
        .unwrap();
        for (i, (_, slot)) in captures.iter().enumerate() {
            let cap_val = self.load_slot(slot);
            let cgep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {cgep} = getelementptr inbounds {env_ty_name}, ptr {env_ptr}, i32 0, i32 {}",
                i + 1
            )
            .unwrap();
            self.store_into_ptr(&cgep, &cap_val);
        }

        let tptr_slot = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {tptr_slot} = alloca ptr").unwrap();
        let spawned = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {spawned} = call ptr @dm_task_spawn(ptr @{task_fn_name}, ptr {env_ptr})"
        )
        .unwrap();
        writeln!(self.body_ir, "  store ptr {spawned}, ptr {tptr_slot}").unwrap();

        if let Some(scope) = fctx.task_scopes.last_mut() {
            scope.push(tptr_slot.clone());
        }

        let handle_ty = CgTy::TaskHandle(Box::new(res_ty));
        let handle = self.alloc_agg(&handle_ty);
        let h0 = self.fresh_tmp();
        let h1 = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {h0} = getelementptr inbounds {{ ptr, ptr }}, ptr {}, i32 0, i32 0",
            handle.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store ptr {tptr_slot}, ptr {h0}").unwrap();
        writeln!(
            self.body_ir,
            "  {h1} = getelementptr inbounds {{ ptr, ptr }}, ptr {}, i32 0, i32 1",
            handle.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  store ptr {env_ptr}, ptr {h1}").unwrap();
        handle
    }

    fn collect_stmt_idents(stmt: &Stmt, out: &mut HashSet<String>) {
        match &stmt.kind {
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
                Self::collect_expr_idents(e, out)
            }
            StmtKind::Assign { target, value, .. } => {
                match target {
                    AssignTarget::Expr(lhs) => Self::collect_expr_idents(lhs, out),
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            Self::collect_expr_idents(t, out);
                        }
                    }
                    AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                }
                Self::collect_expr_idents(value, out);
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    Self::collect_expr_idents(v, out);
                }
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    Self::collect_expr_idents(c, out);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    Self::collect_expr_idents(c, out);
                }
            }
            StmtKind::While { cond, body, .. } => {
                Self::collect_expr_idents(cond, out);
                for s in body {
                    Self::collect_stmt_idents(s, out);
                }
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                for s in body {
                    Self::collect_stmt_idents(s, out);
                }
            }
            StmtKind::For { iter, body, .. } => {
                Self::collect_expr_idents(iter, out);
                for s in body {
                    Self::collect_stmt_idents(s, out);
                }
            }
        }
    }

    fn collect_expr_idents(expr: &Expr, out: &mut HashSet<String>) {
        match &expr.kind {
            ExprKind::Ident(n) => {
                out.insert(n.clone());
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        Self::collect_expr_idents(e, out);
                    }
                }
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
                for e in es {
                    Self::collect_expr_idents(e, out);
                }
            }
            ExprKind::Unary { expr: inner, .. } => Self::collect_expr_idents(inner, out),
            ExprKind::Binary { left, right, .. } => {
                Self::collect_expr_idents(left, out);
                Self::collect_expr_idents(right, out);
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    Self::collect_expr_idents(s, out);
                }
                if let Some(e) = end {
                    Self::collect_expr_idents(e, out);
                }
            }
            ExprKind::Path { base, .. } | ExprKind::FieldAccess { base, .. } => {
                Self::collect_expr_idents(base, out);
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                Self::collect_expr_idents(callee, out);
                for a in args {
                    Self::collect_expr_idents(&a.value, out);
                }
                if let Some(b) = block {
                    for s in &b.body {
                        Self::collect_stmt_idents(s, out);
                    }
                }
            }
            ExprKind::Index { base, index } => {
                Self::collect_expr_idents(base, out);
                Self::collect_expr_idents(index, out);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        Self::collect_expr_idents(e, out)
                    }
                }
                for s in then_branch {
                    Self::collect_stmt_idents(s, out);
                }
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            Self::collect_expr_idents(e, out)
                        }
                    }
                    for s in b {
                        Self::collect_stmt_idents(s, out);
                    }
                }
                if let Some(eb) = else_branch {
                    for s in eb {
                        Self::collect_stmt_idents(s, out);
                    }
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                Self::collect_expr_idents(scrutinee, out);
                for a in arms {
                    for s in &a.body {
                        Self::collect_stmt_idents(s, out);
                    }
                }
            }
            ExprKind::OrControl { expr: inner, fallback } => {
                Self::collect_expr_idents(inner, out);
                match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                        Self::collect_expr_idents(e, out)
                    }
                    OrFallback::Block(stmts) => {
                        for s in stmts {
                            Self::collect_stmt_idents(s, out);
                        }
                    }
                    _ => {}
                }
            }
            ExprKind::Lambda {
                body, block_body, ..
            } => {
                Self::collect_expr_idents(body, out);
                if let Some(stmts) = block_body {
                    for s in stmts {
                        Self::collect_stmt_idents(s, out);
                    }
                }
            }
            ExprKind::TrustedBlock { body, .. } => {
                for s in body {
                    Self::collect_stmt_idents(s, out);
                }
            }
            ExprKind::Forall { domain, body, .. } => {
                Self::collect_expr_idents(domain, out);
                Self::collect_expr_idents(body, out);
            }
            ExprKind::StructUpdate { base, updates } => {
                Self::collect_expr_idents(base, out);
                for (_, e) in updates {
                    Self::collect_expr_idents(e, out);
                }
            }
            ExprKind::MapLit(entries) => {
                for (k, v) in entries {
                    Self::collect_expr_idents(k, out);
                    Self::collect_expr_idents(v, out);
                }
            }
            ExprKind::Yield(args) => {
                for a in args {
                    Self::collect_expr_idents(a, out);
                }
            }
            ExprKind::Spread(inner) => Self::collect_expr_idents(inner, out),
            _ => {}
        }
    }

    fn emit_match(&mut self, scrutinee: &Expr, arms: &[MatchArm], fctx: &mut FnEmitCtx) -> Val {
        let prev_exp = fctx.expected_ty.take();
        let has_opt_arm = arms.iter().any(|a| match &a.pattern {
            Pattern::Variant { path, .. } => {
                matches!(path.last().map(|s| s.as_str()), Some("Some" | "None"))
            }
            Pattern::Literal(e) => matches!(e.kind, ExprKind::Nil),
            _ => false,
        });
        let sv = if has_opt_arm {
            if let ExprKind::Ident(name) = &scrutinee.kind {
                if let Some(orig) = fctx.narrowed_option_origins.get(name).cloned() {
                    self.load_slot(&orig)
                } else {
                    self.emit_expr(scrutinee, fctx)
                }
            } else {
                self.emit_expr(scrutinee, fctx)
            }
        } else {
            self.emit_expr(scrutinee, fctx)
        };
        fctx.expected_ty = prev_exp;
        let merge_lbl = self.fresh_lbl("match_end");
        let mut res_slot: Option<LocalSlot> = None;
        let mut untyped_none_flag: Option<String> = None;

        // Hoist tag load ONCE before the arm loop for Option / Result / PayloadEnum
        let hoisted_tag_i8: Option<String> = match &sv.ty {
            CgTy::Option(_) | CgTy::Result(_, _) => {
                let ll = sv.ty.llvm_name(self.opts.target);
                Some(self.load_tag_i8(&ll, &sv.reg))
            }
            _ => None,
        };
        let hoisted_tag_i32: Option<String> = match &sv.ty {
            CgTy::PayloadEnum(ename) => {
                let tgep = self.fresh_tmp();
                let tag = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {tgep} = getelementptr inbounds %enum.{ename}, ptr {}, i32 0, i32 0",
                    sv.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  {tag} = load i32, ptr {tgep}").unwrap();
                Some(tag)
            }
            _ => None,
        };

        for (i, arm) in arms.iter().enumerate() {
            let arm_lbl = self.fresh_lbl(&format!("match_arm{i}"));
            let next_lbl = self.fresh_lbl(&format!("match_next{i}"));

            self.emit_pattern_match_check(
                &arm.pattern,
                &sv,
                hoisted_tag_i8.as_deref(),
                hoisted_tag_i32.as_deref(),
                &next_lbl,
                fctx,
            );
            writeln!(self.body_ir, "  br label %{arm_lbl}").unwrap();

            writeln!(self.body_ir, "{arm_lbl}:").unwrap();
            fctx.terminated = false;
            let mut saved_binds = Vec::new();
            self.bind_runtime_pattern_inner(&arm.pattern, sv.clone(), fctx, &mut saved_binds, true);

            let mut aval = self.emit_branch_stmts(&arm.body, fctx);
            Self::restore_pattern_bindings(fctx, saved_binds);
            if !fctx.terminated {
                if let Some(exp) = fctx.expected_ty.clone() {
                    if !matches!(exp, CgTy::Void) && !matches!(aval.ty, CgTy::Void) {
                        if matches!(exp, CgTy::Option(_) | CgTy::Result(_, _))
                            || matches!(aval.ty, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
                                && matches!(exp, CgTy::DmString | CgTy::DmStr | CgTy::DmBytes)
                        {
                            aval = self.coerce_val(aval, &exp);
                        }
                    }
                }
                let is_untyped_none =
                    matches!(&aval.ty, CgTy::Option(inner) if matches!(inner.as_ref(), CgTy::Void));
                if is_untyped_none && res_slot.is_none() {
                    let flag = untyped_none_flag.get_or_insert_with(|| {
                        let f = self.fresh_tmp();
                        writeln!(self.entry_allocas, "  {f} = alloca i1").unwrap();
                        writeln!(self.entry_allocas, "  store i1 false, ptr {f}").unwrap();
                        f
                    });
                    writeln!(self.body_ir, "  store i1 true, ptr {flag}").unwrap();
                } else if !matches!(aval.ty, CgTy::Void) {
                    if let Some(ref flag) = untyped_none_flag {
                        writeln!(self.body_ir, "  store i1 false, ptr {flag}").unwrap();
                    }
                    if res_slot.is_none() {
                        let target_ty = if untyped_none_flag.is_some()
                            && !matches!(aval.ty, CgTy::Option(_))
                        {
                            CgTy::Option(Box::new(aval.ty.clone()))
                        } else {
                            aval.ty.clone()
                        };
                        let c = self.coerce_val(aval, &target_ty);
                        res_slot = Some(self.alloc_and_init_slot(&c));
                    } else if let Some(ref rs) = res_slot {
                        let c = self.coerce_val(aval, &rs.ty);
                        self.store_into_ptr(&rs.ptr, &c);
                    }
                }
                writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();
            }
            fctx.terminated = false;
            writeln!(self.body_ir, "{next_lbl}:").unwrap();
        }

        writeln!(self.body_ir, "  br label %{merge_lbl}").unwrap();
        writeln!(self.body_ir, "{merge_lbl}:").unwrap();
        if let Some(rs) = res_slot {
            if let Some(flag) = untyped_none_flag {
                let fv = self.fresh_tmp();
                let zero_lbl = self.fresh_lbl("match_zero_none");
                let done_lbl = self.fresh_lbl("match_done_none");
                writeln!(self.body_ir, "  {fv} = load i1, ptr {flag}").unwrap();
                writeln!(
                    self.body_ir,
                    "  br i1 {fv}, label %{zero_lbl}, label %{done_lbl}"
                )
                .unwrap();
                writeln!(self.body_ir, "{zero_lbl}:").unwrap();
                let lt = rs.ty.llvm_name(self.opts.target);
                writeln!(self.body_ir, "  store {lt} zeroinitializer, ptr {}", rs.ptr).unwrap();
                writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
                writeln!(self.body_ir, "{done_lbl}:").unwrap();
            }
            self.load_slot(&rs)
        } else if untyped_none_flag.is_some() {
            self.zero_val(&CgTy::Option(Box::new(CgTy::Void)))
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        }
    }

    /// Recursively checks whether `val` matches `pat`. On mismatch, branches to `fail_lbl`;
    /// on match, falls through in a live basic block.
    #[allow(clippy::too_many_arguments)]
    fn emit_pattern_match_check(
        &mut self,
        pat: &Pattern,
        val: &Val,
        hoisted_tag_i8: Option<&str>,
        hoisted_tag_i32: Option<&str>,
        fail_lbl: &str,
        fctx: &mut FnEmitCtx,
    ) {
        match pat {
            Pattern::Wildcard => {}
            Pattern::Ident(name) => {
                if let Some(cv) = self.emit_const_ident_val(name, fctx) {
                    let ok_lbl = self.fresh_lbl("pat_const_ok");
                    let cmp = self.emit_val_eq(val.clone(), cv, fctx);
                    writeln!(
                        self.body_ir,
                        "  br i1 {}, label %{ok_lbl}, label %{fail_lbl}",
                        cmp.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                }
            }
            Pattern::Literal(le) => {
                let ok_lbl = self.fresh_lbl("pat_ok");
                if matches!(le.kind, ExprKind::Nil) {
                    if let CgTy::Option(_) = &val.ty {
                        let tag = if let Some(t) = hoisted_tag_i8 {
                            t.to_string()
                        } else {
                            let ll = val.ty.llvm_name(self.opts.target);
                            self.load_tag_i8(&ll, &val.reg)
                        };
                        let cmp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {cmp} = icmp eq i8 {tag}, 0").unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {cmp}, label %{ok_lbl}, label %{fail_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    } else {
                        writeln!(self.body_ir, "  br label %{fail_lbl}").unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    }
                } else {
                    let lv = self.emit_expr(le, fctx);
                    let cmp = self.emit_val_eq(val.clone(), lv, fctx);
                    writeln!(
                        self.body_ir,
                        "  br i1 {}, label %{ok_lbl}, label %{fail_lbl}",
                        cmp.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                }
            }
            Pattern::Range {
                start,
                end,
                inclusive,
            } => {
                let ok_lbl = self.fresh_lbl("pat_rng_ok");
                self.emit_pattern_range_branch(
                    val, start, end, *inclusive, &ok_lbl, fail_lbl, fctx,
                );
                writeln!(self.body_ir, "{ok_lbl}:").unwrap();
            }
            Pattern::Tuple(subpats) => {
                if let CgTy::Tuple(elems) = val.ty.clone() {
                    let lt = val.ty.llvm_name(self.opts.target);
                    for (idx, (sp, ety)) in subpats.iter().zip(elems.iter()).enumerate() {
                        if !self.pattern_needs_match_check(sp) {
                            continue;
                        }
                        let ev = self.load_agg_field(&lt, &val.reg, idx, ety);
                        self.emit_pattern_match_check(sp, &ev, None, None, fail_lbl, fctx);
                    }
                }
            }
            Pattern::Variant { path, args } => {
                let vname = path.last().map(|s| s.as_str()).unwrap_or("");
                if path.len() == 1 && args.is_empty() {
                    let is_ty_variant = match &val.ty {
                        CgTy::Option(_) => vname == "None",
                        CgTy::Result(_, _) => matches!(vname, "Ok" | "Err"),
                        CgTy::Enum(ename) => {
                            self.enums.get(ename).is_some_and(|m| m.contains_key(vname))
                        }
                        CgTy::PayloadEnum(ename) => self
                            .payload_enums
                            .get(ename)
                            .is_some_and(|l| l.variants.contains_key(vname)),
                        _ => false,
                    };
                    if !is_ty_variant {
                        if let Some(cv) = self.emit_const_ident_val(vname, fctx) {
                            let ok_lbl = self.fresh_lbl("pat_const_ok");
                            let cmp = self.emit_val_eq(val.clone(), cv, fctx);
                            writeln!(
                                self.body_ir,
                                "  br i1 {}, label %{ok_lbl}, label %{fail_lbl}",
                                cmp.reg
                            )
                            .unwrap();
                            writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                            return;
                        }
                    }
                }
                match val.ty.clone() {
                    CgTy::Option(inner) => {
                        let tag = if let Some(t) = hoisted_tag_i8 {
                            t.to_string()
                        } else {
                            let ll = val.ty.llvm_name(self.opts.target);
                            self.load_tag_i8(&ll, &val.reg)
                        };
                        let expected_tag = if vname == "Some" { 1 } else { 0 };
                        let ok_lbl = self.fresh_lbl("pat_opt_ok");
                        let cmp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {cmp} = icmp eq i8 {tag}, {expected_tag}")
                            .unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {cmp}, label %{ok_lbl}, label %{fail_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                        if vname == "Some" {
                            if let Some(p0) = args.first() {
                                if self.pattern_needs_match_check(p0) {
                                    let opt_ll = val.ty.llvm_name(self.opts.target);
                                    let pv = self.load_agg_field(&opt_ll, &val.reg, 1, &inner);
                                    self.emit_pattern_match_check(
                                        p0, &pv, None, None, fail_lbl, fctx,
                                    );
                                }
                            }
                        }
                    }
                    CgTy::Result(ok, err) => {
                        let tag = if let Some(t) = hoisted_tag_i8 {
                            t.to_string()
                        } else {
                            let ll = val.ty.llvm_name(self.opts.target);
                            self.load_tag_i8(&ll, &val.reg)
                        };
                        let expected_tag = if vname == "Ok" { 1 } else { 0 };
                        let ok_lbl = self.fresh_lbl("pat_res_ok");
                        let cmp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {cmp} = icmp eq i8 {tag}, {expected_tag}")
                            .unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {cmp}, label %{ok_lbl}, label %{fail_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                        if let Some(p0) = args.first() {
                            if self.pattern_needs_match_check(p0) {
                                let res_ll = val.ty.llvm_name(self.opts.target);
                                let pv = if vname == "Ok" {
                                    self.load_agg_field(&res_ll, &val.reg, 1, &ok)
                                } else {
                                    self.load_agg_field(&res_ll, &val.reg, 2, &err)
                                };
                                self.emit_pattern_match_check(p0, &pv, None, None, fail_lbl, fctx);
                            }
                        }
                    }
                    CgTy::PayloadEnum(ename) => {
                        let (vtag, ftys) = self
                            .payload_enums
                            .get(&ename)
                            .and_then(|l| l.variants.get(vname))
                            .cloned()
                            .unwrap_or((0, Vec::new()));
                        let tag = if let Some(t) = hoisted_tag_i32 {
                            t.to_string()
                        } else {
                            let tgep = self.fresh_tmp();
                            let t = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {tgep} = getelementptr inbounds %enum.{ename}, ptr {}, i32 0, i32 0",
                                val.reg
                            )
                            .unwrap();
                            writeln!(self.body_ir, "  {t} = load i32, ptr {tgep}").unwrap();
                            t
                        };
                        let ok_lbl = self.fresh_lbl("pat_pe_ok");
                        let cmp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {cmp} = icmp eq i32 {tag}, {vtag}").unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {cmp}, label %{ok_lbl}, label %{fail_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                        let needs_nested = args
                            .iter()
                            .any(|p| self.pattern_needs_match_check(p));
                        if needs_nested && !ftys.is_empty() {
                            let tup_ty = CgTy::Tuple(ftys.clone());
                            let tup_slot = self.alloc_agg(&tup_ty);
                            let pgep = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {pgep} = getelementptr inbounds %enum.{ename}, ptr {}, i32 0, i32 1",
                                val.reg
                            )
                            .unwrap();
                            self.emit_memcpy(&tup_slot.reg, &pgep, &tup_ty);
                            let tup_ll = tup_ty.llvm_name(self.opts.target);
                            for (idx, (sp, fty)) in args.iter().zip(ftys.iter()).enumerate() {
                                if !self.pattern_needs_match_check(sp) {
                                    continue;
                                }
                                let fv = self.load_agg_field(&tup_ll, &tup_slot.reg, idx, fty);
                                self.emit_pattern_match_check(sp, &fv, None, None, fail_lbl, fctx);
                            }
                        }
                    }
                    CgTy::Enum(ename) => {
                        let tag = self
                            .enums
                            .get(&ename)
                            .and_then(|m| m.get(vname))
                            .copied()
                            .unwrap_or(0);
                        let ok_lbl = self.fresh_lbl("pat_en_ok");
                        let cmp = self.fresh_tmp();
                        writeln!(self.body_ir, "  {cmp} = icmp eq i32 {}, {tag}", val.reg).unwrap();
                        writeln!(
                            self.body_ir,
                            "  br i1 {cmp}, label %{ok_lbl}, label %{fail_lbl}"
                        )
                        .unwrap();
                        writeln!(self.body_ir, "{ok_lbl}:").unwrap();
                    }
                    _ => {}
                }
            }
            Pattern::Or(pats) => {
                let ok_lbl = self.fresh_lbl("pat_or_ok");
                if pats.is_empty() {
                    writeln!(self.body_ir, "  br label %{fail_lbl}").unwrap();
                } else {
                    for (idx, subpat) in pats.iter().enumerate() {
                        let sub_fail = if idx + 1 == pats.len() {
                            fail_lbl.to_string()
                        } else {
                            self.fresh_lbl("pat_or_next")
                        };
                        self.emit_pattern_match_check(
                            subpat,
                            val,
                            hoisted_tag_i8,
                            hoisted_tag_i32,
                            &sub_fail,
                            fctx,
                        );
                        writeln!(self.body_ir, "  br label %{ok_lbl}").unwrap();
                        if idx + 1 < pats.len() {
                            writeln!(self.body_ir, "{sub_fail}:").unwrap();
                        }
                    }
                }
                writeln!(self.body_ir, "{ok_lbl}:").unwrap();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_pattern_range_branch(
        &mut self,
        sv: &Val,
        start: &Expr,
        end: &Expr,
        inclusive: bool,
        arm_lbl: &str,
        next_lbl: &str,
        fctx: &mut FnEmitCtx,
    ) {
        let lo = self.emit_expr(start, fctx);
        let hi = self.emit_expr(end, fctx);
        let c1 = self.emit_binop(BinOp::Ge, sv.clone(), lo);
        let c2 = self.emit_binop(if inclusive { BinOp::Le } else { BinOp::Lt }, sv.clone(), hi);
        let both = self.emit_binop(BinOp::And, c1, c2);
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{arm_lbl}, label %{next_lbl}",
            both.reg
        )
        .unwrap();
    }

    // ==================== Coercions ====================

    fn coerce_to_i1(&mut self, v: &Val) -> Val {
        if matches!(v.ty, CgTy::I1) {
            return v.clone();
        }
        if matches!(v.ty, CgTy::Void) {
            return Val {
                reg: "false".to_string(),
                ty: CgTy::I1,
            };
        }
        if matches!(v.ty, CgTy::Option(_) | CgTy::Result(_, _)) {
            let ll = v.ty.llvm_name(self.opts.target);
            let tag = self.load_tag_i8(&ll, &v.reg);
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = icmp ne i8 {tag}, 0").unwrap();
            return Val { reg: t, ty: CgTy::I1 };
        }
        let t = self.fresh_tmp();
        if matches!(v.ty, CgTy::RawPtr | CgTy::DmRegion) {
            writeln!(self.body_ir, "  {t} = icmp ne ptr {}, null", v.reg).unwrap();
        } else if v.ty.is_float() {
            let lt = v.ty.llvm_name(self.opts.target);
            writeln!(self.body_ir, "  {t} = fcmp one {lt} {}, 0.0", v.reg).unwrap();
        } else {
            let lt = v.ty.llvm_name(self.opts.target);
            writeln!(self.body_ir, "  {t} = icmp ne {lt} {}, 0", v.reg).unwrap();
        }
        Val { reg: t, ty: CgTy::I1 }
    }

    fn coerce_size(&mut self, v: Val) -> Val {
        if self.opts.target.is_64bit() {
            self.coerce_val(v, &CgTy::U64)
        } else {
            self.coerce_val(v, &CgTy::U32)
        }
    }

    fn from_size_val(&mut self, reg: String) -> Val {
        if self.opts.target.is_64bit() {
            Val { reg, ty: CgTy::U64 }
        } else {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = zext i32 {reg} to i64").unwrap();
            Val { reg: t, ty: CgTy::U64 }
        }
    }

    fn coerce_val(&mut self, v: Val, target: &CgTy) -> Val {
        if &v.ty == target {
            return v;
        }
        // FixedArray length coercion: copy min(m, n) elements into zero-initialized target
        if let (CgTy::FixedArray(src_elem, m), CgTy::FixedArray(dst_elem, n)) =
            (v.ty.clone(), target)
        {
            let out = self.zero_val(target);
            let copy_elems = m.min(*n);
            if src_elem.as_ref() == dst_elem.as_ref() && copy_elems > 0 {
                let bytes = copy_elems
                    * dst_elem.slot_size(self.opts.target, &self.structs, &self.payload_enums);
                let sz = self.opts.target.size_ty();
                writeln!(
                    self.body_ir,
                    "  call void @llvm.memcpy.p0.p0.{sz}(ptr {}, ptr {}, {sz} {bytes}, i1 false)",
                    out.reg, v.reg
                )
                .unwrap();
            }
            return out;
        }
        // Option coercions: Option(A) -> Option(B), and T -> Option(T)
        if let CgTy::Option(dst_inner) = target {
            if let CgTy::Option(src_inner) = v.ty.clone() {
                let out = self.zero_val(target);
                if matches!(src_inner.as_ref(), CgTy::Void) {
                    return out;
                }
                let src_ll = v.ty.llvm_name(self.opts.target);
                let dst_ll = target.llvm_name(self.opts.target);
                let tag = self.load_tag_i8(&src_ll, &v.reg);
                let is_some = self.fresh_tmp();
                writeln!(self.body_ir, "  {is_some} = icmp ne i8 {tag}, 0").unwrap();
                let s_lbl = self.fresh_lbl("opt_cast_some");
                let e_lbl = self.fresh_lbl("opt_cast_end");
                writeln!(
                    self.body_ir,
                    "  br i1 {is_some}, label %{s_lbl}, label %{e_lbl}"
                )
                .unwrap();
                writeln!(self.body_ir, "{s_lbl}:").unwrap();
                let tgep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {tgep} = getelementptr inbounds {dst_ll}, ptr {}, i32 0, i32 0",
                    out.reg
                )
                .unwrap();
                writeln!(self.body_ir, "  store i8 1, ptr {tgep}").unwrap();
                if !matches!(dst_inner.as_ref(), CgTy::Void) {
                    let pv = self.load_agg_field(&src_ll, &v.reg, 1, &src_inner);
                    let cpv = self.coerce_val(pv, dst_inner);
                    let vgep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {vgep} = getelementptr inbounds {dst_ll}, ptr {}, i32 0, i32 1",
                        out.reg
                    )
                    .unwrap();
                    self.store_into_ptr(&vgep, &cpv);
                }
                writeln!(self.body_ir, "  br label %{e_lbl}").unwrap();
                writeln!(self.body_ir, "{e_lbl}:").unwrap();
                return out;
            } else {
                let cv = self.coerce_val(v, dst_inner);
                return self.make_some(cv);
            }
        }
        // Result coercions: Result(Ok1, Err1) -> Result(Ok2, Err2)
        if let (CgTy::Result(src_ok, src_err), CgTy::Result(dst_ok, dst_err)) =
            (v.ty.clone(), target)
        {
            let out = self.zero_val(target);
            let src_ll = v.ty.llvm_name(self.opts.target);
            let dst_ll = target.llvm_name(self.opts.target);
            let tag = self.load_tag_i8(&src_ll, &v.reg);
            let is_ok = self.fresh_tmp();
            writeln!(self.body_ir, "  {is_ok} = icmp ne i8 {tag}, 0").unwrap();
            let ok_lbl = self.fresh_lbl("res_cast_ok");
            let err_lbl = self.fresh_lbl("res_cast_err");
            let end_lbl = self.fresh_lbl("res_cast_end");
            writeln!(
                self.body_ir,
                "  br i1 {is_ok}, label %{ok_lbl}, label %{err_lbl}"
            )
            .unwrap();

            writeln!(self.body_ir, "{ok_lbl}:").unwrap();
            let tgep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {tgep} = getelementptr inbounds {dst_ll}, ptr {}, i32 0, i32 0",
                out.reg
            )
            .unwrap();
            writeln!(self.body_ir, "  store i8 1, ptr {tgep}").unwrap();
            if !matches!(src_ok.as_ref(), CgTy::Void) && !matches!(dst_ok.as_ref(), CgTy::Void) {
                let pv = self.load_agg_field(&src_ll, &v.reg, 1, &src_ok);
                let cpv = self.coerce_val(pv, dst_ok);
                let vgep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {vgep} = getelementptr inbounds {dst_ll}, ptr {}, i32 0, i32 1",
                    out.reg
                )
                .unwrap();
                self.store_into_ptr(&vgep, &cpv);
            }
            writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();

            writeln!(self.body_ir, "{err_lbl}:").unwrap();
            if !matches!(src_err.as_ref(), CgTy::Void) && !matches!(dst_err.as_ref(), CgTy::Void) {
                let ev = self.load_agg_field(&src_ll, &v.reg, 2, &src_err);
                let cev = self.coerce_val(ev, dst_err);
                let egep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {egep} = getelementptr inbounds {dst_ll}, ptr {}, i32 0, i32 2",
                    out.reg
                )
                .unwrap();
                self.store_into_ptr(&egep, &cev);
            }
            writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();

            writeln!(self.body_ir, "{end_lbl}:").unwrap();
            return out;
        }
        // Float width conversion (F32 <-> F64)
        if v.ty.is_float() && target.is_float() {
            let t = self.fresh_tmp();
            let op = if matches!(target, CgTy::F64) {
                "fpext"
            } else {
                "fptrunc"
            };
            writeln!(
                self.body_ir,
                "  {t} = {op} {} {} to {}",
                v.ty.llvm_name(self.opts.target),
                v.reg,
                target.llvm_name(self.opts.target)
            )
            .unwrap();
            return Val {
                reg: t,
                ty: target.clone(),
            };
        }
        // Function pointer <-> RawPtr / compatible Fn coercion (all are LLVM `ptr`)
        if matches!(v.ty, CgTy::Fn { .. } | CgTy::RawPtr)
            && matches!(target, CgTy::Fn { .. } | CgTy::RawPtr)
        {
            return Val {
                reg: v.reg,
                ty: target.clone(),
            };
        }
        // Automatic String / Str / Bytes -> RawPtr coercion for C FFI!
        if matches!(target, CgTy::RawPtr) {
            match v.ty {
                CgTy::DmString => {
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {t} = call ptr @dm_string_as_cstr(ptr {})",
                        v.reg
                    )
                    .unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::RawPtr,
                    };
                }
                CgTy::DmStr | CgTy::DmBytes => {
                    let gep = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 0",
                        v.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {t} = load ptr, ptr {gep}").unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::RawPtr,
                    };
                }
                CgTy::DmStringBuf => {
                    let sv = self.string_to_str(&v);
                    let gep = self.fresh_tmp();
                    let t = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {gep} = getelementptr inbounds %DmStr, ptr {}, i32 0, i32 0",
                        sv.reg
                    )
                    .unwrap();
                    writeln!(self.body_ir, "  {t} = load ptr, ptr {gep}").unwrap();
                    return Val {
                        reg: t,
                        ty: CgTy::RawPtr,
                    };
                }
                _ => {}
            }
        }
        // Automatic String / StringBuf -> Str coercion!
        if matches!(target, CgTy::DmStr | CgTy::DmBytes)
            && matches!(v.ty, CgTy::DmString | CgTy::DmStringBuf | CgTy::DmStr | CgTy::DmBytes)
        {
            let sv = self.string_to_str(&v);
            return Val {
                reg: sv.reg,
                ty: target.clone(),
            };
        }
        // Str / Bytes -> String conversion when unifying branches
        if matches!(target, CgTy::DmString) && matches!(v.ty, CgTy::DmStr | CgTy::DmBytes) {
            let out = self.alloc_agg(&CgTy::DmString);
            writeln!(
                self.body_ir,
                "  call void @dm_rt_str_to_string(ptr {}, ptr {})",
                out.reg, v.reg
            )
            .unwrap();
            return out;
        }
        // Int <-> Float
        if v.ty.is_int() && target.is_float() {
            let t = self.fresh_tmp();
            let op = if v.ty.is_unsigned() { "uitofp" } else { "sitofp" };
            writeln!(
                self.body_ir,
                "  {t} = {op} {} {} to {}",
                v.ty.llvm_name(self.opts.target),
                v.reg,
                target.llvm_name(self.opts.target)
            )
            .unwrap();
            return Val {
                reg: t,
                ty: target.clone(),
            };
        }
        if v.ty.is_float() && target.is_int() {
            let t = self.fresh_tmp();
            let op = if target.is_unsigned() { "fptoui" } else { "fptosi" };
            writeln!(
                self.body_ir,
                "  {t} = {op} {} {} to {}",
                v.ty.llvm_name(self.opts.target),
                v.reg,
                target.llvm_name(self.opts.target)
            )
            .unwrap();
            return Val {
                reg: t,
                ty: target.clone(),
            };
        }
        // Int width conversion
        if v.ty.is_int() && target.is_int() {
            let src_b = v.ty.int_bits();
            let dst_b = target.int_bits();
            if src_b == dst_b {
                return Val {
                    reg: v.reg,
                    ty: target.clone(),
                };
            }
            let t = self.fresh_tmp();
            let op = if dst_b < src_b {
                "trunc"
            } else if v.ty.is_unsigned() || src_b == 1 {
                "zext"
            } else {
                "sext"
            };
            writeln!(
                self.body_ir,
                "  {t} = {op} {} {} to {}",
                v.ty.llvm_name(self.opts.target),
                v.reg,
                target.llvm_name(self.opts.target)
            )
            .unwrap();
            return Val {
                reg: t,
                ty: target.clone(),
            };
        }
        v
    }
}

#[derive(Debug, Clone)]
struct DropVar {
    name: String,
    ptr: String,
    ty: CgTy,
    flag_ptr: String,
}

#[derive(Debug, Clone)]
struct InlineRetFrame {
    end_lbl: String,
    res_slot: Option<LocalSlot>,
    ret_ty: CgTy,
    base_drop_depth: usize,
}

#[derive(Debug, Clone)]
struct YieldTarget {
    block: Block,
    caller_locals: HashMap<String, LocalSlot>,
    caller_narrowed: HashMap<String, LocalSlot>,
    caller_owner: Option<String>,
    caller_subst: HashMap<String, CgTy>,
    caller_mod: String,
    caller_loop_stack: Vec<(String, usize, String, usize)>,
    caller_inline_ret_stack: Vec<InlineRetFrame>,
}

struct FnEmitCtx {
    fn_name: String,
    llvm_name: String,
    is_tail_recursive: bool,
    is_verified: bool,
    in_trusted_block: bool,
    immutable_param_bounds: HashMap<String, IntRangeBound>,
    owner: Option<String>,
    ret_ty: CgTy,
    ret_binding: String,
    locals: HashMap<String, LocalSlot>,
    old_snapshots: HashMap<String, Val>,
    contracts: Vec<ContractClause>,
    defers: Vec<Vec<Stmt>>,
    drop_scopes: Vec<Vec<DropVar>>,
    task_scopes: Vec<Vec<String>>,
    loop_stack: Vec<(String, usize, String, usize)>, // (break_lbl, break_drop_depth, cont_lbl, cont_drop_depth)
    yield_stack: Vec<YieldTarget>,
    inline_ret_stack: Vec<InlineRetFrame>,
    narrowed_option_origins: HashMap<String, LocalSlot>,
    terminated: bool,
    subst: HashMap<String, CgTy>,
    expected_ty: Option<CgTy>,
}

fn sanitize_sym(name: &str) -> String {
    name.replace('!', "_bang").replace('?', "_q")
}

fn parse_int_literal(raw: &str) -> Option<i64> {
    let cleaned = raw
        .split('_')
        .take_while(|part| {
            part.chars()
                .all(|c| c.is_ascii_hexdigit() || matches!(c, 'x' | 'X' | 'b' | 'B' | 'o' | 'O'))
        })
        .collect::<String>();
    if let Some(hex) = cleaned.strip_prefix("0x").or_else(|| cleaned.strip_prefix("0X")) {
        i64::from_str_radix(hex, 16)
            .or_else(|_| u64::from_str_radix(hex, 16).map(|u| u as i64))
            .ok()
    } else if let Some(bin) = cleaned.strip_prefix("0b").or_else(|| cleaned.strip_prefix("0B")) {
        i64::from_str_radix(bin, 2)
            .or_else(|_| u64::from_str_radix(bin, 2).map(|u| u as i64))
            .ok()
    } else if let Some(oct) = cleaned.strip_prefix("0o").or_else(|| cleaned.strip_prefix("0O")) {
        i64::from_str_radix(oct, 8)
            .or_else(|_| u64::from_str_radix(oct, 8).map(|u| u as i64))
            .ok()
    } else {
        cleaned
            .parse::<i64>()
            .or_else(|_| cleaned.parse::<u64>().map(|u| u as i64))
            .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use demantoid_typeck::check_str;

    static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn compiles_and_runs_native_x86_64_binary_with_contracts_and_strings() {
        let src = r#"
module NativeTest

verified total def add_positive(a: Int64, b: Int64) -> res: Int64
  requires a > 0 && b > 0
  ensures  res == a + b
  a + b
end

def main -> Int64
  name = "  Demantoid  "
  clean = name.trim
  total = add_positive(20, 22)
  puts "Hello #{clean}! total=#{total}"
  0
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let rt_path = resolve_rust_runtime_lib(Some(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        ))
        .expect("demantoid-rt staticlib must be resolvable or buildable");
        let bin_path = std::env::temp_dir().join(format!("dm_test_bin_{}", std::process::id()));
        compile_to_native(&checked, &CodegenOptions::default(), &rt_path, &bin_path, None, None)
            .expect("native x86-64 compilation should succeed");

        let run = Command::new(&bin_path).output().expect("execute binary");
        let _ = std::fs::remove_file(&bin_path);
        assert!(run.status.success());
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            "Hello Demantoid! total=42"
        );
    }

    #[test]
    fn cross_compiles_llvm_ir_to_x86_arm32_and_arm64_assembly() {
        let src = r#"
module CrossTarget
  no_alloc

verified total def clamp(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures  res >= lo && res <= hi
  if x < lo
    lo
  else
    if x > hi then hi else x end
  end
end
"#;
        let checked = check_str(src).expect("typecheck ok");
        let rt_path = resolve_rust_runtime_lib(Some(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        ))
        .expect("demantoid-rt staticlib must be resolvable or buildable");

        for arch in [
            TargetArch::X86_64,
            TargetArch::X86,
            TargetArch::Arm64,
            TargetArch::Arm32,
            TargetArch::Riscv64,
            TargetArch::Wasm32,
        ] {
            let asm_path = std::env::temp_dir()
                .join(format!("dm_cross_{:?}_{}.s", arch, std::process::id()));
            let opts = CodegenOptions {
                runtime_contracts: false,
                ..CodegenOptions::for_level(OptLevel::O2, arch)
            };
            compile_to_native(&checked, &opts, &rt_path, &asm_path, None, Some(&asm_path))
                .unwrap_or_else(|e| panic!("cross-compile failed for {arch:?}: {e:?}"));
            let asm = std::fs::read_to_string(&asm_path).unwrap();
            let _ = std::fs::remove_file(&asm_path);
            assert!(
                asm.contains("dm_fn_clamp"),
                "assembly for {arch:?} missing function symbol"
            );
        }
    }

    #[test]
    fn parses_high_bit_hex_bin_and_decimal_literals() {
        assert_eq!(
            parse_int_literal("0xcbf29ce484222325_u64").map(|v| v as u64),
            Some(0xcbf29ce484222325_u64)
        );
        assert_eq!(
            parse_int_literal("0x9e3779b97f4a7c15_u64").map(|v| v as u64),
            Some(0x9e3779b97f4a7c15_u64)
        );
        assert_eq!(
            parse_int_literal("0x8000_0000_0000_0000_u64").map(|v| v as u64),
            Some(0x8000_0000_0000_0000_u64)
        );
        assert_eq!(
            parse_int_literal("0xFFFFFFFFFFFFFFFF_u64").map(|v| v as u64),
            Some(u64::MAX)
        );
        assert_eq!(
            parse_int_literal(
                "0b1000000000000000000000000000000000000000000000000000000000000001_u64"
            )
            .map(|v| v as u64),
            Some(0x8000_0000_0000_0001_u64)
        );
        assert_eq!(
            parse_int_literal("18446744073709551615_u64").map(|v| v as u64),
            Some(u64::MAX)
        );
    }

    #[test]
    fn compiles_and_runs_all_section2_builtins_and_bugfixes() {
        let tmp_file = std::env::temp_dir().join(format!(
            "dm_sec2_io_{}_{}.txt",
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let tmp_file_str = tmp_file.to_string_lossy().replace('\\', "/");

        let src = format!(
            r#"
module Section2BuiltinsTest

def main -> Int64
  # 1. High-bit hex literals (FNV-1a & SplitMix64 constants)
  fnv: UInt64 = 0xcbf29ce484222325_u64
  sm64: UInt64 = 0x9e3779b97f4a7c15_u64
  assert(fnv != 0_u64)
  assert(sm64 != 0_u64)
  assert((fnv >> 63_u64) == 1_u64)
  assert((sm64 >> 63_u64) == 1_u64)

  # 2. Math.* Float64 ops + Float64 instance methods + fmt_f64
  assert(Math.sqrt(9.0) == 3.0)
  assert(Math.abs(Math.cbrt(27.0) - 3.0) < 0.000001)
  assert(Math.cbrt(8.0) == 2.0)
  assert(Math.pow(2.0, 10.0) == 1024.0)
  assert(Math.floor(3.9) == 3.0)
  assert(Math.ceil(3.1) == 4.0)
  assert(Math.round(3.6) == 4.0)
  assert(Math.abs(-5.5) == 5.5)
  assert(Math.fmod(7.5, 2.0) == 1.5)
  assert(Math.exp(0.0) == 1.0)
  assert(Math.ln(1.0) == 0.0)
  assert(Math.log2(8.0) == 3.0)
  assert(Math.log10(1000.0) == 3.0)
  assert(Math.sin(0.0) == 0.0)
  assert(Math.cos(0.0) == 1.0)
  assert(Math.tan(0.0) == 0.0)
  assert(Math.atan2(0.0, 1.0) == 0.0)
  assert(!Math.nan?(1.5))
  assert(Math.finite?(1.5))
  assert(Math.fmt_f64(3.14159, 2) == "3.14")

  neg_f: Float64 = -4.25
  assert(neg_f.abs == 4.25)
  assert(neg_f.floor == -5.0)
  assert(neg_f.ceil == -4.0)
  assert((3.6).round == 4.0)
  assert((16.0).sqrt == 4.0)
  assert((42.9).to_i64 == 42)

  # 3. Bits.* hardware ops (including 0-safe clz/ctz)
  assert(Bits.popcount(0xF0F0_u64) == 8_u64)
  assert(Bits.popcount(0_u64) == 0_u64)
  assert(Bits.clz(0_u64) == 64_u64)
  assert(Bits.ctz(0_u64) == 64_u64)
  assert(Bits.clz(0x8000000000000000_u64) == 0_u64)
  assert(Bits.ctz(8_u64) == 3_u64)
  assert(Bits.bswap32(0x12345678_u32) == 0x78563412_u32)
  assert(Bits.bswap64(0x0102030405060708_u64) == 0x0807060504030201_u64)

  # 4. Clock.*
  now_ms = Clock.now_ms
  t1 = Clock.monotonic_ns
  t2 = Clock.monotonic_ns
  assert(now_ms > 0)
  assert(t1 > 0)
  assert(t2 >= t1)

  # 5. Env.* (argc/argv + env vars)
  assert(Env.args_count == 3)
  assert(Env.arg(1) == "--mode")
  assert(Env.arg(2) == "turbo")
  assert(Env.has?("DM_SEC2_TEST_VAR"))
  assert(!Env.has?("DM_SEC2_NONEXISTENT_VAR_XYZ"))
  assert(Env.get("DM_SEC2_TEST_VAR") == "emerald42")

  # 6. File.write / File.append / File.size / File.remove
  p = "{tmp_file_str}"
  assert(File.write(p, "hello"))
  assert(File.size(p) == 5)
  assert(File.append(p, "_world"))
  assert(File.size(p) == 11)
  assert(File.read(p) == "hello_world")
  assert(File.remove(p))
  assert(!File.exists?(p))
  assert(File.size(p) == -1)

  # 7. Str/String (.to_f64, .parse_f64, .casecmp?, .rindex_of) & Bytes
  assert("  -12.5 ".to_f64 == -12.5)
  assert("1_000.25".parse_f64 == 1000.25)
  assert("Hello".casecmp?("hElLo"))
  assert(!"Hello".casecmp?("world"))
  assert("a/b/c.dm".rindex_of('/') == 3)
  assert("a/b/c.dm".rindex_of('z') == -1)
  assert("one::two::three".rindex_of("::") == 8)
  bs = "ABC".bytes
  assert(bs.size == 3_u64)
  assert(!bs.empty?)
  assert(bs.byte_at(0) == 65_u8)
  assert(bs.byte_at(2) == 67_u8)

  # 8. StringBuf.size / .len & Array.clear!
  buf = StringBuf.new
  assert(buf.size == 0_u64)
  assert(buf.empty?)
  buf.push!("abc")
  assert(buf.size == 3_u64)
  assert(buf.len == 3_u64)
  buf.clear!
  assert(buf.size == 0_u64)

  arr = Array[Int64].with_capacity(8)
  arr.push!(10)
  arr.push!(20)
  assert(arr.size == 2_u64)
  arr.clear!
  assert(arr.size == 0_u64)
  assert(arr.empty?)
  arr.push!(99)
  assert(arr[0] == 99)

  puts "SEC2_OK"
  0
end
"#
        );

        let checked = check_str(&src).expect("section2 program should typecheck");
        let rt_path = resolve_rust_runtime_lib(Some(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        ))
        .expect("demantoid-rt staticlib must be resolvable or buildable");
        let bin_path = std::env::temp_dir().join(format!(
            "dm_sec2_bin_{}_{}",
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        compile_to_native(&checked, &CodegenOptions::default(), &rt_path, &bin_path, None, None)
            .expect("native x86-64 build for section2 should succeed");

        let run = Command::new(&bin_path)
            .args(["--mode", "turbo"])
            .env("DM_SEC2_TEST_VAR", "emerald42")
            .output()
            .expect("execute section2 binary");
        let _ = std::fs::remove_file(&bin_path);
        let _ = std::fs::remove_file(&tmp_file);
        assert!(
            run.status.success(),
            "section2 binary failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "SEC2_OK");
    }

    #[test]
    fn cross_compiles_section2_noalloc_builtins_to_all_four_targets() {
        let src = r#"
module CrossSection2
  no_alloc

def kernel(s: Str, x: Float64) -> UInt64
  seed: UInt64 = 0xcbf29ce484222325_u64
  h = Bits.bswap64(seed) ^ Bits.popcount(seed) ^ Bits.clz(seed) ^ Bits.ctz(seed)
  b32 = Bits.bswap32(0x12345678_u32).to_u64
  f = Math.sqrt(x).abs + s.to_f64
  t = Clock.monotonic_ns
  ac = Env.args_count
  eq = s.casecmp?("ok")
  ri = s.rindex_of('/')
  if eq && ri >= 0 && t > 0 && ac >= 0
    h + b32 + f.to_u64
  else
    h ^ b32
  end
end
"#;
        let checked = check_str(src).expect("cross section2 no_alloc should typecheck");
        let rt_path = resolve_rust_runtime_lib(Some(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        ))
        .expect("demantoid-rt staticlib must be resolvable or buildable");

        for arch in [TargetArch::X86_64, TargetArch::X86, TargetArch::Arm64, TargetArch::Arm32] {
            let asm_path = std::env::temp_dir().join(format!(
                "dm_cross_sec2_{:?}_{}.s",
                arch,
                std::process::id()
            ));
            let opts = CodegenOptions {
                runtime_contracts: false,
                ..CodegenOptions::for_level(OptLevel::O2, arch)
            };
            compile_to_native(&checked, &opts, &rt_path, &asm_path, None, Some(&asm_path))
                .unwrap_or_else(|e| panic!("cross-compile section2 failed for {arch:?}: {e:?}"));
            let asm = std::fs::read_to_string(&asm_path).unwrap();
            let _ = std::fs::remove_file(&asm_path);
            assert!(
                asm.contains("dm_fn_kernel"),
                "assembly for {arch:?} missing kernel symbol"
            );
        }
    }

    #[test]
    fn compiles_and_runs_c_ffi_libc_and_custom_c_library() {
        let c_lib_src = r#"
#include <stdint.h>
#include <stdlib.h>

typedef struct {
    int64_t value;
    int64_t step;
} DmTestCounter;

typedef struct {
    double x;
    double y;
} DmTestVec2;

void *test_counter_new(int64_t init, int64_t step) {
    DmTestCounter *c = (DmTestCounter *)malloc(sizeof(DmTestCounter));
    if (!c) return NULL;
    c->value = init;
    c->step = step;
    return (void *)c;
}

int64_t test_counter_inc(void *handle) {
    DmTestCounter *c = (DmTestCounter *)handle;
    if (!c) return -1;
    c->value += c->step;
    return c->value;
}

void test_counter_free(void *handle) {
    free(handle);
}

void test_vec2_scale(DmTestVec2 *v, double factor) {
    v->x *= factor;
    v->y *= factor;
}

double test_vec2_dot(const DmTestVec2 *a, const DmTestVec2 *b) {
    return a->x * b->x + a->y * b->y;
}

DmTestVec2 test_vec2_make(double x, double y) {
    DmTestVec2 v = { x, y };
    return v;
}

const char *test_greeting(void) {
    return "Hello from C11!";
}

int64_t test_sum_bytes(const uint8_t *buf, size_t len) {
    int64_t sum = 0;
    for (size_t i = 0; i < len; i++) {
        sum += (int64_t)buf[i];
    }
    return sum;
}
"#;
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let c_path = std::env::temp_dir().join(format!("dm_ffi_lib_{}_{}.c", std::process::id(), seq));
        std::fs::write(&c_path, c_lib_src).expect("write temp C library");

        let dm_src = r#"
module CffiEndToEnd

#[repr(C)]
struct Vec2C
  x: Float64
  y: Float64
end

struct SafeCounter
  raw: RawPtr
end

extern_spec("libc")
  def strlen(s: CStr) -> Size
  def abs(x: Int32) -> Int32
end

extern_spec("mylib")
  def test_counter_new(init: Int64, step: Int64) -> RawPtr
  def test_counter_inc(handle: RawPtr) -> Int64
  def test_counter_free(handle: RawPtr)
  def test_vec2_scale(mut v: Vec2C, factor: Float64)
  def test_vec2_dot(a: Vec2C, b: Vec2C) -> Float64
  def test_vec2_make(x: Float64, y: Float64) -> Vec2C
  def test_greeting -> CStr
  def test_sum_bytes(buf: RawPtr, len: Size) -> Int64
end

impl SafeCounter
  def open(init: Int64, step: Int64) -> SafeCounter
    SafeCounter.new(raw: mylib.test_counter_new(init, step))
  end

  def tick! -> Int64
    mylib.test_counter_inc(@raw)
  end

  def close!
    if !Ffi.null?(@raw)
      mylib.test_counter_free(@raw)
      @raw = Ffi.null
    end
  end
end

def main -> Int64
  # 1. Direct libc calls (`strlen`, `abs`) with 0-alloc `String.as_cstr` & `Str.as_cstr`
  s = "Demantoid"
  assert(libc.strlen(s.as_cstr) == 9_u64)
  sub = "  hello  ".trim
  assert(libc.strlen(sub.as_cstr) == 5_u64)
  assert(libc.abs(-42_i32) == 42_i32)

  # 2. Opaque C handle wrapped in safe Demantoid struct
  ctr = SafeCounter.open(10, 5)
  assert(!Ffi.null?(ctr.raw))
  assert(ctr.tick! == 15)
  assert(ctr.tick! == 20)
  ctr.close!
  assert(Ffi.null?(ctr.raw))
  assert(ctr.raw == Ffi.null)

  # 3. #[repr(C)] struct passed by mut pointer, const pointer, and returned by value
  v1 = mylib.test_vec2_make(2.0, 3.0)
  assert(v1.x == 2.0)
  assert(v1.y == 3.0)
  mylib.test_vec2_scale(mut v1, 2.0)
  assert(v1.x == 4.0)
  assert(v1.y == 6.0)
  v2 = Vec2C.new(x: 10.0, y: -1.0)
  assert(mylib.test_vec2_dot(v1, v2) == 34.0)

  # 4. C string return -> Ffi.cstr_len & Ffi.from_cstr (plus NULL-safety!)
  g_ptr = mylib.test_greeting
  assert(Ffi.cstr_len(g_ptr) == 15_u64)
  assert(Ffi.from_cstr(g_ptr) == "Hello from C11!")
  assert(Ffi.from_cstr(Ffi.null) == "")
  assert(Ffi.cstr_len(Ffi.null) == 0_u64)

  # 5. Bytes.as_ptr and direct Bytes -> RawPtr coercion + Ffi.alloc/free
  bs = "ABC".bytes
  assert(mylib.test_sum_bytes(bs.as_ptr, bs.size) == 198)
  assert(mylib.test_sum_bytes(bs, bs.size) == 198)
  mem = Ffi.alloc(64_u64)
  assert(!Ffi.null?(mem))
  Ffi.free(mem)

  puts "CFFI_OK"
  0
end
"#;

        let checked = check_str(dm_src).expect("C FFI program should typecheck");
        let rt_path = resolve_rust_runtime_lib(Some(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        ))
        .expect("demantoid-rt staticlib must be resolvable or buildable");
        let bin_path = std::env::temp_dir().join(format!(
            "dm_cffi_bin_{}_{}",
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let opts = CodegenOptions {
            c_sources: vec![c_path.clone()],
            ..CodegenOptions::default()
        };
        compile_to_native(&checked, &opts, &rt_path, &bin_path, None, None)
            .expect("C FFI native compilation should succeed");

        let run = Command::new(&bin_path).output().expect("execute C FFI binary");
        let _ = std::fs::remove_file(&bin_path);
        let _ = std::fs::remove_file(&c_path);
        assert!(
            run.status.success(),
            "C FFI binary failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "CFFI_OK");
    }

    fn compile_and_run_v02(src: &str, opts: CodegenOptions) -> String {
        let checked = check_str(src).unwrap_or_else(|errs| {
            let rendered: Vec<_> = errs.iter().map(|e| e.render("test.dm", src)).collect();
            panic!("typecheck failed:\n{}", rendered.join("\n\n"));
        });
        let rt_path = resolve_rust_runtime_lib(Some(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        ))
        .expect("demantoid-rt staticlib must be resolvable or buildable");
        let bin_path = std::env::temp_dir().join(format!(
            "dm_v02_bin_{}_{}",
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        compile_to_native(&checked, &opts, &rt_path, &bin_path, None, None)
            .unwrap_or_else(|e| panic!("native compile failed: {e:?}"));
        let run = Command::new(&bin_path).output().expect("execute binary");
        let _ = std::fs::remove_file(&bin_path);
        assert!(
            run.status.success(),
            "binary exited with {:?}\nstdout:\n{}\nstderr:\n{}",
            run.status.code(),
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        String::from_utf8_lossy(&run.stdout).trim().to_string()
    }

    #[test]
    fn v02_ffi_symbol_aliasing_and_auto_link() {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let lib_dir = std::env::temp_dir().join(format!("dm_autolink_dir_{}_{}", std::process::id(), seq));
        std::fs::create_dir_all(&lib_dir).unwrap();
        let c_src = lib_dir.join("autolink_demo.c");
        let obj_path = lib_dir.join("autolink_demo.o");
        let lib_path = lib_dir.join("libdm_autolink_v02.a");
        std::fs::write(
            &c_src,
            r#"
#include <stdint.h>
#include <stdbool.h>
int64_t custom_c_open(int64_t seed) { return seed * 3 + 7; }
bool custom_c_is_pos(int64_t v) { return v > 0; }
"#,
        )
        .unwrap();
        assert!(Command::new("clang")
            .args(["-O2", "-c"])
            .arg(&c_src)
            .arg("-o")
            .arg(&obj_path)
            .status()
            .unwrap()
            .success());
        assert!(Command::new("ar")
            .args(["rcs"])
            .arg(&lib_path)
            .arg(&obj_path)
            .status()
            .unwrap()
            .success());

        let dm_src = r##"
module FfiAliasAutoLink

extern_spec("clib", link: "dm_autolink_v02")
  def open!(seed: Int64) -> Int64 as "custom_c_open"
  def positive?(v: Int64) -> Bool as "custom_c_is_pos"
end

extern_spec("libm", link: "m")
  def root(x: Float64) -> Float64 as "sqrt"
end

def main -> Int64
  v = clib.open!(10)
  assert(v == 37)
  assert(clib.positive?(v))
  assert(!clib.positive?(-5))
  assert(libm.root(25.0) == 5.0)
  puts "FFI_ALIAS_OK:#{v}"
  0
end
"##;
        let checked = check_str(dm_src).expect("typecheck ok");
        let ir = emit_llvm_ir(&checked, &CodegenOptions::default()).expect("ir ok");
        assert!(ir.contains("declare i64 @custom_c_open(i64)"));
        assert!(ir.contains("declare i1 @custom_c_is_pos(i64)"));
        assert!(ir.contains("declare double @sqrt(double)"));

        // Note: NO link_libs passed manually — `link: "dm_autolink_v02"` auto-links!
        let opts = CodegenOptions {
            link_dirs: vec![lib_dir.to_string_lossy().to_string()],
            ..CodegenOptions::default()
        };
        let stdout = compile_and_run_v02(dm_src, opts);
        let _ = std::fs::remove_dir_all(&lib_dir);
        assert_eq!(stdout, "FFI_ALIAS_OK:37");
    }

    #[test]
    fn v02_generics_monomorphization_structs_impls_and_fns() {
        let dm_src = r#"
module GenericsDemo

struct Box[T]
  val: T
end

impl[T] Box[T]
  def get -> T
    @val
  end

  def set!(v: T)
    @val = v
  end
end

struct Pair[A, B]
  first: A
  second: B
end

def identity[T](x: T) -> T
  x
end

def swap[T](mut a: T, mut b: T)
  tmp = a
  a = b
  b = tmp
end

def max_val[T](a: T, b: T) -> T
  if a > b
    a
  else
    b
  end
end

def main -> Int64
  bi = Box[Int64].new(val: 10)
  assert(bi.get == 10)
  bi.set!(42)
  assert(bi.get == 42)

  bs = Box[String].new(val: "emerald")
  assert(bs.get == "emerald")
  bs.set!("demantoid")
  assert(bs.get == "demantoid")

  inferred = Box.new(val: 77)
  assert(inferred.get == 77)

  p: Pair[Int64, String] = Pair[Int64, String].new(first: 99, second: "pair_ok")
  assert(p.first == 99)
  assert(p.second == "pair_ok")

  assert(identity[Int64](123) == 123)
  assert(identity("hi") == "hi")

  x = 1
  y = 2
  swap(mut x, mut y)
  assert(x == 2 && y == 1)

  s1 = "alpha"
  s2 = "omega"
  swap(mut s1, mut s2)
  assert(s1 == "omega" && s2 == "alpha")

  assert(max_val(15, 29) == 29)
  assert(max_val(3.5, 2.1) == 3.5)

  puts "GENERICS_OK"
  0
end
"#;
        let checked = check_str(dm_src).expect("generics typecheck ok");
        let ir = emit_llvm_ir(&checked, &CodegenOptions::default()).expect("ir ok");
        assert!(ir.contains("%struct.Pair__i64_DmString"), "missing mangled Pair struct in IR");
        assert!(ir.contains("%struct.Box__i64"), "missing mangled Box__i64 in IR");
        assert!(ir.contains("%struct.Box__DmString"), "missing mangled Box__DmString in IR");
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "GENERICS_OK");
    }

    #[test]
    fn v02_option_real_runtime_and_error_operators() {
        let dm_src = r#"
module OptionDemo

struct User
  score: Int64
end

def find_even(x: Int64) -> Int64?
  if x % 2 == 0
    Some(x * 10)
  else
    None
  end
end

def find_user(ok: Bool) -> User?
  if ok
    Some(User.new(score: 88))
  else
    nil
  end
end

def double_if_present(x: Int64) -> Int64
  v = find_even(x) or return -1
  v * 2
end

def bump(mut c: Int64) -> Int64
  c += 1
  999
end

def main -> Int64
  a = find_even(4)
  b = find_even(3)
  assert(a.some?)
  assert(!a.none?)
  assert(a.unwrap == 40)
  assert(b.none?)
  assert(!b.some?)
  assert(b.unwrap_or(55) == 55)

  # Lazy `??` must NOT evaluate RHS when LHS is Some!
  side = 0
  r1 = a ?? bump(mut side)
  assert(r1 == 40)
  assert(side == 0)
  r2 = b ?? bump(mut side)
  assert(r2 == 999)
  assert(side == 1)

  # `if v = opt`
  res_if = if v = a
    v + 2
  else
    0
  end
  assert(res_if == 42)
  res_else = if v = b
    v + 2
  else
    -7
  end
  assert(res_else == -7)

  # `match opt`
  m1 = match a
    when Some(v) then v + 1
    when None then -1
  end
  m2 = match b
    when Some(v) then v + 1
    when None then -9
  end
  assert(m1 == 41)
  assert(m2 == -9)

  # `or return`, `or next`, `or break`, `or fallback`
  assert(double_if_present(4) == 80)
  assert(double_if_present(5) == -1)
  assert((b or 123) == 123)

  sum = 0
  i = 0
  while i < 6
    i += 1
    ev = find_even(i) or next
    sum += ev
  end
  # evens in 1..6 are 2, 4, 6 -> 20 + 40 + 60 = 120
  assert(sum == 120)

  count = 0
  j = 2
  while j < 10
    _ = find_even(j) or break
    count += 1
    j += 1
  end
  assert(count == 1)

  # Safe navigation `?.`
  u1 = find_user(true)
  u2 = find_user(false)
  assert((u1?.score ?? 0) == 88)
  assert((u2?.score ?? -1) == -1)

  puts "OPTION_OK"
  0
end
"#;
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "OPTION_OK");
    }

    #[test]
    fn v02_result_real_runtime_try_or_and_match() {
        let dm_src = r#"
module ResultDemo

enum MathErr = DivZero | Negative

struct Guard
  tag: Int64
end

impl Drop for Guard
  def drop!
    puts "guard:#{@tag}"
  end
end

def safe_div(a: Int64, b: Int64) -> Result[Int64, MathErr]
  if b == 0
    Err(MathErr::DivZero)
  elsif a < 0
    Err(MathErr::Negative)
  else
    Ok(a / b)
  end
end

def pipeline(a: Int64, b: Int64, c: Int64) -> Result[Int64, MathErr]
  _g = Guard.new(tag: 1)
  defer { puts "defer:1" }
  x = try safe_div(a, b)
  y = try safe_div(x, c)
  Ok(y + 1)
end

def main -> Int64
  ok_r = safe_div(20, 4)
  err_r = safe_div(20, 0)
  assert(ok_r.ok?)
  assert(!ok_r.err?)
  assert(ok_r.unwrap == 5)
  assert(err_r.err?)
  assert(!err_r.ok?)
  assert(err_r.unwrap_or(99) == 99)

  p_ok = pipeline(100, 5, 2)
  assert(p_ok.ok?)
  assert(p_ok.unwrap == 11)

  p_err = pipeline(100, 0, 2)
  assert(p_err.err?)

  code = match p_err
    when Ok(v) then v
    when Err(e)
      match e
        when MathErr::DivZero then -10
        when MathErr::Negative then -20
      end
  end
  assert(code == -10)

  # `or fallback` on Result
  fb = safe_div(-5, 2) or 777
  assert(fb == 777)

  puts "RESULT_OK"
  0
end
"#;
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        let lines: Vec<&str> = stdout.lines().collect();
        // Both pipeline calls run defer THEN guard drop (including early `try` return!)
        assert_eq!(
            lines,
            vec!["defer:1", "guard:1", "defer:1", "guard:1", "RESULT_OK"]
        );
    }

    #[test]
    fn v02_payload_enums_construction_and_match() {
        let dm_src = r#"
module PayloadEnumDemo

enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty

enum Msg = Text(String) | Pair(Int64, Int64) | Ping

def area(s: Shape) -> Float64
  match s
    when Shape::Circle(r) then 3.0 * r * r
    when Shape::Rect(w, h) then w * h
    when Shape::Empty then 0.0
  end
end

def describe(m: Msg) -> Int64
  match m
    when Msg::Text(s) then s.size.to_i64
    when Msg::Pair(a, b) then a + b
    when Msg::Ping then 1
  end
end

def main -> Int64
  c = Shape::Circle(2.0)
  r = Shape::Rect(3.0, 4.0)
  e = Shape::Empty
  assert(area(c) == 12.0)
  assert(area(r) == 12.0)
  assert(area(e) == 0.0)

  m1 = Msg::Text("hello")
  m2 = Msg::Pair(20, 22)
  m3 = Msg::Ping
  assert(describe(m1) == 5)
  assert(describe(m2) == 42)
  assert(describe(m3) == 1)

  puts "PAYLOAD_ENUM_OK"
  0
end
"#;
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "PAYLOAD_ENUM_OK");
    }

    #[test]
    fn v02_deterministic_scope_raii_drop_order_and_moves() {
        let dm_src = r#"
module RaiiDropDemo

struct Res
  id: Int64
end

impl Drop for Res
  def drop!
    puts "drop:#{@id}"
  end
end

def make_res(id: Int64) -> Res
  r = Res.new(id: id)
  r
end

def consume(take r: Res) -> Int64
  puts "consume:#{r.id}"
  r.id
end

def run_scope
  r1 = Res.new(id: 1)
  r2 = make_res(2)
  if true
    _r3 = Res.new(id: 3)
  end
  puts "after_if"
  _id = consume(take r2)
  puts "after_consume:#{r1.id}"

  # Exercise built-in RAII locals: String, StringBuf (frozen & unfrozen), Array, Pool
  buf1 = StringBuf.new
  buf1.push!("hello ")
  buf1.push!("raii_world_longer_than_sso_24_bytes")
  frozen = buf1.freeze
  assert(frozen.size > 24_u64)

  buf2 = StringBuf.new
  buf2.push!("unfrozen_buffer_gets_dropped_cleanly")

  arr = Array[Int64].new
  arr.push!(10)
  arr.push!(20)
  assert(arr.size == 2_u64)

  pool = Pool[Int64].new
  h = pool.insert!(42)
  assert(pool[h] == 42)
end

def main -> Int64
  run_scope()
  puts "RAII_DONE"
  0
end
"#;
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        let lines: Vec<&str> = stdout.lines().collect();
        // Exact LIFO + move semantics:
        // 1. _r3 drops at end of `if` block (before "after_if")
        // 2. r2 was moved via `take r2` into `consume` -> drops at exit of `consume` (NOT double-dropped in run_scope!)
        // 3. r1 drops at exit of `run_scope`
        assert_eq!(
            lines,
            vec![
                "drop:3",
                "after_if",
                "consume:2",
                "drop:2",
                "after_consume:1",
                "drop:1",
                "RAII_DONE"
            ]
        );
    }

    #[test]
    fn v02_real_parallel_task_scope_on_pthreads() {
        let dm_src = r##"
module TaskScopeDemo

def fib(n: Int64) -> Int64
  if n <= 1
    n
  else
    fib(n - 1) + fib(n - 2)
  end
end

def main -> Int64
  base = 100
  tag = "worker"

  total = task_scope do |s|
    h1 = s.spawn { fib(20) + base }
    h2 = s.spawn { fib(21) + base }
    h3 = s.spawn do
      "#{tag}:#{fib(10)}"
    end
    _bg = s.spawn { fib(15) }

    r1 = h1.join
    r2 = h2.join
    r3 = h3.join
    assert(r3 == "worker:55")
    r1 + r2
  end

  # fib(20)=6765, fib(21)=10946 -> 6865 + 11046 = 17911
  assert(total == 17911)
  puts "TASK_SCOPE_OK:#{total}"
  0
end
"##;
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "TASK_SCOPE_OK:17911");
    }

    #[test]
    fn opt_ir_emits_datalayout_intrinsics_purity_mvs_assume_tail_loop_md_and_dedup() {
        let dm_src = r#"
module OptIrAudit

struct Vec2
  x: Float64
  y: Float64
end

verified total def clamp_pos(x: Int64, hi: Int64) -> res: Int64
  requires x >= 0 && hi > 0
  ensures res >= 0 && res <= hi
  if x > hi
    hi
  else
    x
  end
end

def norm2_vec(v: Vec2) -> Float64
  v.x * v.x + v.y * v.y
end

def bump_both(mut a: Int64, mut b: Int64) -> Unit
  a += 1
  b += 2
end

def make_vec(x: Float64, y: Float64) -> Vec2
  Vec2.new(x: x, y: y)
end

def fact_acc(n: Int64, acc: Int64) -> Int64
  if n <= 1
    acc
  else
    fact_acc(n - 1, n * acc)
  end
end

def hw_ops(x: UInt64, y: UInt32, f: Float64) -> Float64
  b = Bits.popcount(x) + Bits.clz(x) + Bits.ctz(x) + Bits.bswap64(x) + Bits.bswap32(y).to_u64
  m = Math.sqrt(f) + Math.abs(f) + Math.floor(f) + Math.ceil(f) + Math.round(f)
  if Math.nan?(f) || !Math.finite?(f) || (f != f)
    0.0
  else
    m + b.to_f64
  end
end

def sum_loops(arr: Array[Int64], n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
    acc += i * 3
    i += 1
  end
  n.times do |k|
    acc += k
  end
  acc + arr.sum
end

def main -> Int64
  a = 1
  b = 2
  bump_both(mut a, mut b)
  v = make_vec(3.0, 4.0)
  _n2 = norm2_vec(v)
  _c = clamp_pos(5, 10)
  _f = fact_acc(5, 1)
  _h = hw_ops(255_u64, 16_u32, 9.0)
  arr = [1, 2, 3, 4]
  _s = sum_loops(arr, 10)
  puts "DUPLICATE_STR_LITERAL"
  puts "DUPLICATE_STR_LITERAL"
  0
end
"#;
        let checked = check_str(dm_src).expect("typecheck ok");
        let mut opts = CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64);
        opts.runtime_contracts = false;
        let (ir, stats) = emit_llvm_ir_with_stats(&checked, &opts).expect("ir ok");

        // 1. Target datalayout + attribute groups #0..#11
        assert!(ir.contains("target datalayout = \""));
        assert!(ir.contains("attributes #0 = { nounwind \"no-trapping-math\"=\"true\" }"));
        assert!(ir.contains("attributes #1 = { nounwind nofree nosync willreturn memory(none) }"));
        assert!(ir.contains("attributes #10 = { nounwind nofree }"));
        assert!(ir.contains("attributes #11 = { cold noreturn nounwind }"));
        // OOB/trapping array get must stay #10 (never willreturn)
        assert!(ir.contains("declare ptr @dm_array_get_ptr(ptr, i64) #10"));

        // 2. Internalization, purity, willreturn, nofree, nosync, MVS pointer & range attributes
        assert!(ir.contains("define internal noundef ") && ir.contains("@dm_fn_clamp_pos("));
        assert!(ir.contains("memory(none)"));
        assert!(ir.contains("willreturn"));
        assert!(ir.contains("nofree"));
        assert!(ir.contains("nosync"));
        assert!(ir.contains(
            "define internal noundef double @dm_fn_norm2_vec(ptr readonly noundef nonnull dereferenceable(16) align 8 %arg_v)"
        ));
        assert!(ir.contains("memory(read)"));
        assert!(ir.contains(
            "define internal void @dm_fn_bump_both(ptr noalias noundef nonnull dereferenceable(8) align 8 %arg_a, ptr noalias noundef nonnull dereferenceable(8) align 8 %arg_b)"
        ));
        assert!(ir.contains(
            "define internal void @dm_fn_make_vec(ptr noalias noundef nonnull dereferenceable(16) align 8 %_ret,"
        ));
        // C main stays external
        assert!(ir.contains("define i32 @main(i32 %argc, ptr %argv) #0 {"));

        // 3. Hardware intrinsics & float `une`
        assert!(ir.contains("@llvm.ctpop.i64("));
        assert!(ir.contains("@llvm.ctlz.i64("));
        assert!(ir.contains("@llvm.cttz.i64("));
        assert!(ir.contains("@llvm.bswap.i64("));
        assert!(ir.contains("@llvm.bswap.i32("));
        assert!(ir.contains("@llvm.sqrt.f64("));
        assert!(ir.contains("@llvm.fabs.f64("));
        assert!(ir.contains("@llvm.floor.f64("));
        assert!(ir.contains("@llvm.ceil.f64("));
        assert!(ir.contains("@llvm.round.f64("));
        assert!(ir.contains("fcmp uno double"));
        assert!(ir.contains("fcmp une double"));
        assert!(stats.intrinsics_lowered >= 12);

        // 4. `llvm.assume` from formally verified requires
        assert!(ir.contains("call void @llvm.assume(i1 "));
        assert!(stats.assumes_emitted >= 1);

        // 5. Tail-call marking
        assert!(ir.contains("tail call i64 @dm_fn_fact_acc("));

        // 6. Loop vectorization metadata
        assert!(ir.contains("!llvm.loop !"));
        assert!(ir.contains("!\"llvm.loop.vectorize.enable\", i1 true"));
        assert!(stats.vector_loops_annotated >= 3);

        // 7. String literal deduplication
        assert_eq!(ir.matches("DUPLICATE_STR_LITERAL").count(), 1);

        // 8. Check -O3 contract & -Ofast fast flags, plus -Oz minsize optsize
        let opts_o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
        let ir_o3 = emit_llvm_ir(&checked, &opts_o3).expect("O3 ir ok");
        assert!(ir_o3.contains("fmul contract double"));
        assert!(ir_o3.contains("!\"llvm.loop.interleave.count\", i32 4"));

        let opts_ofast = CodegenOptions::for_level(OptLevel::Ofast, TargetArch::X86_64);
        let ir_ofast = emit_llvm_ir(&checked, &opts_ofast).expect("Ofast ir ok");
        assert!(ir_ofast.contains("fmul fast double"));

        let opts_oz = CodegenOptions::for_level(OptLevel::Oz, TargetArch::X86_64);
        let ir_oz = emit_llvm_ir(&checked, &opts_oz).expect("Oz ir ok");
        assert!(ir_oz.contains("attributes #0 = { nounwind minsize optsize"));
    }

    #[test]
    fn opt_auto_parallel_reduction_i64_and_f64_executes_natively_at_o3() {
        let dm_src = r##"
module AutoParReductionDemo

def sum_squares(n: Int64, base: Int64) -> Int64
  acc = base
  i = 0
  while i < n
    acc += i * i
    i += 1
  end
  acc
end

def dot_f64(a: Array[Float64], b: Array[Float64], n: Int64) -> Float64
  acc = 0.0
  i = 0
  while i < n
    term = a[i] * b[i]
    acc += term
    i += 1
  end
  acc
end

def main -> Int64
  # Below threshold (sequential fallback): sum_{i=0..9} i^2 = 285, + base 100 = 385
  s_small = sum_squares(10, 100)
  assert(s_small == 385)

  # Above threshold (parallel pthreads reduction): sum_{i=0..19999} i^2 = 19999*20000*39999 / 6
  n = 20000
  s_big = sum_squares(n, 7)
  expected_i64 = ((n - 1) * n * (2 * n - 1)) / 6 + 7
  assert(s_big == expected_i64)

  # Parallel Float64 dot product over captured Array[Float64] slices
  a = Array[Float64].with_capacity(n)
  b = Array[Float64].with_capacity(n)
  k = 0
  while k < n
    a.push!(2.0)
    b.push!(1.5)
    k += 1
  end
  # Small dot (sequential): 10 * 3.0 = 30.0
  assert(dot_f64(a, b, 10) == 30.0)
  # Large dot (parallel): 20000 * 3.0 = 60000.0
  d_big = dot_f64(a, b, n)
  assert(d_big == 60000.0)

  puts "PAR_REDUCE_OK:#{s_big}"
  0
end
"##;
        let checked = check_str(dm_src).expect("typecheck ok");
        let mut opts = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
        opts.emit_opt_report = true;
        opts.parallel_threshold = 4096;

        let (raw_ir, _) = emit_llvm_ir_with_stats(&checked, &opts).expect("O3 ir ok");
        assert!(raw_ir.contains("@dm_par_reduce_i64("), "missing i64 parallel reduce call");
        assert!(raw_ir.contains("@dm_par_reduce_f64("), "missing f64 parallel reduce call");
        assert!(raw_ir.contains("@dm_par_chunk_"), "missing outlined chunk fn");
        assert!(raw_ir.contains("@dm_combine_add_i64"), "missing i64 combiner");
        assert!(raw_ir.contains("@dm_combine_add_f64"), "missing f64 combiner");

        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let rt_path = resolve_rust_runtime_lib(Some(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        ))
        .expect("demantoid-rt staticlib must be resolvable or buildable");
        let bin_path = std::env::temp_dir().join(format!("dm_par_bin_{}_{}", std::process::id(), seq));
        let ll_path = std::env::temp_dir().join(format!("dm_par_opt_{}_{}.ll", std::process::id(), seq));
        let bc_path = std::env::temp_dir().join(format!("dm_par_opt_{}_{}.bc", std::process::id(), seq));

        let emit = EmitTargets {
            output_path: &bin_path,
            emit_llvm: Some(&ll_path),
            emit_llvm_unopt: None,
            emit_bc: Some(&bc_path),
            emit_asm: None,
        };
        let stats = compile_to_native_full(&checked, &opts, &rt_path, &emit)
            .expect("O3 full LTO parallel build should succeed");
        assert!(stats.parallel_loops_detected >= 2);
        assert!(stats.ir_lines_before > 0);
        assert!(stats.ir_lines_after > 0);
        assert!(ll_path.is_file());
        assert!(bc_path.is_file());
        let report = stats.format_report(&opts.to_opt_config());
        assert!(report.contains("Demantoid Optimization Report"));

        let run = Command::new(&bin_path).output().expect("execute parallel binary");
        let _ = std::fs::remove_file(&bin_path);
        let _ = std::fs::remove_file(&ll_path);
        let _ = std::fs::remove_file(&bc_path);
        assert!(
            run.status.success(),
            "parallel binary failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        let expected_sum: i64 = (19999_i64 * 20000_i64 * 39999_i64) / 6 + 7;
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            format!("PAR_REDUCE_OK:{expected_sum}")
        );
    }

    #[test]
    fn opt_array_direct_gep_short_circuit_and_nan_ne_run_natively() {
        let dm_src = r#"
module FastArrayAndFloatTest

def main -> Int64
  arr = [10, 20, 30, 40, 50]
  assert(arr.size == 5_u64)
  assert(!arr.empty?)
  assert(arr.sum == 150)

  doubled = arr.map { |x| x * 2 }
  assert(doubled.sum == 300)

  big = arr.select { |x| x > 25 }
  assert(big.size == 3_u64)
  assert(big.sum == 120)

  c = arr.count { |x| x >= 20 }
  assert(c == 4)

  # Short-circuiting any? / all?
  visits = 0
  has_20 = arr.any? do |x|
    visits += 1
    x == 20
  end
  assert(has_20)
  assert(visits == 2)

  visits2 = 0
  all_small = arr.all? do |x|
    visits2 += 1
    x < 25
  end
  assert(!all_small)
  assert(visits2 == 3)

  # IEEE 754 NaN != NaN must be true (fcmp une!)
  nan = 0.0 / 0.0
  assert(nan != nan)
  assert(nan.nan?)
  assert(!nan.finite?)

  puts "FAST_ARR_FLOAT_OK"
  0
end
"#;
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "FAST_ARR_FLOAT_OK");
    }

    #[test]
    fn phase0_recursive_raii_drop_glue_zero_double_free() {
        let dm_src = r##"
module Phase0RecursiveRaiiTest

struct OwnedHandle
  id: Int64
end

impl Drop for OwnedHandle
  def drop!
    puts "drop:#{@id}"
  end
end

struct Wrapper
  handle: OwnedHandle
  name: String
end

def make_wrapper(id: Int64, label: Str) -> Wrapper
  h = OwnedHandle.new(id: id)
  s = "#{label}_long_heap_allocated_string_payload_exceeding_sso_24b"
  Wrapper.new(handle: h, name: s)
end

def make_opt_some(id: Int64) -> Option[OwnedHandle]
  h = OwnedHandle.new(id: id)
  Some(h)
end

def make_res_ok(id: Int64) -> Result[OwnedHandle, Int64]
  h = OwnedHandle.new(id: id)
  Ok(h)
end

def make_res_err_handle(id: Int64) -> Result[Int64, OwnedHandle]
  h = OwnedHandle.new(id: id)
  Err(h)
end

def make_handle_array -> Array[OwnedHandle]
  arr = Array[OwnedHandle].new
  h1 = OwnedHandle.new(id: 30)
  arr.push!(h1)
  arr.push!(OwnedHandle.new(id: 31))
  arr.push!(OwnedHandle.new(id: 32))
  arr
end

def test_nested_struct
  w = make_wrapper(1, "nested")
  assert(w.handle.id == 1)
  assert(w.name.size > 24_u64)
  puts "before_wrapper_drop"
end

def test_option_drop_and_unwrap
  opt_some = make_opt_some(10)
  assert(opt_some.some?)

  opt_none: Option[OwnedHandle] = None
  assert(opt_none.none?)

  opt_unwrap = make_opt_some(11)
  unwrapped = opt_unwrap.unwrap
  assert(unwrapped.id == 11)
  puts "before_option_drop"
end

def test_result_drop
  r_ok = make_res_ok(20)
  assert(r_ok.ok?)

  r_err_i: Result[OwnedHandle, Int64] = Err(404)
  assert(r_err_i.err?)

  r_err_h = make_res_err_handle(21)
  assert(r_err_h.err?)
  puts "before_result_drop"
end

def test_array_and_tuple_drop
  arr = make_handle_array()
  assert(arr.size == 3_u64)

  pair = (OwnedHandle.new(id: 40), OwnedHandle.new(id: 41))
  puts "before_array_tuple_drop"
end

extern_spec("libc")
  def c_strlen(s: CStr) -> Size as "strlen"
end

def test_str_as_cstr_temp_drop -> Size
  # Slice > 23 bytes forces heap backing DmString for Str.as_cstr; must drop cleanly each iteration
  long = "  abcdefghijklmnopqrstuvwxyz0123456789  "
  sub = long.trim
  total = 0_u64
  i = 0
  while i < 3
    total += libc.c_strlen(sub.as_cstr)
    i += 1
  end
  total
end

def main -> Int64
  test_nested_struct()
  test_option_drop_and_unwrap()
  test_result_drop()
  test_array_and_tuple_drop()
  assert(test_str_as_cstr_temp_drop() == 108_u64)
  puts "RECURSIVE_RAII_OK"
  0
end
"##;
        // Verify IR contains recursive drop glue and Str.as_cstr backing drop
        let checked = check_str(dm_src).expect("typecheck ok");
        let ir = emit_llvm_ir(&checked, &CodegenOptions::default()).expect("ir ok");
        assert!(ir.contains("opt_drop_some"), "missing Option recursive drop glue");
        assert!(ir.contains("res_drop_ok"), "missing Result recursive drop glue");
        assert!(ir.contains("arr_drop_b"), "missing Array element recursive drop loop");
        assert!(
            ir.contains("@dm_rt_str_to_cstr") && ir.contains("@dm_rt_string_drop"),
            "missing Str.as_cstr temp backing drop"
        );

        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(
            lines,
            vec![
                "before_wrapper_drop",
                "drop:1",
                "before_option_drop",
                "drop:11",
                "drop:10",
                "before_result_drop",
                "drop:21",
                "drop:20",
                "before_array_tuple_drop",
                "drop:41",
                "drop:40",
                "drop:30",
                "drop:31",
                "drop:32",
                "RECURSIVE_RAII_OK",
            ]
        );
    }

    #[test]
    fn phase0_builtins_and_dm_rt_extern_spec_abi() {
        let dm_src = r##"
module Phase0BuiltinsAndDmRt

extern_spec("dm_rt")
  def os_cwd(mut out: String) as "dm_os_cwd"
  def os_pid -> Int64 as "dm_os_pid"
  def fs_read_dir(mut out: Array[String], path: Str) -> Int32 as "dm_fs_read_dir"
  def fs_open(path: Str, flags: Int32, mode: Int32) -> Int32 as "dm_fs_open"
  def fs_close(fd: Int32) -> Int32 as "dm_fs_close"
  def proc_wait(pid: Int64, nonblock: Int32, mut code: Int32) -> Int32 as "dm_proc_wait"
  def rt_sleep_ns(ns: Int64) as "dm_rt_sleep_ns"
end

struct File
  fd: Int32
end

impl File
  def open_readonly(path: Str) -> File
    fd = dm_rt.fs_open(path, 0_i32, 0_i32)
    File.new(fd: fd)
  end

  def close_now!
    if @fd >= 0_i32
      _rc = dm_rt.fs_close(@fd)
      @fd = -1_i32
    end
  end
end

impl Drop for File
  def drop!
    if @fd >= 0_i32
      _rc = dm_rt.fs_close(@fd)
      @fd = -1_i32
    end
  end
end

def main -> Int64
  # 1. Array[UInt8].resize! + .as_mut_ptr + Ffi.bytes_from_ptr + Ffi.string_from_ptr
  buf = Array[UInt8].new
  buf.resize!(8_u64)
  assert(buf.size == 8_u64)
  buf[0] = 68_u8  # 'D'
  buf[1] = 101_u8 # 'e'
  buf[2] = 109_u8 # 'm'
  buf[3] = 97_u8  # 'a'
  p: RawPtr = buf.as_mut_ptr
  assert(!Ffi.null?(p))
  b: Bytes = Ffi.bytes_from_ptr(p, 4_u64)
  assert(b.size == 4_u64)
  assert(b.byte_at(0_u64) == 68_u8)
  assert(b.byte_at(3_u64) == 97_u8)
  s: String = Ffi.string_from_ptr(p, 4_u64)
  assert(s == "Dema")

  # 2. Clock.sleep_ms & Clock.sleep_ns
  t0 = Clock.monotonic_ns
  Clock.sleep_ms(1)
  Clock.sleep_ns(1000)
  dm_rt.rt_sleep_ns(1000)
  t1 = Clock.monotonic_ns
  assert(t1 >= t0)

  # 3. eprint builtin
  eprint("")

  # 4. extern_spec("dm_rt") with mut String, Str, String->Str coercion, mut Array[String], mut Int32
  cwd = ""
  dm_rt.os_cwd(mut cwd)
  assert(cwd.size > 0_u64)
  assert(dm_rt.os_pid > 0)

  entries = Array[String].new
  rc_dir = dm_rt.fs_read_dir(mut entries, cwd)
  assert(rc_dir == 0_i32)
  assert(entries.size > 0_u64)

  # mut Int32 out-param (waiting on invalid pid returns error, tests pointer ABI cleanly)
  exit_code: Int32 = 99_i32
  _w = dm_rt.proc_wait(-999999, 1_i32, mut exit_code)

  # 5. Legacy File.exists? coexists with struct File (`File.new`, `File.open_readonly`, Drop)
  assert(File.exists?("/dev/null"))
  f = File.open_readonly("/dev/null")
  assert(f.fd >= 0_i32)

  puts "PHASE0_BUILTINS_OK"
  0
end
"##;
        let checked = check_str(dm_src).expect("typecheck ok");
        let ir = emit_llvm_ir(&checked, &CodegenOptions::default()).expect("ir ok");
        assert!(ir.contains("call void @dm_rt_array_resize_u8("));
        assert!(ir.contains("call void @dm_rt_ffi_bytes_from_ptr("));
        assert!(ir.contains("call void @dm_rt_ffi_string_from_ptr("));
        assert!(ir.contains("call void @dm_rt_sleep_ns("));
        assert!(ir.contains("call void @dm_rt_eprint_str("));
        // Duplicate runtime decl dedup check: dm_rt_sleep_ns must only be declared ONCE
        assert_eq!(
            ir.matches("declare void @dm_rt_sleep_ns(").count(),
            1,
            "duplicate declare for @dm_rt_sleep_ns!"
        );

        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "PHASE0_BUILTINS_OK");
    }

    #[test]
    fn stdlib_redesign_phase0_primitives_generics_as_bytes_and_simd() {
        let dm_src = r#"
module Phase0RedesignTest

trait Hashable
  def hash64 -> UInt64
end

trait Equatable
  def equals?(other: Self) -> Bool
end

impl Hashable for Int64
  def hash64 -> UInt64
    (self.to_u64 * 0x9e3779b97f4a7c15_u64) ^ (self.to_u64 >> 32_u64)
  end
end

impl Equatable for Int64
  def equals?(other: Self) -> Bool
    self == other
  end
end

impl Hashable for String
  def hash64 -> UInt64
    h = 0xcbf29ce484222325_u64
    n = self.size.to_int
    i = 0
    while i < n
      h = (h ^ self.byte_at(i).to_u64) * 0x100000001b3_u64
      i += 1
    end
    h
  end
end

impl Equatable for String
  def equals?(other: Self) -> Bool
    self == other
  end
end

struct MiniEntry[K: Hashable + Equatable, V]
  key: K
  val: V
end

impl[K, V] MiniEntry[K, V]
  def matches?(probe: K) -> Bool
    @key.equals?(probe)
  end

  def key_hash -> UInt64
    @key.hash64
  end
end

def main -> Int64
  # 1. Primitive & builtin trait impls + generic bounds monomorphization
  ei = MiniEntry[Int64, String].new(key: 42, val: "answer")
  assert(ei.matches?(42))
  assert(!ei.matches?(99))
  assert(ei.key_hash != 0_u64)

  es = MiniEntry[String, Int64].new(key: "demantoid", val: 7)
  assert(es.matches?("demantoid"))
  assert(!es.matches?("other"))
  assert(es.key_hash != 0_u64)

  # 2. Array[UInt8].as_bytes (zero-copy) & Bytes.to_array round-trip
  arr = Array[UInt8].new
  arr.push!(65_u8)
  arr.push!(66_u8)
  arr.push!(67_u8)
  bv: Bytes = arr.as_bytes
  assert(bv.size == 3_u64)
  assert(bv.byte_at(0) == 65_u8)
  assert(bv.byte_at(2) == 67_u8)
  arr2 = bv.to_array
  assert(arr2.size == 3_u64)
  assert(arr2[1] == 66_u8)

  # 3. Real LLVM SIMD vector intrinsics
  va = FixedArray.filled(0.0)
  vb = FixedArray.filled(0.0)
  va[0] = 1.0
  va[1] = 2.0
  va[2] = 3.0
  va[3] = 4.0
  vb[0] = 10.0
  vb[1] = 20.0
  vb[2] = 30.0
  vb[3] = 40.0
  vsum = Simd.add_f64x4(va, vb)
  assert(vsum[0] == 11.0 && vsum[3] == 44.0)
  dot = Simd.dot_f64x4(va, vb)
  assert(dot == 300.0)

  puts "PHASE0_REDESIGN_OK"
  0
end
"#;
        let checked = check_str(dm_src).expect("typecheck ok");
        let ir = emit_llvm_ir(&checked, &CodegenOptions::default()).expect("ir ok");
        assert!(ir.contains("<4 x double>"), "expected real LLVM <4 x double> SIMD IR");
        assert!(ir.contains("@llvm.vector.reduce.fadd.v4f64"), "expected LLVM vector reduce");
        assert!(ir.contains("@dm_Int64__hash64"), "expected primitive Int64 trait impl");
        assert!(ir.contains("@dm_String__equals_q"), "expected builtin String trait impl");

        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "PHASE0_REDESIGN_OK");
    }

    #[test]
    fn sugar_extend_builtins_and_structs_native() {
        let dm_src = r#"
module SugarExtendTest

struct Duration
  nanos: Int64
end

extend Int64
  def ms -> Duration
    Duration.new(nanos: self * 1_000_000)
  end

  def seconds -> Duration
    Duration.new(nanos: self * 1_000_000_000)
  end

  def kb -> Int64
    self * 1024
  end

  def mb -> Int64
    self * 1024 * 1024
  end
end

extend UInt64
  def kb -> UInt64
    self * 1024_u64
  end
end

extend Duration
  def to_ms -> Int64
    @nanos / 1_000_000
  end
end

def main -> Int64
  d1 = 5.seconds
  d2 = 200.ms
  assert(d1.to_ms == 5000)
  assert(d2.to_ms == 200)
  assert(64.kb == 65536)
  assert(16.mb == 16777216)
  assert(4_u64.kb == 4096_u64)
  puts "EXTEND_OK"
  0
end
"#;
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "EXTEND_OK");
    }

    #[test]
    fn sugar_for_in_ranges_arrays_strings_iterators_and_yield_native() {
        let dm_src = r#"
module SugarForAndYieldTest

struct CountUp
  cur: Int64
  stop: Int64
end

impl CountUp
  def next! -> Option[Int64]
    if @cur < @stop
      v = @cur
      @cur = @cur + 1
      Some(v)
    else
      None
    end
  end
end

struct SpanRange
  lo: Int64
  hi: Int64
end

impl SpanRange
  def each
    i = @lo
    while i <= @hi
      yield i
      i += 1
    end
  end

  def select_vals -> Array[Int64]
    out = Array[Int64].new
    each do |x|
      if yield(x)
        out.push!(x)
      end
    end
    out
  end

  def find_val -> Option[Int64]
    each do |x|
      if yield(x)
        return Some(x)
      end
    end
    None
  end
end

def repeat(n: Int64)
  i = 0
  while i < n
    yield i
    i += 1
  end
end

def main -> Int64
  # 1. for .. in inclusive (.., ..=) and exclusive (...) ranges with break/next
  s_incl = 0
  for i in 1..5
    s_incl += i
  end
  assert(s_incl == 15)

  s_incl2 = 0
  for i in 1..=5
    next if i == 3
    s_incl2 += i
  end
  assert(s_incl2 == 12)

  s_excl = 0
  for i in 0...10
    break if i == 5
    s_excl += i
  end
  assert(s_excl == 10)

  # 2. for in Array[Int64], Array[String], tuple destructuring
  nums = [10, 20, 30, 40]
  sum_arr = 0
  for x in nums
    sum_arr += x
  end
  assert(sum_arr == 100)

  pairs = [(1, 10), (2, 20), (3, 30)]
  psum = 0
  for (a, b) in pairs
    psum += a * b
  end
  assert(psum == 140)

  # 3. for in FixedArray
  fa: FixedArray[Int64, 3] = FixedArray.filled(0)
  fa[0] = 10
  fa[1] = 20
  fa[2] = 30
  fa_sum = 0
  for v in fa
    fa_sum += v
  end
  assert(fa_sum == 60)

  # 4. for in String (yields UInt8 bytes)
  bsum = 0
  for ch in "ABC"
    bsum += ch.to_int
  end
  assert(bsum == 65 + 66 + 67)

  # 5. for in Iterator struct (`next! -> Option[T]`)
  it = CountUp.new(cur: 1, stop: 6)
  it_sum = 0
  for n in it
    it_sum += n
  end
  assert(it_sum == 15)

  # 6. Zero-GC inline `yield` (direct, nested `select_vals` -> `each`, early `return` in `find_val`, `for` via `each`, free `repeat`)
  sr = SpanRange.new(lo: 1, hi: 6)
  evens = sr.select_vals { it % 2 == 0 }
  assert(evens.size == 3_u64)
  assert(evens[0] == 2 && evens[1] == 4 && evens[2] == 6)

  found = sr.find_val { |x| x > 3 }
  assert(found.some? && found.unwrap == 4)
  missing = sr.find_val { |x| x > 100 }
  assert(missing.none?)

  sr_sum = 0
  for x in sr
    next if x == 2
    break if x == 5
    sr_sum += x
  end
  assert(sr_sum == 1 + 3 + 4)

  rep_sum = 0
  repeat(5) do |k|
    rep_sum += k
  end
  assert(rep_sum == 10)

  puts "FOR_AND_YIELD_OK"
  0
end
"#;
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "FOR_AND_YIELD_OK");
    }

    #[test]
    fn sugar_array_builtins_it_and_sym_to_proc_native() {
        let dm_src = r#"
module SugarArrayBuiltinsTest

def main -> Int64
  nums = [1, 2, 3, 4, 5, 6]

  # map changing element type (Int64 -> Int64, String -> UInt64 via &:size)
  doubled = nums.map { it * 2 }
  assert(doubled.size == 6_u64 && doubled[5] == 12)

  words = ["a", "bb", "ccc"]
  lens = words.map(&:size)
  assert(lens.size == 3_u64 && lens[0] == 1_u64 && lens[2] == 3_u64)

  # select & reject
  evens = nums.select { it % 2 == 0 }
  odds = nums.reject { it % 2 == 0 }
  assert(evens.size == 3_u64 && evens[0] == 2 && evens[2] == 6)
  assert(odds.size == 3_u64 && odds[0] == 1 && odds[2] == 5)

  # reduce & inject
  total = nums.reduce(0) { |acc, x| acc + x }
  prod = nums.inject(1) { |acc, x| acc * x }
  assert(total == 21)
  assert(prod == 720)

  # find
  f1 = nums.find { it > 4 }
  f2 = nums.find { it > 99 }
  assert(f1.some? && f1.unwrap == 5)
  assert(f2.none?)

  # any?, all?, none?, count
  assert(nums.any? { it == 4 })
  assert(nums.all? { it > 0 })
  assert(nums.none? { it < 0 })
  assert(!nums.none? { it == 3 })
  assert(nums.count { it > 3 } == 3)

  # flat_map
  fm = [1, 2, 3].flat_map { |x| [x, x * 10] }
  assert(fm.size == 6_u64 && fm[0] == 1 && fm[1] == 10 && fm[5] == 30)

  # take, drop, to_a, contains?
  t3 = nums.take(3)
  d4 = nums.drop(4)
  cp = nums.to_a
  assert(t3.size == 3_u64 && t3[2] == 3)
  assert(d4.size == 2_u64 && d4[0] == 5 && d4[1] == 6)
  assert(cp.size == 6_u64 && cp[0] == 1)
  assert(nums.contains?(4))
  assert(!nums.contains?(42))

  puts "ARRAY_BUILTINS_OK"
  0
end
"#;
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "ARRAY_BUILTINS_OK");
    }

    #[test]
    fn sugar_match_in_coalesce_or_block_swap_with_spread_destructure_native() {
        let dm_src = r##"
module SugarAllCoreTest

struct Config
  host: String
  port: Int64
  tls: Bool
end

struct LazyBox
  val: Option[Int64]
  calls: Int64
end

impl LazyBox
  def compute! -> Int64
    @calls = @calls + 1
    77
  end

  def get_or_init! -> Int64
    @val ??= self.compute!
    @val.unwrap
  end
end

def days_in_month(m: Int64) -> Int64
  case m
  when 2
    28
  when 4, 6, 9, 11
    30
  when 1..12
    31
  when -5..-1
    -1
  when _
    0
  end
end

def classify_char(c: Int64) -> Int64
  match c
  when 0...10
    1
  when 10..=20
    2
  when -1
    -1
  when _
    99
  end
end

def try_or_block_diverge(o: Option[Int64]) -> Int64
  v = o or do
    x = 100
    return x + 1
  end
  v * 2
end

def try_or_block_value(o: Option[Int64]) -> Int64
  v = o or do
    base = 40
    base + 2
  end
  v
end

def double_it(x: Int64) -> Int64
  x * 2
end

def add_ten(x: Int64) -> Int64
  x + 10
end

def main -> Int64
  # 1. case/match with Or, Range (.., ..=, ...), negative literals
  assert(days_in_month(2) == 28)
  assert(days_in_month(4) == 30)
  assert(days_in_month(11) == 30)
  assert(days_in_month(7) == 31)
  assert(days_in_month(-3) == -1)
  assert(days_in_month(99) == 0)
  assert(classify_char(9) == 1)
  assert(classify_char(10) == 2)
  assert(classify_char(20) == 2)
  assert(classify_char(-1) == -1)

  # 2. `in` / `not in` / `!in` (Range, Tuple, Array, String)
  assert(5 in 1..10)
  assert(10 in 1..=10)
  assert(!(10 in 1...10))
  assert(99 not in 1..10)
  assert(5 in (2, 3, 5, 7))
  assert(4 not in (2, 3, 5, 7))
  arr = [10, 20, 30]
  assert(20 in arr)
  assert(25 not in arr)
  assert("bar" in "foobar")
  assert("baz" not in "foobar")

  # 3. Lazy `??=` on local & @field
  opt: Option[Int64] = None
  opt ??= 42
  opt ??= 99
  assert(opt.unwrap == 42)
  lb = LazyBox.new(val: None, calls: 0)
  assert(lb.get_or_init! == 77)
  assert(lb.get_or_init! == 77)
  assert(lb.calls == 1)

  # 4. `or do ... end` (both diverging and value-returning)
  assert(try_or_block_diverge(Some(5)) == 10)
  assert(try_or_block_diverge(None) == 101)
  assert(try_or_block_value(Some(7)) == 7)
  assert(try_or_block_value(None) == 42)

  # 5. Parallel multi-assign / swap (locals, strings, loop fib, array elements)
  a = 1
  b = 2
  a, b = b, a
  assert(a == 2 && b == 1)

  s1 = "hello"
  s2 = "world"
  s1, s2 = s2, s1
  assert(s1 == "world" && s2 == "hello")

  f0 = 0
  f1 = 1
  k = 0
  while k < 10
    f0, f1 = f1, f0 + f1
    k += 1
  end
  assert(f0 == 55)

  sw = [10, 20, 30]
  sw[0], sw[2] = sw[2], sw[0]
  assert(sw[0] == 30 && sw[2] == 10)

  # 6. Struct update `with { ... }` (clones non-updated String safely!)
  cfg = Config.new(host: "localhost", port: 8080, tls: false)
  port = 9090
  cfg2 = cfg with { port:, tls: true }
  assert(cfg.port == 8080 && !cfg.tls && cfg.host == "localhost")
  assert(cfg2.port == 9090 && cfg2.tls && cfg2.host == "localhost")

  # 7. Struct field destructuring (`{ host, port } = cfg`, `{ host: h, port: p } = cfg2`)
  { host, port: p1 } = cfg
  assert(host == "localhost" && p1 == 8080)
  { host: h2, tls } = cfg2
  assert(h2 == "localhost" && tls)

  # 8. Array spread `[...a, x, ...b]` (Int64 and String)
  left = [1, 2]
  right = [4, 5]
  merged = [...left, 3, ...right]
  assert(merged.size == 5_u64 && merged[0] == 1 && merged[2] == 3 && merged[4] == 5)

  sl = ["a", "b"]
  sr = ["d"]
  smerged = [...sl, "c", ...sr]
  assert(smerged.size == 4_u64 && smerged[0] == "a" && smerged[2] == "c" && smerged[3] == "d")

  # 9. Ternary, chained comparisons, pipeline |>, raw strings
  x = 5
  tval = (0 <= x < 10) ? 100 : 200
  assert(tval == 100)
  pval = 5 |> double_it |> add_ten
  assert(pval == 20)
  raw1 = r"a\nb"
  raw2 = r#"say "hi""#
  assert(raw1.size == 4_u64)
  assert(raw2.size == 8_u64)

  puts "SUGAR_ALL_CORE_OK"
  0
end
"##;
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "SUGAR_ALL_CORE_OK");
    }

    #[test]
    fn sugar_default_traits_enumerable_and_map_lit_native() {
        let dm_src = r#"
module SugarDefaultTraitsAndMapTest

trait Enumerable[T]
  def each

  def to_a -> Array[T]
    out = Array[T].new
    each do |x|
      out.push!(x)
    end
    out
  end

  def select -> Array[T]
    out = Array[T].new
    each do |x|
      if yield(x)
        out.push!(x)
      end
    end
    out
  end

  def reject -> Array[T]
    out = Array[T].new
    each do |x|
      if !yield(x)
        out.push!(x)
      end
    end
    out
  end

  def map[U] -> Array[U]
    out = Array[U].new
    each do |x|
      out.push!(yield(x))
    end
    out
  end

  def reduce[A](init: A) -> A
    acc = init
    each do |x|
      acc = yield(acc, x)
    end
    acc
  end

  def find -> Option[T]
    each do |x|
      if yield(x)
        return Some(x)
      end
    end
    None
  end

  def any? -> Bool
    each do |x|
      if yield(x)
        return true
      end
    end
    false
  end

  def all? -> Bool
    each do |x|
      if !yield(x)
        return false
      end
    end
    true
  end

  def none? -> Bool
    !any? { |x| yield(x) }
  end

  def count -> Int64
    n = 0
    each do |x|
      if yield(x)
        n += 1
      end
    end
    n
  end

  def each_with_index
    i = 0
    each do |x|
      yield(x, i)
      i += 1
    end
  end

  def take(n: Int64) -> Array[T]
    out = Array[T].new
    i = 0
    each do |x|
      break if i >= n
      out.push!(x)
      i += 1
    end
    out
  end

  def drop(n: Int64) -> Array[T]
    out = Array[T].new
    i = 0
    each do |x|
      if i >= n
        out.push!(x)
      end
      i += 1
    end
    out
  end
end

struct NumSpan
  lo: Int64
  hi: Int64
end

impl Enumerable[Int64] for NumSpan
  def each
    i = @lo
    while i <= @hi
      yield i
      i += 1
    end
  end
end

struct MiniBag[T]
  items: Array[T]
end

impl[T] Enumerable[T] for MiniBag[T]
  def each
    i = 0
    n = @items.size.to_int
    while i < n
      yield @items[i]
      i += 1
    end
  end
end

# Minimal generic Map[K, V] for testing MapLit `{ k => v }` + `m[k]` + `m[k] = v` + `k in m`
struct Map[K, V]
  keys: Array[K]
  vals: Array[V]
end

impl[K, V] Map[K, V]
  def with_capacity(n: Int64) -> Map[K, V]
    Map[K, V].new(keys: Array[K].new, vals: Array[V].new)
  end

  def set!(k: K, v: V)
    i = 0
    n = @keys.size.to_int
    while i < n
      if @keys[i] == k
        @vals[i] = v
        return
      end
      i += 1
    end
    @keys.push!(k)
    @vals.push!(v)
  end

  def get(k: K) -> Option[V]
    i = 0
    n = @keys.size.to_int
    while i < n
      if @keys[i] == k
        return Some(@vals[i])
      end
      i += 1
    end
    None
  end

  def has_key?(k: K) -> Bool
    i = 0
    n = @keys.size.to_int
    while i < n
      if @keys[i] == k
        return true
      end
      i += 1
    end
    false
  end

  def size -> Int64
    @keys.size.to_int
  end
end

def main -> Int64
  # 1. Non-generic struct inheriting ALL Enumerable[Int64] default methods!
  sp = NumSpan.new(lo: 1, hi: 6)
  a = sp.to_a
  assert(a.size == 6_u64 && a[0] == 1 && a[5] == 6)

  evens = sp.select { it % 2 == 0 }
  odds = sp.reject { it % 2 == 0 }
  assert(evens.size == 3_u64 && evens[2] == 6)
  assert(odds.size == 3_u64 && odds[0] == 1)

  sq = sp.map { |x| x * x }
  assert(sq.size == 6_u64 && sq[5] == 36)

  sum = sp.reduce(0) { |acc, x| acc + x }
  assert(sum == 21)

  f = sp.find { it > 4 }
  assert(f.some? && f.unwrap == 5)
  assert(sp.any? { it == 3 })
  assert(sp.all? { it > 0 })
  assert(sp.none? { it < 0 })
  assert(sp.count { it > 3 } == 3)

  weighted = 0
  sp.each_with_index do |x, idx|
    weighted += x * idx
  end
  # 1*0 + 2*1 + 3*2 + 4*3 + 5*4 + 6*5 = 0+2+6+12+20+30 = 70
  assert(weighted == 70)

  t3 = sp.take(3)
  d4 = sp.drop(4)
  assert(t3.size == 3_u64 && t3[2] == 3)
  assert(d4.size == 2_u64 && d4[0] == 5 && d4[1] == 6)

  # 2. Generic struct MiniBag[Int64] inheriting Enumerable[T] default methods!
  bag = MiniBag[Int64].new(items: [10, 20, 30, 40])
  bag_a = bag.to_a
  assert(bag_a.size == 4_u64 && bag_a[3] == 40)
  big = bag.select { it >= 25 }
  assert(big.size == 2_u64 && big[0] == 30 && big[1] == 40)
  bag_sum = bag.reduce(0) { |acc, x| acc + x }
  assert(bag_sum == 100)

  # 3. Map literal `{ k => v }` + `m[k]` + `m[k] = v` + `k in m`
  m = { "a" => 10, "b" => 20 }
  assert(m.size == 2)
  assert("a" in m)
  assert("z" not in m)
  assert(m["b"].unwrap == 20)
  m["c"] = 30
  assert(m.size == 3 && m["c"].unwrap == 30)

  puts "DEFAULT_TRAITS_AND_MAP_OK"
  0
end
"#;
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "DEFAULT_TRAITS_AND_MAP_OK");
    }

    #[test]
    fn sugar_ts_default_params_and_option_narrowing_native() {
        let dm_src = r#"
module SugarTsErgonomicsTest

def connect(host: Str, port: Int64 = 8080, retries: Int64 = 3) -> Int64
  port + retries + host.size.to_int
end

def add_default[T](a: T, b: Int64 = 10) -> Int64
  b
end

def unwrap_early_nil(x: Option[Int64]) -> Int64
  return -1 if x == nil
  x + 10
end

def unwrap_early_none_method(x: Option[Int64]) -> Int64
  return -2 if x.none?
  x * 2
end

def unwrap_if_ne_nil(x: Option[Int64]) -> Int64
  if x != nil
    x + 5
  else
    0
  end
end

def unwrap_if_eq_nil_else(x: Option[Int64]) -> Int64
  if x == nil
    -9
  else
    x + 1
  end
end

def unwrap_if_block_return(x: Option[Int64]) -> Int64
  if x == nil
    return -3
  end
  x + 100
end

def reassign_after_narrow(opt: Option[Int64]) -> Int64
  x = opt
  return -1 if x == nil
  v = x + 1
  x = None
  if x.none?
    v
  else
    -999
  end
end

def main -> Int64
  # 1. Default parameters (all omitted, partial omitted, named override, all provided)
  assert(connect("abc") == 8080 + 3 + 3)
  assert(connect("abc", 9000) == 9000 + 3 + 3)
  assert(connect("abc", retries: 7) == 8080 + 7 + 3)
  assert(connect("abc", 443, 1) == 443 + 1 + 3)
  assert(add_default(1) == 10)
  assert(add_default(1, 25) == 25)

  # 2. Control-flow Option[T] narrowing (zero-copy GEP + safe reassignment!)
  assert(unwrap_early_nil(None) == -1)
  assert(unwrap_early_nil(Some(5)) == 15)
  assert(unwrap_early_none_method(None) == -2)
  assert(unwrap_early_none_method(Some(7)) == 14)
  assert(unwrap_if_ne_nil(None) == 0)
  assert(unwrap_if_ne_nil(Some(8)) == 13)
  assert(unwrap_if_eq_nil_else(None) == -9)
  assert(unwrap_if_eq_nil_else(Some(9)) == 10)
  assert(unwrap_if_block_return(None) == -3)
  assert(unwrap_if_block_return(Some(4)) == 104)
  assert(reassign_after_narrow(None) == -1)
  assert(reassign_after_narrow(Some(41)) == 42)

  puts "TS_ERGONOMICS_OK"
  0
end
"#;
        let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
        assert_eq!(stdout, "TS_ERGONOMICS_OK");
    }

    #[test]
    fn sugar_edge_cases_o0_o3_tuple_yield_override_and_aggregate_narrowing() {
        let dm_src = r#"
module SugarEdgeCasesTest

trait Enumerable[T]
  def each

  def map[U] -> Array[U]
    out = Array[U].new
    each do |x|
      out.push!(yield(x))
    end
    out
  end

  def flat_map[U] -> Array[U]
    out = Array[U].new
    each do |x|
      sub = yield(x)
      for y in sub
        out.push!(y)
      end
    end
    out
  end

  def min_by[K] -> Option[T]
    best: Option[T] = None
    best_key: Option[K] = None
    each do |x|
      k = yield(x)
      if best_key.none?
        best = Some(x)
        best_key = Some(k)
      else
        if k < best_key.unwrap
          best = Some(x)
          best_key = Some(k)
        end
      end
    end
    best
  end

  def max_by[K] -> Option[T]
    best: Option[T] = None
    best_key: Option[K] = None
    each do |x|
      k = yield(x)
      if best_key.none?
        best = Some(x)
        best_key = Some(k)
      else
        if k > best_key.unwrap
          best = Some(x)
          best_key = Some(k)
        end
      end
    end
    best
  end

  def size_hint -> Int64
    n = 0
    each do |_x|
      n += 1
    end
    n
  end
end

struct PairList[K, V]
  ks: Array[K]
  vs: Array[V]
end

impl[K, V] Enumerable[(K, V)] for PairList[K, V]
  def each
    i = 0
    n = @ks.size.to_int
    while i < n
      yield((@ks[i], @vs[i]))
      i += 1
    end
  end
end

struct OverriddenSpan
  lo: Int64
  hi: Int64
end

impl Enumerable[Int64] for OverriddenSpan
  def each
    i = @lo
    while i <= @hi
      yield i
      i += 1
    end
  end

  # Override default trait method: must win over Enumerable#size_hint!
  def size_hint -> Int64
    999
  end
end

struct Greeter
  prefix: String
end

impl Greeter
  def score(mult: Int64 = 10, bonus: Int64 = 5) -> Int64
    @prefix.size.to_int * mult + bonus
  end
end

def early_return_from_caller_block(sp: OverriddenSpan) -> Int64
  sp.each do |x|
    return x * 10 if x == 4
  end
  -1
end

def narrow_agg_string(s: Option[String]) -> Int64
  return -1 if s == nil
  s.size.to_int
end

def narrow_agg_if(s: Option[String]) -> Int64
  if s.some?
    s.size.to_int + 100
  else
    0
  end
end

def main -> Int64
  # 1. Enumerable[(K, V)] auto-destructuring in `for (k, v) in pl` and `pl.each { |k, v| ... }`
  pl = PairList[Int64, Int64].new(ks: [1, 2, 3], vs: [10, 20, 30])
  s1 = 0
  for (k, v) in pl
    s1 += k * v
  end
  assert(s1 == 140)

  s2 = 0
  pl.each do |k, v|
    s2 += k + v
  end
  assert(s2 == 66)

  # 2. Enumerable#map[U] changing element type (Int64 -> String), flat_map, min_by, max_by
  sp = OverriddenSpan.new(lo: 1, hi: 5)
  strs = sp.map { |x| "n#{x}" }
  assert(strs.size == 5_u64 && strs[0] == "n1" && strs[4] == "n5")

  fm = sp.flat_map { |x| [x, x * 10] }
  assert(fm.size == 10_u64 && fm[0] == 1 && fm[1] == 10 && fm[9] == 50)

  mn = sp.min_by { |x| (x - 3) * (x - 3) }
  mx = sp.max_by { |x| x * 2 }
  assert(mn.some? && mn.unwrap == 3)
  assert(mx.some? && mx.unwrap == 5)

  # 3. Override wins over default trait method
  assert(sp.size_hint == 999)

  # 4. Early `return` inside caller block passed to `each`
  assert(early_return_from_caller_block(sp) == 40)

  # 5. Aggregate Option[String] control-flow narrowing
  assert(narrow_agg_string(None) == -1)
  assert(narrow_agg_string(Some("hello")) == 5)
  assert(narrow_agg_if(None) == 0)
  assert(narrow_agg_if(Some("abc")) == 103)

  # 6. Default params on struct method
  g = Greeter.new(prefix: "hi")
  assert(g.score == 25)
  assert(g.score(3) == 11)
  assert(g.score(bonus: 1) == 21)

  # 7. `for` loop inside `task_scope` / `s.spawn`
  par_res = task_scope do |s|
    h = s.spawn do
      acc = 0
      for i in 1..10
        acc += i
      end
      acc
    end
    h.join
  end
  assert(par_res == 55)

  puts "EDGE_CASES_OK"
  0
end
"#;
        let stdout_o0 = compile_and_run_v02(
            dm_src,
            CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
        );
        assert_eq!(stdout_o0, "EDGE_CASES_OK");
        let stdout_o3 = compile_and_run_v02(
            dm_src,
            CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
        );
        assert_eq!(stdout_o3, "EDGE_CASES_OK");
    }

    #[test]
    fn regression_codegen_layouts_drops_floats_shifts_consts_if_match_and_ranges() {
        let dm_src = r#"
module CodegenAuditRegressions

# 1. Forward-referenced nested struct + struct containing large PayloadEnum + generic Drop field
struct OuterWrap
  big: BigPayload
  inner: InnerStruct
  boxed: BoxDrop[Int64]
  tail: Int64
end

struct InnerStruct
  a: Int64
  b: Int64
  c: Int64
end

enum BigPayload = Quad(Int64, Int64, Int64, Int64) | Held(DropTag) | Empty

struct DropTag
  id: Int64
end

impl Drop for DropTag
  def drop!
    puts "DROP_TAG:#{@id}"
  end
end

struct BoxDrop[T]
  v: T
end

impl[T] Drop for BoxDrop[T]
  def drop!
    puts "DROP_BOX"
  end
end

# 2. Typed & non-Int64 constants (including negative const, Float64, Bool, Str, UInt8)
const NEG_CONST: Int64 = -7
const PI_CONST: Float64 = 3.25
const FLAG_CONST: Bool = true
const MSG_CONST: Str = "hi"
const MASK_U8: UInt8 = 0x0F_u8

# 3. `if` expression where `then` branch terminates (`return`) and `else` produces a value
def if_then_returns(c: Bool) -> Int64
  x = if c
    return 99
  else
    42
  end
  x + 1
end

# 4. Nested tuple & variant patterns in `match` + untyped `None` in first arm
def classify_pair(a: Int64, b: Int64) -> Int64
  match (a, b)
    when (0, 0) then 10
    when (x, 0) then 100 + x
    when (0, y) then 200 + y
    when _ then a + b
  end
end

def classify_opt(o: Option[Int64]) -> Int64
  match o
    when Some(0) then 777
    when Some(v) then v
    when None then -1
  end
end

def match_none_first(k: Int64) -> Option[Int64]
  r = match k
    when 0 then None
    when _ then Some(k * 10)
  end
  r
end

def payload_enum_scope -> Unit
  p = BigPayload::Held(DropTag.new(id: 55))
  match p
    when BigPayload::Held(t) then assert(t.id == 55)
    when _ then assert(false)
  end
end

def nested_struct_copy(w: OuterWrap) -> Int64
  w.inner.a + w.inner.b + w.inner.c + w.tail
end

def main -> Int64
  # Check forward-referenced nested struct + PayloadEnum layout (no memcpy truncation!)
  let_scope_res = if true
    w = OuterWrap.new(
      big: BigPayload::Quad(10, 20, 30, 40),
      inner: InnerStruct.new(a: 1, b: 2, c: 3),
      boxed: BoxDrop[Int64].new(v: 8),
      tail: 100
    )
    nested_struct_copy(w)
  else
    0
  end
  assert(let_scope_res == 106)

  # Check PayloadEnum RAII Drop!
  payload_enum_scope()

  # Check FloatLit suffixes (`_f32` / `_f64`), Float `Rem` (`%`), and `Float32` arithmetic
  f32_a: Float32 = 1.5_f32
  f32_b: Float32 = 2.5_f32
  f32_sum = f32_a + f32_b
  assert(f32_sum.to_f64 == 4.0)
  f64_rem = 7.5_f64 % 2.0_f64
  assert(f64_rem == 1.5)

  # Check integer shift width (`UInt8 << Int64` stays `UInt8`, truncating overflow)
  sh_u8: UInt8 = 0x80_u8 << 1
  assert(sh_u8 == 0_u8)
  sh_u8_ok: UInt8 = 1_u8 << 4
  assert(sh_u8_ok == 16_u8)

  # Check unsigned comparison (`0 < UInt64::MAX` must use unsigned `ult`, not signed `slt`)
  assert(0 < UInt64::MAX)

  # Check unsigned `.abs` preserves high-bit unsigned values
  assert(UInt64::MAX.abs == UInt64::MAX)
  neg_i32: Int32 = -12_i32
  assert(neg_i32.abs == 12_i32)

  # Check typed & non-Int64 constants
  assert(NEG_CONST == -7)
  assert(PI_CONST == 3.25)
  assert(FLAG_CONST)
  assert(MSG_CONST == "hi")
  assert((0xFF_u8 & MASK_U8) == 0x0F_u8)

  # Check `if` when `then` branch terminates
  assert(if_then_returns(true) == 99)
  assert(if_then_returns(false) == 43)

  # Check nested tuple & variant patterns + untyped None in first match arm
  assert(classify_pair(0, 0) == 10)
  assert(classify_pair(5, 0) == 105)
  assert(classify_pair(0, 7) == 207)
  assert(classify_pair(3, 4) == 7)
  assert(classify_opt(Some(0)) == 777)
  assert(classify_opt(Some(12)) == 12)
  assert(classify_opt(None) == -1)
  assert(match_none_first(0).none?)
  assert(match_none_first(4).unwrap == 40)

  # Check inclusive string/str slicing `..=` and `String` indexing
  s_owned: String = "abcdef".to_string
  assert(s_owned[0] == 97_u8)
  assert(s_owned[1..=3] == "bcd")
  assert("abcdef".as_str[0..=2] == "abc")

  # Check StringBuf << Char, sb.push!(Char), string interpolation with Char, and puts(Char)
  sb = StringBuf.new
  sb << 'A'
  sb << 'B'
  sb.push!('C')
  ch_var: Char = 'D'
  sb << ch_var
  assert(sb.as_str == "ABCD")
  interp_ch = "ch=#{ch_var}!"
  assert(interp_ch == "ch=D!")
  puts('Q')

  # Check inclusive Range loop up to `UInt8::MAX` (255) without wraparound infinite loop!
  u8_count = 0
  for b in 250_u8..=255_u8
    u8_count += 1
  end
  assert(u8_count == 6)

  puts "AUDIT_REGRESSIONS_OK"
  0
end
"#;
        let expected = "DROP_BOX\nDROP_TAG:55\nQ\nAUDIT_REGRESSIONS_OK";
        let stdout_o0 = compile_and_run_v02(
            dm_src,
            CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
        );
        assert_eq!(stdout_o0, expected);
        let stdout_o3 = compile_and_run_v02(
            dm_src,
            CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
        );
        assert_eq!(stdout_o3, expected);
    }

    #[test]
    fn regression_module_qualified_struct_static_methods_and_constructors() {
        let helper_src = r#"
module ModHelper

pub struct Widget
  val: Int64
end

impl Widget
  pub def zero -> Widget
    Widget.new(val: 0)
  end

  pub def from_val(v: Int64) -> Widget
    Widget.new(val: v * 2)
  end

  pub def list_two -> Array[Widget]
    out = Array[Widget].new
    out.push!(Widget.new(val: 10))
    out.push!(Widget.new(val: 20))
    out
  end

  pub def value -> Int64
    @val
  end
end

pub def add_one(x: Int64) -> Int64
  x + 1
end
"#;
        let main_src = r#"
module MainMod

import ModHelper as helper

def main -> Int64
  w0 = helper.Widget.zero
  w1 = helper.Widget.from_val(21)
  w2 = helper.Widget.new(val: 5)
  arr = helper.Widget.list_two
  assert(w0.value == 0)
  assert(w1.value == 42)
  assert(w2.value == 5)
  assert(arr[0].value == 10)
  assert(arr[1].value == 20)
  assert(helper.add_one(41) == 42)
  puts "MOD_QUAL_STATIC_OK"
  0
end
"#;
        let helper_prog = check_str(helper_src).expect("parse helper").program;
        let main_prog = check_str(main_src).expect("parse main").program;
        let mut aliases = HashMap::new();
        aliases.insert("helper".to_string(), "ModHelper".to_string());
        let checked = demantoid_typeck::check_with_imports_and_aliases(
            main_prog,
            vec![helper_prog],
            aliases,
        )
        .unwrap_or_else(|errs| panic!("typecheck failed: {errs:?}"));

        let rt_path = resolve_rust_runtime_lib(Some(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        ))
        .expect("demantoid-rt staticlib must be resolvable or buildable");
        for level in [OptLevel::O0, OptLevel::O3] {
            let opts = CodegenOptions::for_level(level, TargetArch::X86_64);
            let bin_path = std::env::temp_dir().join(format!(
                "dm_modqual_bin_{}_{}",
                std::process::id(),
                TMP_SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            compile_to_native(&checked, &opts, &rt_path, &bin_path, None, None)
                .unwrap_or_else(|e| panic!("native compile ({level:?}) failed: {e:?}"));
            let run = Command::new(&bin_path).output().expect("execute binary");
            let _ = std::fs::remove_file(&bin_path);
            assert!(
                run.status.success(),
                "binary ({level:?}) exited with {:?}\nstdout:\n{}\nstderr:\n{}",
                run.status.code(),
                String::from_utf8_lossy(&run.stdout),
                String::from_utf8_lossy(&run.stderr)
            );
            assert_eq!(
                String::from_utf8_lossy(&run.stdout).trim(),
                "MOD_QUAL_STATIC_OK"
            );
        }
    }

    #[test]
    fn verification_driven_llvm23_ir_soundness_and_o0_vs_o3_equivalence() {
        let dm_src = r##"
module VerifyOptShowcase
  no_alloc

type PositiveU64 = UInt64 where self > 0
type BasisPoints = UInt64 where self <= 10_000
type NonZeroI64  = Int64  where self != 0

struct BoundedCounter
  val: Int64
  limit: Int64
  invariant @val >= 0 && @val <= @limit
  invariant forall k in 0..4: k >= 0
end

impl BoundedCounter
  def make(limit: Int64) -> BoundedCounter
    BoundedCounter.new(val: 0, limit: limit)
  end

  verified total def get_val -> res: Int64
    ensures res >= 0
    @val
  end

  verified total def check_invariant_branch -> Int64
    if @val < 0
      return 999_999
    end
    @val
  end
end

verified total def inspect_counter(c: BoundedCounter) -> Int64
  if c.val < 0
    return 888_888
  end
  c.val + 1
end

verified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  a / b
end

verified total def fee_plus_one(bps: BasisPoints) -> res: UInt64
  ensures res >= 1_u64 && res <= 10_001_u64
  bps + 1_u64
end

verified total def call_verified_ensures(bps: BasisPoints) -> UInt64
  r = fee_plus_one(bps)
  if r == 0_u64
    return 777_777_u64
  end
  r
end

verified total def sum_verified_while(n: Int64 where 0 <= n <= 1000) -> res: Int64
  ensures res >= 0
  acc = 0
  i = 0
  while i < n
    invariant i >= 0 && i <= n
    decreases n - i
    acc += i
    i += 1
  end
  acc
end

def unverified_div_and_add(a: Int64, b: Int64) -> Int64
  requires b != 0
  if b == 0
    return 123_456
  end
  (a + b) / b
end

def main -> Int64
  c = BoundedCounter.make(50)
  v1 = c.get_val
  v2 = c.check_invariant_branch
  v3 = inspect_counter(c)
  d = safe_div(100, 4)
  f = call_verified_ensures(250_u64)
  s = sum_verified_while(100)
  u = unverified_div_and_add(20, 5)
  puts v1
  puts v2
  puts v3
  puts d
  puts f
  puts s
  puts u
  0
end
"##;
        let checked = check_str(dm_src).expect("typecheck ok");
        let mut opts_o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
        opts_o3.runtime_contracts = false;
        opts_o3.emit_opt_report = true;
        let (ir, stats) = emit_llvm_ir_with_stats(&checked, &opts_o3).expect("ir ok");

        // 1. Positive IR assertions for all verification-driven optimizations
        assert!(ir.contains("range(i64 1, 0)"), "NonZeroI64/Positive range missing:\n{ir}");
        assert!(ir.contains("range(i64 0, 10001)"), "BasisPoints range missing:\n{ir}");
        assert!(ir.contains("range(i64 1, 10002)"), "fee_plus_one return range missing:\n{ir}");
        assert!(ir.contains("range(i64 0, 1001)"), "inline where 0<=n<=1000 range missing:\n{ir}");
        assert!(ir.contains("noundef"), "noundef missing");
        assert!(ir.contains("nonnull dereferenceable("), "nonnull dereferenceable missing");
        assert!(ir.contains("nofree"), "nofree missing");
        assert!(ir.contains("nosync"), "nosync missing");
        assert!(ir.contains("willreturn"), "willreturn missing");
        assert!(ir.contains("call void @llvm.assume(i1 "), "llvm.assume missing");
        assert!(ir.contains("add nuw i64"), "proven nuw on BasisPoints + 1 missing");
        assert!(ir.contains("add nsw i64"), "proven nsw on verified while step missing");
        assert!(ir.contains("!\"llvm.loop.vectorize.enable\", i1 true"), "verified while loop vectorize md missing");

        assert!(stats.assumes_emitted >= 6);
        assert!(stats.range_attrs_emitted >= 4);
        assert!(stats.deref_nonnull_params >= 3);
        assert!(stats.nofree_fns_detected >= 5);
        assert!(stats.nsw_nuw_ops >= 2);
        assert!(stats.struct_invariants_assumed >= 2);
        assert!(stats.callee_ensures_assumed >= 1);
        assert!(stats.refinements_assumed >= 2);
        assert!(stats.verified_while_loops >= 1);

        // 2. Negative soundness assertions:
        //    - Static method `BoundedCounter::make` MUST NOT get `nonnull` on `%self`!
        let make_line = ir
            .lines()
            .find(|l| l.contains("@dm_BoundedCounter__make("))
            .expect("make fn line");
        assert!(
            !make_line.contains("nonnull %self") && !make_line.contains("dereferenceable(16) align 8 %self"),
            "static method `make` must NOT mark %self nonnull/dereferenceable: {make_line}"
        );
        //    - Instance method `BoundedCounter::get_val` MUST get `nonnull dereferenceable(16) align 8 %self`!
        let get_val_line = ir
            .lines()
            .find(|l| l.contains("@dm_BoundedCounter__get_val("))
            .expect("get_val fn line");
        assert!(
            get_val_line.contains("nonnull dereferenceable(16) align 8 %self"),
            "instance method `get_val` should have nonnull dereferenceable(16) align 8 %self: {get_val_line}"
        );
        //    - Unverified `unverified_div_and_add` MUST NOT emit `@llvm.assume` or `range(` or `add nsw`!
        let unv_start = ir.find("@dm_fn_unverified_div_and_add(").expect("unv fn");
        let unv_end = ir[unv_start..].find("\n}\n").map(|o| unv_start + o).unwrap();
        let unv_ir = &ir[unv_start..unv_end];
        assert!(!unv_ir.contains("@llvm.assume"), "unverified fn must NOT emit assume:\n{unv_ir}");
        assert!(!unv_ir.contains("range("), "unverified fn must NOT emit range:\n{unv_ir}");
        assert!(!unv_ir.contains("add nsw") && !unv_ir.contains("add nuw"), "arbitrary user add must NOT emit nsw/nuw:\n{unv_ir}");

        // 3. Real LLVM 23 `opt` + `llc` native compilation & O0 vs O3 semantic equivalence!
        let rt_path = resolve_rust_runtime_lib(Some(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        ))
        .expect("demantoid-rt staticlib must be resolvable or buildable");
        let pid = std::process::id();
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let bin_o0 = std::env::temp_dir().join(format!("dm_vopt_o0_{pid}_{seq}"));
        let bin_o3 = std::env::temp_dir().join(format!("dm_vopt_o3_{pid}_{seq}"));
        let opt_ll = std::env::temp_dir().join(format!("dm_vopt_o3_{pid}_{seq}.ll"));

        let opts_o0 = CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64);
        compile_to_native(&checked, &opts_o0, &rt_path, &bin_o0, None, None)
            .expect("O0 native compile ok");
        let o3_stats = compile_to_native_full(
            &checked,
            &opts_o3,
            &rt_path,
            &EmitTargets {
                output_path: &bin_o3,
                emit_llvm: Some(&opt_ll),
                emit_llvm_unopt: None,
                emit_bc: None,
                emit_asm: None,
            },
        )
        .expect("O3 verified native compile ok");

        let out_o0 = Command::new(&bin_o0).output().expect("run O0");
        let out_o3 = Command::new(&bin_o3).output().expect("run O3");
        let post_opt_ir = std::fs::read_to_string(&opt_ll).expect("read post-opt ll");
        let _ = std::fs::remove_file(&bin_o0);
        let _ = std::fs::remove_file(&bin_o3);
        let _ = std::fs::remove_file(&opt_ll);

        assert!(out_o0.status.success());
        assert!(out_o3.status.success());
        assert_eq!(out_o0.stdout, out_o3.stdout, "O0 and O3 verified outputs MUST match!");
        assert_eq!(
            String::from_utf8_lossy(&out_o3.stdout).trim(),
            "0\n0\n1\n25\n251\n4950\n5"
        );

        // 4. Proof of real LLVM 23 dead-branch elimination from struct invariants & callee ensures!
        assert!(
            !post_opt_ir.contains("999999"),
            "struct invariant on self should eliminate `return 999_999` in post-opt IR!"
        );
        assert!(
            !post_opt_ir.contains("888888"),
            "struct invariant on param should eliminate `return 888_888` in post-opt IR!"
        );
        assert!(
            !post_opt_ir.contains("777777"),
            "callee ensures / range attr should eliminate `return 777_777` in post-opt IR!"
        );
        assert!(
            o3_stats.ir_lines_after < o3_stats.ir_lines_before,
            "O3 LLVM optimization should reduce IR lines ({} -> {})",
            o3_stats.ir_lines_before,
            o3_stats.ir_lines_after
        );
    }

    #[test]
    fn extern_spec_ensures_emits_range_and_callsite_assume_and_passes_llvm23_opt() {
        let dm_src = r#"
module ExternSpecOptTest

extern_spec("libc")
  def c_abs(x: Int32) -> res: Int32 as "abs"
    ensures res >= 0_i32
  end
  def c_fd_op(fd: Int32) -> res: Int64 as "dm_fake_fd_op"
    ensures res >= -1
  end
end

verified def use_abs(x: Int32) -> Int32
  r = trusted(reason: "pure libc abs") do
    libc.c_abs(x)
  end
  if r < 0_i32
    return 654_321_i32
  end
  r
end

def use_fd(fd: Int32) -> Int64
  r = trusted(reason: "extern fd op") do
    libc.c_fd_op(fd)
  end
  if r < -1
    return 543_210
  end
  r
end
"#;
        let checked = check_str(dm_src).expect("typecheck ok");
        let mut opts = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
        opts.runtime_contracts = false;
        let (ir, stats) = emit_llvm_ir_with_stats(&checked, &opts).expect("ir ok");

        assert!(
            ir.contains("declare range(i32 0, -2147483648) i32 @abs(i32)"),
            "extern_spec `abs` should get return range attribute:\n{ir}"
        );
        assert!(
            ir.contains("declare range(i64 -1, -9223372036854775808) i64 @dm_fake_fd_op(i32)"),
            "extern_spec `dm_fake_fd_op` should get return range attribute:\n{ir}"
        );
        assert!(ir.contains("call void @llvm.assume(i1 "));
        assert!(stats.callee_ensures_assumed >= 2);
        assert!(stats.range_attrs_emitted >= 2);

        // Pipe through real LLVM 23 `opt -passes=default<O3>` to confirm 100% IR validity
        // AND prove both dead branches (`654321` and `543210`) are eliminated!
        let pid = std::process::id();
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let raw_ll = std::env::temp_dir().join(format!("dm_ext_opt_{pid}_{seq}.ll"));
        std::fs::write(&raw_ll, &ir).unwrap();
        let opt_out = Command::new("opt")
            .args(["-passes=default<O3>", "-S", raw_ll.to_str().unwrap(), "-o", "-"])
            .output()
            .expect("run llvm 23 opt");
        let _ = std::fs::remove_file(&raw_ll);
        assert!(
            opt_out.status.success(),
            "LLVM 23 opt failed:\n{}",
            String::from_utf8_lossy(&opt_out.stderr)
        );
        let opt_ir = String::from_utf8_lossy(&opt_out.stdout);
        assert!(!opt_ir.contains("654321"), "dead branch from extern_spec abs ensures must be eliminated:\n{opt_ir}");
        assert!(!opt_ir.contains("543210"), "dead branch from extern_spec fd ensures must be eliminated:\n{opt_ir}");
    }

    #[test]
    fn regression_soundness_all_five_ub_guards_and_shared_extern_symbol() {
        let dm_src = r#"
module SoundnessRegressionAll5

type BasisPoints = UInt64 where self <= 10_000

struct Boxed
  x: Int64
end

impl Boxed
  def panic_now -> Int64
    assert(false)
    0
  end
end

enum Color = Red | Green | Blue

impl Color
  def is_red? -> Bool
    self == Color::Red
  end
end

extern_spec("libA")
  def shared_bounded(x: Int64) -> res: Int64 as "dm_shared_c_sym"
    ensures res >= 0
  end
end

extern_spec("libB")
  def shared_unbounded(x: Int64) -> Int64 as "dm_shared_c_sym"
end

# UB #1: paren-free 0-arg method calls (`o.unwrap`, `s.panic_now`) MUST NOT enter `@llvm.assume`!
verified def ub1_opt_unwrap(o: Option[Int64]) -> Int64
  requires o.unwrap > 0
  1
end

verified def ub1_method_call(s: Boxed) -> Int64
  requires s.panic_now > 0
  s.x
end

# Positive control for UB #1: real struct field `s.x` & array `arr.len` STILL emit `@llvm.assume`!
verified def ub1_safe_field_and_len(s: Boxed, arr: Array[Int64]) -> Int64
  requires s.x > 0 && arr.len > 0
  s.x
end

# UB #2: `while idx < end` with width mismatch, signedness mismatch, or float end MUST NOT emit `nsw`/`nuw`!
def ub2_width_mismatch(n: Int64) -> UInt8
  i: UInt8 = 0_u8
  while i < n
    i += 1_u8
    break
  end
  i
end

def ub2_signedness_mismatch(e: UInt64) -> Int64
  i: Int64 = 9223372036854775807
  while i < e
    i += 1
    break
  end
  i
end

def ub2_float_end -> Int64
  i: Int64 = 9223372036854775807
  while i < 1.0e20
    i += 1
    break
  end
  i
end

# UB #3: parameter swap, pattern shadow, and TypedLet shadow MUST NOT inherit `BasisPoints` `nuw`!
verified total def ub3_multi_swap(bps: BasisPoints, big: UInt64) -> UInt64
  bps, big = big, bps
  bps + 1_u64
end

verified def ub3_match_shadow(bps: BasisPoints, o: Option[UInt64]) -> UInt64
  match o
    when Some(bps)
      bps + 1_u64
    when None
      0_u64
  end
end

verified def ub3_typed_let_shadow(bps: BasisPoints, big: UInt64) -> UInt64
  bps: UInt64 = big
  bps + 1_u64
end

# UB #5: generic `take x: T` instantiated with droppable `String` MUST NOT get `nofree` / `memory(none)`!
def ub5_drop_it[T](take x: T) -> Int64
  42
end

def ub5_caller -> Int64
  s = "hello_heap_string_long_enough_to_alloc_on_heap_1234567890".to_string
  ub5_drop_it(take s)
end

def main -> Int64
  c = Color::Red
  assert(c.is_red?)
  b = Boxed.new(x: 7)
  assert(ub1_opt_unwrap(None) == 1)
  assert(ub1_method_call(b) == 7)
  arr = [10, 20]
  assert(ub1_safe_field_and_len(b, arr) == 7)
  assert(ub2_width_mismatch(256) == 1_u8)
  _s = ub2_signedness_mismatch(10_000_000_000_000_000_000_u64)
  _f = ub2_float_end
  assert(ub3_multi_swap(10_u64, 18446744073709551615_u64) == 0_u64)
  assert(ub3_match_shadow(10_u64, Some(18446744073709551615_u64)) == 0_u64)
  assert(ub3_typed_let_shadow(10_u64, 18446744073709551615_u64) == 0_u64)
  assert(ub5_caller == 42)
  puts "ALL_5_UB_REGRESSIONS_OK"
  0
end
"#;
        let checked = check_str(dm_src).expect("typecheck ok");
        let mut opts = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
        opts.runtime_contracts = false;
        let (ir, _) = emit_llvm_ir_with_stats(&checked, &opts).expect("ir ok");

        let extract_fn = |sym: &str| -> String {
            let start = ir
                .find(&format!("@{sym}("))
                .unwrap_or_else(|| panic!("missing function @{sym} in IR"));
            let line_start = ir[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let end = ir[start..]
                .find("\n}\n")
                .map(|o| start + o + 3)
                .unwrap_or(ir.len());
            ir[line_start..end].to_string()
        };

        // UB #1 checks
        let f_opt = extract_fn("dm_fn_ub1_opt_unwrap");
        assert!(!f_opt.contains("@llvm.assume"), "o.unwrap MUST NOT emit assume:\n{f_opt}");
        assert!(!f_opt.contains("contract_fail"), "o.unwrap MUST NOT trap in entry:\n{f_opt}");

        let f_meth = extract_fn("dm_fn_ub1_method_call");
        assert!(!f_meth.contains("@llvm.assume"), "s.panic_now MUST NOT emit assume:\n{f_meth}");
        assert!(!f_meth.contains("dm_Boxed__panic_now"), "s.panic_now MUST NOT be called in entry:\n{f_meth}");

        let f_safe = extract_fn("dm_fn_ub1_safe_field_and_len");
        assert_eq!(
            f_safe.matches("call void @llvm.assume(i1 ").count(),
            2,
            "safe s.x > 0 && arr.len > 0 MUST emit 2 assumes:\n{f_safe}"
        );

        // UB #2 checks
        for sym in ["dm_fn_ub2_width_mismatch", "dm_fn_ub2_signedness_mismatch", "dm_fn_ub2_float_end"] {
            let fn_ir = extract_fn(sym);
            assert!(
                !fn_ir.contains("add nsw") && !fn_ir.contains("add nuw"),
                "mismatched while loop `{sym}` MUST NOT emit nsw/nuw:\n{fn_ir}"
            );
        }

        // UB #3 checks
        for sym in ["dm_fn_ub3_multi_swap", "dm_fn_ub3_match_shadow", "dm_fn_ub3_typed_let_shadow"] {
            let fn_ir = extract_fn(sym);
            assert!(
                !fn_ir.contains("add nsw") && !fn_ir.contains("add nuw"),
                "mutated/shadowed BasisPoints `{sym}` MUST NOT emit nsw/nuw:\n{fn_ir}"
            );
        }

        // UB #4 check: 4-byte Enum `Color` must NOT get `dereferenceable(8) align 1`!
        let f_color = extract_fn("dm_Color__is_red_q");
        let color_sig = f_color.lines().next().unwrap();
        assert!(
            color_sig.contains("dereferenceable(4) align 4 %self"),
            "4-byte Enum Color::is_red? must have dereferenceable(4) align 4 %self, got:\n{color_sig}"
        );
        assert!(
            !color_sig.contains("dereferenceable(8)"),
            "4-byte Enum must NEVER get dereferenceable(8):\n{color_sig}"
        );

        // UB #5 check: monomorphized `ub5_drop_it[String]` drops String -> MUST NOT get `nofree`/`memory(none)`!
        let mono_sym = ir
            .lines()
            .find(|l| l.starts_with("define ") && l.contains("@dm_fn_ub5_drop_it"))
            .expect("monomorphized ub5_drop_it");
        assert!(
            !mono_sym.contains("nofree")
                && !mono_sym.contains("memory(none)")
                && !mono_sym.contains("nosync"),
            "monomorphized generic dropping String MUST NOT have nofree/memory(none)/nosync:\n{mono_sym}"
        );
        let caller_sig = extract_fn("dm_fn_ub5_caller");
        let caller_line = caller_sig.lines().next().unwrap();
        assert!(
            !caller_line.contains("nofree") && !caller_line.contains("memory(none)"),
            "caller of generic drop_it MUST NOT have nofree/memory(none):\n{caller_line}"
        );

        // Safeguard #6 check: shared `dm_shared_c_sym` must NOT get `range(...)` on `declare`!
        let ext_decl = ir
            .lines()
            .find(|l| l.starts_with("declare ") && l.contains("@dm_shared_c_sym("))
            .expect("shared extern decl");
        assert!(
            !ext_decl.contains("range("),
            "conflicting extern_spec aliases on same C symbol must NOT emit range on declare:\n{ext_decl}"
        );

        // Execute natively at -O3 with full LLVM 23 optimization (including `ub1_opt_unwrap(None)`,
        // `ub1_method_call`, wrapping `UInt64::MAX + 1 == 0`, `Color::Red.is_red?`, and String drop)!
        let rt_path = resolve_rust_runtime_lib(Some(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        ))
        .expect("demantoid-rt staticlib must be resolvable or buildable");
        let pid = std::process::id();
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let bin = std::env::temp_dir().join(format!("dm_ub5_reg_{pid}_{seq}"));
        compile_to_native(&checked, &opts, &rt_path, &bin, None, None)
            .expect("O3 native compile of all-5-UB regression test must succeed");
        let out = Command::new(&bin).output().expect("run binary");
        let _ = std::fs::remove_file(&bin);
        assert!(
            out.status.success(),
            "binary exited with {:?}\nstdout:\n{}\nstderr:\n{}",
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "ALL_5_UB_REGRESSIONS_OK"
        );
    }

    #[test]
    fn regression_mod_const_shortcircuit_option_narrowing_and_const_match_native() {
        use demantoid_typeck::load_and_check;

        let mod_src = r#"
module TestConstsMod

pub const POLLIN: Int32 = 1_i32
pub const POLLOUT: Int32 = 2_i32
pub const POLLERR: Int32 = 4_i32
pub const POLLHUP: Int32 = 8_i32
pub const BIG_U64: UInt64 = 0xCAFEBABE_12345678_u64
pub const ENABLED: Bool = true
pub const MAGIC_I64: Int64 = 777
"#;
        let main_src = r#"
module MainBugRegressions

import tc

const COMBINED_POLL: Int32 = tc.POLLIN | tc.POLLOUT
const EXIT_IO: UInt32 = 2_u32
const EXIT_HLT: UInt32 = 5_u32
const EXIT_MMIO: UInt32 = 6_u32
const low_first: Int64 = 11
const low_second: Int64 = 22

def test_or_narrow_u64(opt: Option[UInt64], x: UInt64) -> Int64
  if opt == nil || x - opt > 5_u64
    1
  else
    # In else branch, opt is narrowed to UInt64
    (x - opt).to_int
  end
end

def test_or_none_pred(opt: Option[Int64]) -> Int64
  if opt.none? || opt > 5
    100
  else
    opt + 1
  end
end

def test_and_narrow_i64(opt: Option[Int64]) -> Int64
  if opt != nil && opt > 5
    opt * 2
  else
    -1
  end
end

def test_chained_narrow(a: Option[UInt64], b: Option[UInt64]) -> UInt64
  if a == nil || b == nil || a + b > 20_u64
    0_u64
  else
    a + b
  end
end

def test_chained_and(a: Option[Int64], b: Option[Int64]) -> Int64
  if a != nil && b != nil && a + b > 10
    a + b
  else
    -1
  end
end

def test_postfix_guards(a: Option[Int64], b: Option[Int64]) -> Int64
  return -1 if a == nil || b == nil
  a + b
end

def test_taken_guard(opt: Option[Int64]) -> Int64
  return opt + 10 if opt != nil
  0
end

def dispatch_exit(code: UInt32) -> Int64
  match code
  when EXIT_IO
    101
  when EXIT_HLT, EXIT_MMIO
    202
  when _
    999
  end
end

def dispatch_low(v: Int64) -> Int64
  match v
  when low_first
    1
  when low_second
    2
  when _
    3
  end
end

def dispatch_mod(ev: Int32) -> Int64
  match ev
  when tc.POLLIN
    10
  when tc.POLLOUT, tc.POLLERR
    20
  when tc.POLLHUP
    30
  when _
    40
  end
end

def dispatch_nested_opt(o: Option[UInt32]) -> Int64
  match o
  when Some(EXIT_IO)
    1
  when Some(EXIT_HLT)
    2
  when Some(v)
    v.to_u64.to_int
  when None
    0
  end
end

def main
  # Bug 1: module-qualified pub consts must emit exact values (not 0)
  assert tc.POLLIN == 1_i32
  assert tc.POLLOUT == 2_i32
  assert tc.POLLERR == 4_i32
  assert tc.POLLHUP == 8_i32
  assert tc.BIG_U64 == 0xCAFEBABE_12345678_u64
  assert tc.ENABLED == true
  assert tc.MAGIC_I64 == 777
  assert COMBINED_POLL == 3_i32

  # Bug 2: Option[T] short-circuit narrowing in || and &&
  assert test_or_narrow_u64(None, 10_u64) == 1
  assert test_or_narrow_u64(Some(2_u64), 10_u64) == 1
  assert test_or_narrow_u64(Some(7_u64), 10_u64) == 3

  assert test_or_none_pred(None) == 100
  assert test_or_none_pred(Some(9)) == 100
  assert test_or_none_pred(Some(4)) == 5

  assert test_and_narrow_i64(None) == -1
  assert test_and_narrow_i64(Some(3)) == -1
  assert test_and_narrow_i64(Some(8)) == 16

  assert test_chained_narrow(None, Some(5_u64)) == 0_u64
  assert test_chained_narrow(Some(5_u64), None) == 0_u64
  assert test_chained_narrow(Some(15_u64), Some(10_u64)) == 0_u64
  assert test_chained_narrow(Some(7_u64), Some(8_u64)) == 15_u64

  assert test_chained_and(None, Some(9)) == -1
  assert test_chained_and(Some(3), Some(4)) == -1
  assert test_chained_and(Some(6), Some(7)) == 13

  assert test_postfix_guards(None, Some(5)) == -1
  assert test_postfix_guards(Some(5), None) == -1
  assert test_postfix_guards(Some(5), Some(6)) == 11

  assert test_taken_guard(None) == 0
  assert test_taken_guard(Some(5)) == 15

  # Bug 3: match when CONST_NAME (uppercase, lowercase, Or-pattern, mod.CONST, nested Some(CONST))
  assert dispatch_exit(2_u32) == 101
  assert dispatch_exit(5_u32) == 202
  assert dispatch_exit(6_u32) == 202
  assert dispatch_exit(0_u32) == 999
  assert dispatch_exit(99_u32) == 999

  assert dispatch_low(11) == 1
  assert dispatch_low(22) == 2
  assert dispatch_low(33) == 3

  assert dispatch_mod(1_i32) == 10
  assert dispatch_mod(2_i32) == 20
  assert dispatch_mod(4_i32) == 20
  assert dispatch_mod(8_i32) == 30
  assert dispatch_mod(16_i32) == 40

  assert dispatch_nested_opt(Some(2_u32)) == 1
  assert dispatch_nested_opt(Some(5_u32)) == 2
  assert dispatch_nested_opt(Some(42_u32)) == 42
  assert dispatch_nested_opt(None) == 0

  puts("BUGS_1_2_3_ALL_PASS")
end
"#;
        let pid = std::process::id();
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("dm_bugs123_dir_{pid}_{seq}"));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let mod_file = dir.join("tc.dm");
        let main_file = dir.join("main.dm");
        std::fs::write(&mod_file, mod_src).expect("write mod_src");
        std::fs::write(&main_file, main_src).expect("write main_src");
        let checked = load_and_check(&main_file, None).expect("load_and_check should succeed");

        let opts = CodegenOptions {
            opt_level: OptLevel::O2,
            ..CodegenOptions::default()
        };
        let rt_path = resolve_rust_runtime_lib(Some(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        ))
        .expect("demantoid-rt staticlib must be resolvable or buildable");
        let bin = dir.join("bugs123_bin");
        compile_to_native(&checked, &opts, &rt_path, &bin, None, None)
            .expect("native compile of Bugs 1-3 regression test must succeed");
        let out = Command::new(&bin).output().expect("run binary");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "binary exited with {:?}\nstdout:\n{}\nstderr:\n{}",
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "BUGS_1_2_3_ALL_PASS"
        );
    }

    #[test]
    fn regression_mvs_borrowed_indexed_field_and_unwrap_zero_double_free() {
        let dm_src = r##"
module MvsBorrowedDropRegression

struct DropToken
  id: Int64
end

impl Drop for DropToken
  def drop!
    puts "tok_drop:#{@id}"
  end
end

struct InnerQueue
  vector: UInt16
  tok: DropToken
end

struct Transport
  queues: Array[InnerQueue]
  label: String
end

struct Device
  transport: Transport
  extra: Option[Transport]
end

struct Vmm
  devices: Array[Device]
  opt_dev: Option[Device]
end

impl Vmm
  def create -> Vmm
    q0 = Array[InnerQueue].new
    q0.push!(InnerQueue.new(vector: 7_u16, tok: DropToken.new(id: 1)))
    q0.push!(InnerQueue.new(vector: 9_u16, tok: DropToken.new(id: 2)))
    t0 = Transport.new(
      queues: q0,
      label: "heap_allocated_transport_label_exceeding_sso_24_bytes_0"
    )
    qe = Array[InnerQueue].new
    qe.push!(InnerQueue.new(vector: 13_u16, tok: DropToken.new(id: 3)))
    te = Transport.new(
      queues: qe,
      label: "heap_allocated_extra_transport_label_exceeding_sso_24_bytes"
    )
    devs = Array[Device].new
    devs.push!(Device.new(transport: t0, extra: Some(te)))

    qo = Array[InnerQueue].new
    qo.push!(InnerQueue.new(vector: 21_u16, tok: DropToken.new(id: 4)))
    to = Transport.new(
      queues: qo,
      label: "heap_allocated_opt_dev_transport_label_exceeding_sso_24b"
    )
    od = Device.new(transport: to, extra: None)
    Vmm.new(devices: devs, opt_dev: Some(od))
  end

  # Exact #37/#38 pattern: binding `@devices[didx].transport.queues` into a local!
  def read_queue_vector(didx: Size, qi: Size) -> UInt16
    qs = @devices[didx].transport.queues
    assert(qs.size == 2_u64)
    qs[qi].vector
  end

  # Binding `@devices[didx]` (struct owning Arrays & heap Strings) into a local!
  def read_device_label_size(didx: Size) -> Size
    dev = @devices[didx]
    lbl = dev.transport.label
    lbl.size
  end

  # Binding `.unwrap` on a borrowed `@opt_dev` and nested `@devices[didx].extra.unwrap.queues`!
  def read_opt_vectors(didx: Size) -> UInt16
    d = @opt_dev.unwrap
    q1 = d.transport.queues
    q2 = @devices[didx].extra.unwrap.queues
    q3 = (@opt_dev or return 0_u16).transport.queues
    q4 = @devices.first.transport.queues
    q1[0].vector + q2[0].vector + q3[0].vector + q4[0].vector
  end
end

def run_test
  v = Vmm.create
  # Call each helper multiple times: if any local binding double-freed the container's
  # heap buffers, subsequent reads or scope-exit Drop would UAF / crash with tcache double free!
  i = 0
  while i < 5
    assert(v.read_queue_vector(0_u64, 0_u64) == 7_u16)
    assert(v.read_queue_vector(0_u64, 1_u64) == 9_u16)
    assert(v.read_device_label_size(0_u64) > 24_u64)
    assert(v.read_opt_vectors(0_u64) == 62_u16)
    i += 1
  end
  # Also verify owned Option.unwrap STILL drops exactly once!
  owned_opt: Option[DropToken] = Some(DropToken.new(id: 99))
  u = owned_opt.unwrap
  assert(u.id == 99)
  puts "before_vmm_drop"
end

def main
  run_test
  puts "AFTER_VMM_DROP_OK"
end
"##;
        let checked = check_str(dm_src).expect("typecheck MVS borrowed drop regression");
        let opts = CodegenOptions {
            opt_level: OptLevel::O2,
            ..CodegenOptions::default()
        };
        let rt_path = resolve_rust_runtime_lib(Some(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        ))
        .expect("demantoid-rt staticlib must be resolvable or buildable");
        let pid = std::process::id();
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let bin = std::env::temp_dir().join(format!("dm_mvs_borrow_drop_{pid}_{seq}"));
        compile_to_native(&checked, &opts, &rt_path, &bin, None, None)
            .expect("compile MVS borrowed drop regression");
        let out = Command::new(&bin).output().expect("run MVS borrowed drop binary");
        let _ = std::fs::remove_file(&bin);
        assert!(
            out.status.success(),
            "binary crashed/failed with {:?}\nstdout:\n{}\nstderr:\n{}",
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        let lines: Vec<&str> = stdout.lines().collect();
        // Token 99 drops once on scope exit, tokens 1..4 drop EXACTLY ONCE (never during helper calls!)
        assert_eq!(
            lines.iter().filter(|&&l| l == "tok_drop:1").count(),
            1,
            "tok 1 must drop exactly once:\n{stdout}"
        );
        assert_eq!(
            lines.iter().filter(|&&l| l == "tok_drop:2").count(),
            1,
            "tok 2 must drop exactly once:\n{stdout}"
        );
        assert_eq!(
            lines.iter().filter(|&&l| l == "tok_drop:3").count(),
            1,
            "tok 3 must drop exactly once:\n{stdout}"
        );
        assert_eq!(
            lines.iter().filter(|&&l| l == "tok_drop:4").count(),
            1,
            "tok 4 must drop exactly once:\n{stdout}"
        );
        assert_eq!(
            lines.iter().filter(|&&l| l == "tok_drop:99").count(),
            1,
            "owned unwrapped tok 99 must drop exactly once:\n{stdout}"
        );
        assert_eq!(
            lines.first().copied(),
            Some("before_vmm_drop"),
            "no token should drop before run_test exits:\n{stdout}"
        );
        assert_eq!(
            lines.last().copied(),
            Some("AFTER_VMM_DROP_OK"),
            "clean exit expected:\n{stdout}"
        );
    }
}
