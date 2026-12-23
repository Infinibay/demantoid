use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use demantoid_ast::*;
use demantoid_opt::{
    FnOptInfo, InlineHint, ParallelLoopInfo, ProgramAnalysis, Purity, ReductionOp,
};
use demantoid_typeck::CheckedProgram;

pub mod pipeline;
pub use demantoid_opt::{LtoMode, OptConfig, OptLevel, OptStats, TargetArch};
pub use pipeline::{EmitTargets, LinkConfig};

#[derive(Debug, Clone)]
pub struct CodegenOptions {
    pub target: TargetArch,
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
        let cfg = OptConfig::for_level(level, target);
        Self {
            target: cfg.target,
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

    pub fn to_opt_config(&self) -> OptConfig {
        OptConfig {
            level: self.opt_level,
            target: self.target,
            cpu: self.cpu.clone(),
            features: self.features.clone(),
            lto: self.lto,
            fast_math: self.fast_math || self.opt_level.is_fast_math(),
            auto_parallel: self.auto_parallel && self.target.supports_pthreads(),
            parallel_threshold: self.parallel_threshold,
            runtime_contracts: self.runtime_contracts,
            emit_opt_report: self.emit_opt_report,
        }
    }
}

impl Default for CodegenOptions {
    fn default() -> Self {
        Self::for_level(OptLevel::O2, TargetArch::X86_64)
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
        matches!(self, CgTy::U8 | CgTy::U16 | CgTy::U32 | CgTy::U64)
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
                | CgTy::Enum(_)
        )
    }

    fn int_bits(&self) -> u32 {
        match self {
            CgTy::I1 => 1,
            CgTy::I8 | CgTy::U8 => 8,
            CgTy::I16 | CgTy::U16 => 16,
            CgTy::I32 | CgTy::U32 | CgTy::Enum(_) => 32,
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
            CgTy::I32 | CgTy::U32 | CgTy::Enum(_) => "i32".to_string(),
            CgTy::I64 | CgTy::U64 => "i64".to_string(),
            CgTy::F32 => "float".to_string(),
            CgTy::F64 => "double".to_string(),
            CgTy::RawPtr | CgTy::TaskScope => "ptr".to_string(),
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
            CgTy::I32 | CgTy::U32 | CgTy::F32 | CgTy::Enum(_) => 4,
            CgTy::I64 | CgTy::U64 | CgTy::F64 => {
                if arch == TargetArch::X86 {
                    4
                } else {
                    8
                }
            }
            CgTy::RawPtr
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
            CgTy::I32 | CgTy::U32 | CgTy::F32 | CgTy::Enum(_) => 4,
            CgTy::I64 | CgTy::U64 | CgTy::F64 => 8,
            CgTy::RawPtr | CgTy::DmRegion | CgTy::TaskScope => p,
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
    c_name: String,
    params: Vec<(ParamMode, String, CgTy)>,
    ret: CgTy,
}

#[derive(Debug, Clone)]
struct FnMeta {
    llvm_name: String,
    params: Vec<(ParamMode, String, CgTy)>,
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

    let mut auto_libs: Vec<String> = Vec::new();
    for p in &checked.imported_programs {
        collect_extern_link_libs(&p.items, &mut auto_libs);
    }
    collect_extern_link_libs(&checked.program.items, &mut auto_libs);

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

fn collect_extern_link_libs(items: &[Item], out: &mut Vec<String>) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => collect_extern_link_libs(&m.items, out),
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
    type_aliases: HashMap<String, CgTy>,
    structs: HashMap<String, StructLayout>,
    generic_structs: HashMap<String, StructDecl>,
    struct_generics_origin: HashMap<String, (String, HashMap<String, CgTy>)>,
    enums: HashMap<String, HashMap<String, i32>>,
    payload_enums: HashMap<String, EnumLayout>,
    traits: HashMap<String, TraitDecl>,
    fn_metas: HashMap<String, FnMeta>,
    module_fn_metas: HashMap<(String, String), FnMeta>,
    method_metas: HashMap<(String, String), FnMeta>,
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
        for (idx, p) in checked.imported_programs.iter().enumerate() {
            let mut mod_items = Vec::new();
            flatten_items(&p.items, &mut mod_items);
            all_items.extend(mod_items.iter().cloned());
            let mname = p
                .module
                .clone()
                .unwrap_or_else(|| format!("__imp_{idx}"));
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
            type_aliases: HashMap::new(),
            structs: HashMap::new(),
            generic_structs: HashMap::new(),
            struct_generics_origin: HashMap::new(),
            enums: HashMap::new(),
            payload_enums: HashMap::new(),
            traits: HashMap::new(),
            fn_metas: HashMap::new(),
            module_fn_metas: HashMap::new(),
            method_metas: HashMap::new(),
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
                _ => {
                    writeln!(self.body_ir, "  ret i32 0").unwrap();
                }
            }
            writeln!(self.body_ir, "}}").unwrap();
        }

        if !self.errors.is_empty() {
            return Err(self.errors.clone());
        }

        let mut full = String::new();
        writeln!(
            full,
            "; Demantoid LLVM 23 IR (target: {})",
            self.opts.target.triple()
        )
        .unwrap();
        writeln!(
            full,
            "target datalayout = \"{}\"",
            self.opts.target.datalayout()
        )
        .unwrap();
        writeln!(full, "target triple = \"{}\"", self.opts.target.triple()).unwrap();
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

    fn write_extern_decls(&self, out: &mut String, already_declared: &HashSet<String>) {
        let mut keys: Vec<_> = self.extern_fns.keys().cloned().collect();
        keys.sort();
        let mut emitted: HashSet<&str> = HashSet::new();
        for key in keys {
            let emeta = &self.extern_fns[&key];
            if already_declared.contains(emeta.c_name.as_str())
                || !emitted.insert(emeta.c_name.as_str())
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
                emeta.ret.llvm_name(self.opts.target)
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
        for item in &items {
            match &item.kind {
                ItemKind::Const(c) => {
                    if let Some(v) = self.eval_const_i64(&c.value) {
                        self.consts.insert(c.name.clone(), v);
                    }
                }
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
                            },
                        );
                    }
                }
                _ => {}
            }
        }
        for item in &items {
            if let ItemKind::TypeAlias(ta) = &item.kind {
                let t = self.lower_type(&ta.target, &HashMap::new());
                self.type_aliases.insert(ta.name.clone(), t);
            }
        }
        // Pass 2: struct field layouts (exact C ABI alignment & size for `#[repr(C)]`)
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
                let layout = self.compute_struct_layout(fields);
                self.structs.insert(st.name.clone(), layout);
            }
        }
        // Pass 2b: payload enum layouts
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
        // Pass 3: function and method signatures (module-scoped to guarantee zero symbol collisions!)
        let modules = self.all_modules.clone();
        for (mod_name, is_imported, mod_items) in &modules {
            for item in mod_items {
                match &item.kind {
                    ItemKind::Fn(f) => {
                        if !f.generics.is_empty() || self.fn_has_trait_param(f) {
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
                        let target = self.type_ident(&im.target_ty);
                        let is_drop = im
                            .trait_ty
                            .as_ref()
                            .is_some_and(|tr| self.type_ident(tr) == "Drop");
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
                            let meta = self.build_fn_meta(m, Some(&target), None, &HashMap::new());
                            self.method_metas
                                .insert((target.clone(), m.name.clone()), meta);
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
        for (im_mod, im) in impls {
            if let Some(m) = im.methods.iter().find(|m| m.name == method_name) {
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
                        im_mod,
                    ));
                }
                return Some(meta);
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
            "Int32" | "I32" | "Char" => CgTy::I32,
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
            _ => CgTy::Struct(owner.to_string()),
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
        let params: Vec<(ParamMode, String, CgTy)> = f
            .params
            .iter()
            .filter_map(|p| match p {
                Param::Regular { mode, name, ty, .. } => {
                    Some((*mode, name.clone(), self.lower_type(ty, &eff_subst)))
                }
                Param::Uses { .. } => None,
            })
            .collect();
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
        FnMeta {
            llvm_name,
            params,
            ret,
            is_method_of: owner.map(|s| s.to_string()),
        }
    }

    fn eval_const_i64(&self, expr: &Expr) -> Option<i64> {
        match &expr.kind {
            ExprKind::IntLit(raw) => parse_int_literal(raw),
            ExprKind::Ident(n) => self.consts.get(n).copied(),
            ExprKind::Binary { op, left, right } => {
                let l = self.eval_const_i64(left)?;
                let r = self.eval_const_i64(right)?;
                Some(match op {
                    BinOp::Add => l.wrapping_add(r),
                    BinOp::Sub => l.wrapping_sub(r),
                    BinOp::Mul => l.wrapping_mul(r),
                    BinOp::Div if r != 0 => l / r,
                    BinOp::Shl => l << r,
                    BinOp::Shr => l >> r,
                    _ => return None,
                })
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
                    "Int32" | "I32" | "Char" => CgTy::I32,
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
                if !self.fn_has_trait_param(f) && f.generics.is_empty() && f.body.is_some() {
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
                let target = self.type_ident(&im.target_ty);
                if !im.generics.is_empty()
                    || self.generic_structs.contains_key(&target)
                    || (!self.structs.contains_key(&target)
                        && !Self::is_builtin_impl_target(&target))
                {
                    return Ok(());
                }
                for m in &im.methods {
                    if m.body.is_some() {
                        self.emit_fn_decl(m, Some(&target), None, &HashMap::new())?;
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

    fn emit_fn_decl(
        &mut self,
        f: &FnDecl,
        owner: Option<&str>,
        override_name: Option<&str>,
        subst: &HashMap<String, CgTy>,
    ) -> Result<(), Vec<Diagnostic>> {
        let meta = self.build_fn_meta(f, owner, override_name, subst);
        let ret_is_agg = meta.ret.is_aggregate();
        let ret_ll = if ret_is_agg {
            "void".to_string()
        } else {
            meta.ret.llvm_name(self.opts.target)
        };

        let fn_key = owner
            .map(|o| format!("{o}::{}", f.name))
            .unwrap_or_else(|| f.name.clone());
        let opt_info: Option<FnOptInfo> = self.analysis.fn_info.get(&fn_key).cloned();
        let opt_enabled = self.opts.opt_level != OptLevel::O0;

        let mut sig_parts = Vec::new();
        if ret_is_agg {
            if opt_enabled {
                sig_parts.push("ptr noalias nonnull %_ret".to_string());
            } else {
                sig_parts.push("ptr %_ret".to_string());
            }
        }
        if owner.is_some() {
            sig_parts.push("ptr %self".to_string());
        }
        for (mode, pname, pty) in &meta.params {
            if pty.is_aggregate() || *mode == ParamMode::Mut {
                if opt_enabled {
                    if *mode == ParamMode::Mut
                        && opt_info
                            .as_ref()
                            .is_some_and(|i| i.noalias_mut_params.contains(pname))
                    {
                        sig_parts.push(format!("ptr noalias %arg_{pname}"));
                    } else if *mode == ParamMode::Borrow
                        && pty.is_aggregate()
                        && opt_info
                            .as_ref()
                            .is_some_and(|i| i.readonly_params.contains(pname))
                    {
                        sig_parts.push(format!("ptr readonly %arg_{pname}"));
                    } else {
                        sig_parts.push(format!("ptr %arg_{pname}"));
                    }
                } else {
                    sig_parts.push(format!("ptr %arg_{pname}"));
                }
            } else {
                sig_parts.push(format!("{} %arg_{pname}", pty.llvm_name(self.opts.target)));
            }
        }

        let linkage = if opt_enabled && self.fn_metas.contains_key("main") {
            "internal "
        } else {
            ""
        };
        let has_rt_contracts = self.opts.runtime_contracts && !f.contracts.is_empty();
        let mut fn_attrs: Vec<&str> = vec!["#0"];
        if opt_enabled {
            if let Some(ref info) = opt_info {
                if info.will_return && !has_rt_contracts {
                    fn_attrs.push("willreturn");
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

        let mut fctx = FnEmitCtx {
            fn_name: f.name.clone(),
            llvm_name: meta.llvm_name.clone(),
            is_tail_recursive: opt_info.as_ref().is_some_and(|i| i.tail_recursive),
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

        // Emit runtime `requires` checks & capture `old(...)` snapshots, or emit
        // `llvm.assume` hints from Lean-4 verified `requires` contracts when unchecked!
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
        } else if !self.opts.runtime_contracts
            && f.modifiers.is_verified
            && self.opts.opt_level.llvm_numeric() >= 2
            && !f.contracts.is_empty()
        {
            for c in &f.contracts {
                if matches!(c.kind, ContractKind::Requires) && !Self::expr_has_forall(&c.expr) {
                    let v = self.emit_expr(&c.expr, &mut fctx);
                    let ci1 = self.coerce_to_i1(&v);
                    writeln!(self.body_ir, "  call void @llvm.assume(i1 {})", ci1.reg).unwrap();
                    self.stats.assumes_emitted += 1;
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

    fn expr_has_forall(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Forall { .. } => true,
            ExprKind::Unary { expr: inner, .. } => Self::expr_has_forall(inner),
            ExprKind::Binary { left, right, .. } => {
                Self::expr_has_forall(left) || Self::expr_has_forall(right)
            }
            ExprKind::Index { base, index } => {
                Self::expr_has_forall(base) || Self::expr_has_forall(index)
            }
            ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                Self::expr_has_forall(base)
            }
            ExprKind::Call { callee, args, .. } => {
                Self::expr_has_forall(callee)
                    || args.iter().any(|a| Self::expr_has_forall(&a.value))
            }
            ExprKind::Tuple(es) | ExprKind::ArrayLit(es) => es.iter().any(Self::expr_has_forall),
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let c_hit = match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => Self::expr_has_forall(e),
                };
                c_hit
                    || then_branch.iter().any(Self::stmt_has_forall)
                    || elsifs.iter().any(|(c, b)| {
                        (match c {
                            IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                                Self::expr_has_forall(e)
                            }
                        }) || b.iter().any(Self::stmt_has_forall)
                    })
                    || else_branch
                        .as_deref()
                        .is_some_and(|b| b.iter().any(Self::stmt_has_forall))
            }
            _ => false,
        }
    }

    fn stmt_has_forall(stmt: &Stmt) -> bool {
        match &stmt.kind {
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => Self::expr_has_forall(e),
            StmtKind::Assign { value, .. } => Self::expr_has_forall(value),
            StmtKind::Return { value, .. } => {
                value.as_ref().is_some_and(Self::expr_has_forall)
            }
            _ => false,
        }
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

    fn infer_expr_struct_type(&self, expr: &Expr, fctx: &FnEmitCtx) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(n) => match fctx.locals.get(n).map(|s| &s.ty) {
                Some(CgTy::Struct(s)) => Some(s.clone()),
                _ => None,
            },
            ExprKind::FieldRef(field) => {
                let owner = fctx.owner.as_ref()?;
                let layout = self.structs.get(owner)?;
                match layout.fields.iter().find(|(n, _)| n == field).map(|(_, t)| t) {
                    Some(CgTy::Struct(s)) => Some(s.clone()),
                    _ => None,
                }
            }
            ExprKind::FieldAccess { base, field, .. } => {
                let sname = self.infer_expr_struct_type(base, fctx)?;
                let layout = self.structs.get(&sname)?;
                match layout.fields.iter().find(|(n, _)| n == field).map(|(_, t)| t) {
                    Some(CgTy::Struct(s)) => Some(s.clone()),
                    _ => None,
                }
            }
            ExprKind::Index { base, .. } => {
                if let ExprKind::Ident(n) = &base.kind {
                    match fctx.locals.get(n).map(|s| &s.ty) {
                        Some(CgTy::DmArray(inner))
                        | Some(CgTy::FixedArray(inner, _))
                        | Some(CgTy::DmPool(inner)) => match inner.as_ref() {
                            CgTy::Struct(s) => Some(s.clone()),
                            _ => None,
                        },
                        _ => None,
                    }
                } else {
                    None
                }
            }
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
                            || fctx.owner.as_ref().is_some_and(|o| {
                                self.method_metas.contains_key(&(o.clone(), name.clone()))
                                    || self.struct_generics_origin.contains_key(o)
                            })))
            }
            ExprKind::Unary {
                op: UnaryOp::Take | UnaryOp::Try,
                ..
            } => true,
            ExprKind::FieldAccess { base, field, .. } => {
                if matches!(field.as_str(), "first" | "last") {
                    return false;
                }
                if field == "new" {
                    return true;
                }
                if let ExprKind::Ident(bname) = &base.kind {
                    if matches!(
                        bname.as_str(),
                        "File" | "Math" | "Env" | "Ffi" | "StringBuf" | "Array" | "Pool"
                    ) || self.structs.contains_key(bname)
                        || self.generic_structs.contains_key(bname)
                        || self.extern_fns.contains_key(&(bname.clone(), field.clone()))
                    {
                        return true;
                    }
                }
                if let Some(sname) = self.infer_expr_struct_type(base, fctx) {
                    if let Some(layout) = self.structs.get(&sname) {
                        if layout.fields.iter().any(|(n, _)| n == field) {
                            return false;
                        }
                    }
                }
                true
            }
            ExprKind::Call { callee, .. } => {
                if let ExprKind::FieldAccess { field, .. } = &callee.kind {
                    if matches!(field.as_str(), "first" | "last") {
                        return false;
                    }
                }
                true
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
                                    if stmts.iter().any(|st| match &st.kind {
                                        StmtKind::TypedLet { name, .. } => name == n,
                                        StmtKind::Assign {
                                            target:
                                                AssignTarget::Expr(Expr {
                                                    kind: ExprKind::Ident(t),
                                                    ..
                                                }),
                                            ..
                                        } => t == n,
                                        _ => false,
                                    }) {
                                        return Some(true);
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
            | ExprKind::OrControl { .. } => true,
            _ => false,
        }
    }

    fn emit_return_val(&mut self, val: Option<Val>, fctx: &mut FnEmitCtx) {
        if let Some(ref v) = val {
            self.mark_ptr_moved(&v.reg, fctx);
        }

        // Run defers in LIFO order
        let defers = fctx.defers.clone();
        for d in defers.into_iter().rev() {
            for s in &d {
                self.emit_stmt(s, fctx);
            }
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
                let fresh = self.expr_produces_fresh_owned(value, fctx);
                let assign_exp = match target {
                    AssignTarget::Expr(lhs) if *op == AssignOp::Assign => {
                        if let ExprKind::Ident(name) = &lhs.kind {
                            fctx.locals.get(name).map(|s| s.ty.clone())
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                let prev_exp = fctx.expected_ty.take();
                fctx.expected_ty = assign_exp;
                let rhs = self.emit_expr(value, fctx);
                fctx.expected_ty = prev_exp;
                match target {
                    AssignTarget::Tuple(names) => {
                        if fresh && self.is_droppable(&rhs.ty) {
                            self.mark_expr_escaped(value, fctx);
                        }
                        if let CgTy::Tuple(elems) = rhs.ty.clone() {
                            let lt = rhs.ty.llvm_name(self.opts.target);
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
                                        Val { reg: gep, ty: ety.clone() }
                                    } else {
                                        let t = self.fresh_tmp();
                                        let elt = ety.llvm_name(self.opts.target);
                                        writeln!(self.body_ir, "  {t} = load {elt}, ptr {gep}").unwrap();
                                        Val { reg: t, ty: ety.clone() }
                                    };
                                    let slot = self.alloc_and_init_slot(&ev);
                                    if fresh {
                                        self.register_owned_local(n, &slot, fctx);
                                    }
                                    fctx.locals.insert(n.clone(), slot);
                                }
                            }
                        }
                    }
                    AssignTarget::Expr(lhs) => {
                        match (&lhs.kind, op) {
                            (ExprKind::Ident(name), AssignOp::Assign) => {
                                if matches!(rhs.ty, CgTy::Void) {
                                    // Void expression assigned (e.g., `_ = try fn_returning_unit`) — nothing to store
                                } else if let Some(existing) = fctx.locals.get(name).cloned() {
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
                                        self.register_owned_local_in_fn_scope(name, &existing, fctx);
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
                                            AssignOp::CoalesceAssign => {
                                                // TODO(swarm-sugar): implement `??=` codegen
                                                BinOp::Coalesce
                                            }
                                            AssignOp::Assign => unreachable!(),
                                        };
                                        self.emit_binop(bin, cur, rhs)
                                    };
                                    let c = self.coerce_val(new_val, &lty);
                                    self.store_into_ptr(&lptr, &c);
                                }
                            }
                        }
                    }
                    AssignTarget::Multi(_targets) => {
                        // TODO(swarm-sugar): implement parallel multi-assign / swap codegen
                    }
                    AssignTarget::StructFields(_fields) => {
                        // TODO(swarm-sugar): implement struct field destructuring codegen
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
                if let Some((break_lbl, _, drop_depth)) = fctx.loop_stack.last().cloned() {
                    if let Some(g) = guard {
                        self.emit_guarded(g, fctx, |cg, fctx| {
                            cg.emit_drop_scopes_from(fctx, drop_depth);
                            writeln!(cg.body_ir, "  br label %{break_lbl}").unwrap();
                            fctx.terminated = true;
                        });
                    } else {
                        self.emit_drop_scopes_from(fctx, drop_depth);
                        writeln!(self.body_ir, "  br label %{break_lbl}").unwrap();
                        fctx.terminated = true;
                    }
                }
            }
            StmtKind::Next { guard } => {
                if let Some((_, cont_lbl, drop_depth)) = fctx.loop_stack.last().cloned() {
                    if let Some(g) = guard {
                        self.emit_guarded(g, fctx, |cg, fctx| {
                            cg.emit_drop_scopes_from(fctx, drop_depth);
                            writeln!(cg.body_ir, "  br label %{cont_lbl}").unwrap();
                            fctx.terminated = true;
                        });
                    } else {
                        self.emit_drop_scopes_from(fctx, drop_depth);
                        writeln!(self.body_ir, "  br label %{cont_lbl}").unwrap();
                        fctx.terminated = true;
                    }
                }
            }
            StmtKind::While { cond, body, .. } => {
                let is_vec = self.analysis.vectorizable_loops.contains(&stmt.span);
                if self.opts.auto_parallel && self.opts.target.supports_pthreads() {
                    if let Some(par_info) = self.analysis.parallel_loops.get(&stmt.span).cloned() {
                        if self.try_emit_parallel_while(cond, body, &par_info, is_vec, fctx) {
                            return;
                        }
                    }
                }
                self.emit_sequential_while(cond, body, is_vec, fctx);
            }
            StmtKind::Defer(body) => {
                fctx.defers.push(body.clone());
            }
            StmtKind::For { .. } => {
                // TODO(swarm-sugar): implement `for pat in iter ... end` codegen
            }
            StmtKind::Proof(_) => {
                // Ghost proof code: erased completely at runtime (0 overhead!)
            }
        }
    }

    fn emit_sequential_while(
        &mut self,
        cond: &Expr,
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
        let cv = self.emit_expr(cond, fctx);
        let ci1 = self.coerce_to_i1(&cv);
        writeln!(
            self.body_ir,
            "  br i1 {}, label %{body_lbl}, label %{end_lbl}",
            ci1.reg
        )
        .unwrap();
        writeln!(self.body_ir, "{body_lbl}:").unwrap();
        let drop_depth = fctx.drop_scopes.len();
        fctx.drop_scopes.push(Vec::new());
        fctx.loop_stack
            .push((end_lbl.clone(), cond_lbl.clone(), drop_depth));
        for s in body {
            self.emit_stmt(s, fctx);
        }
        fctx.loop_stack.pop();
        let loop_drops = fctx.drop_scopes.pop().unwrap_or_default();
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
                    _ => {}
                },
                _ => {}
            }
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
        self.emit_sequential_while(cond, body, is_vec, fctx);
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
        action(self, fctx);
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
                let gep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {gep} = getelementptr inbounds %struct.{owner}, ptr %self, i32 0, i32 {idx}"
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
                let clean = raw.replace('_', "").replace("_f32", "").replace("_f64", "");
                let formatted = if clean.contains('.') {
                    clean
                } else {
                    format!("{clean}.0")
                };
                Val {
                    reg: formatted,
                    ty: CgTy::F64,
                }
            }
            ExprKind::CharLit(c) => Val {
                reg: (*c as u32).to_string(),
                ty: CgTy::I32,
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
                if let Some(&cval) = self.consts.get(name) {
                    return Val {
                        reg: cval.to_string(),
                        ty: CgTy::I64,
                    };
                }
                // 0-arg method on `self`
                if let Some(owner) = fctx.owner.clone() {
                    if let Some(meta) = self
                        .method_metas
                        .get(&(owner.clone(), name.clone()))
                        .cloned()
                        .or_else(|| self.ensure_generic_method(&owner, name))
                    {
                        return self.emit_direct_call(&meta, Some("%self"), &[], fctx);
                    }
                }
                // 0-arg free function (module-local first, then global public)
                if let Some(meta) = self
                    .module_fn_metas
                    .get(&(self.current_module.clone(), name.clone()))
                    .cloned()
                    .or_else(|| self.fn_metas.get(name).cloned())
                {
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
                if let ExprKind::Ident(b) = &base.kind {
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
                    if let Some(elayout) = self.payload_enums.get(b).cloned() {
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
                    if let Some(en) = self.enums.get(b) {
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
                let first_val = elems.first().map(|e| self.emit_expr(e, fctx));
                let elem_ty = first_val.as_ref().map(|v| v.ty.clone()).unwrap_or(CgTy::I64);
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
                    let rv = self.emit_expr(right, fctx);
                    let ri1 = self.coerce_to_i1(&rv);
                    self.store_into_ptr(&res_slot.ptr, &ri1);
                    writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();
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
                    if let Some(emeta) = self
                        .extern_fns
                        .get(&(tname.clone(), field.clone()))
                        .cloned()
                    {
                        return self.emit_extern_call(&emeta, &[], fctx);
                    }
                    if let Some(target_mod) = self.import_aliases.get(tname).cloned() {
                        if let Some(meta) = self
                            .module_fn_metas
                            .get(&(target_mod, field.clone()))
                            .cloned()
                        {
                            return self.emit_direct_call(&meta, None, &[], fctx);
                        }
                    }
                    if let Some(meta) = self
                        .method_metas
                        .get(&(tname.clone(), field.clone()))
                        .cloned()
                    {
                        return self.emit_direct_call(&meta, Some("null"), &[], fctx);
                    }
                }
                // Static 0-arg methods on generic structs: e.g. `Map[String, Int64].new`, `Set[T].new`
                if let ExprKind::Call {
                    callee: inner_callee,
                    type_args: base_targs,
                    ..
                } = &base.kind
                {
                    if let ExprKind::Ident(bname) = &inner_callee.kind {
                        if self.generic_structs.contains_key(bname) {
                            let mangled = self.instantiate_struct_from_type_args(
                                bname,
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
                    (CgTy::DmBytes | CgTy::DmStr, ExprKind::Range { start, end, .. }) => {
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
                            self.coerce_size(ev)
                        } else {
                            let len_t = self.fresh_tmp();
                            let sz = self.opts.target.size_ty();
                            writeln!(
                                self.body_ir,
                                "  {len_t} = call {sz} @dm_rt_str_len(ptr {})",
                                bval.reg
                            )
                            .unwrap();
                            Val {
                                reg: len_t,
                                ty: CgTy::U64,
                            }
                        };
                        let out = self.alloc_agg(&bval.ty);
                        let sz = self.opts.target.size_ty();
                        writeln!(
                            self.body_ir,
                            "  call void @dm_rt_str_slice(ptr {}, ptr {}, {sz} {}, {sz} {})",
                            out.reg, bval.reg, s.reg, e.reg
                        )
                        .unwrap();
                        out
                    }
                    (CgTy::DmBytes | CgTy::DmStr, _) => {
                        let idx = self.emit_expr(index, fctx);
                        let iv = self.coerce_size(idx);
                        let sz = self.opts.target.size_ty();
                        let t = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {t} = call i8 @dm_rt_str_byte_at(ptr {}, {sz} {})",
                            bval.reg, iv.reg
                        )
                        .unwrap();
                        Val {
                            reg: t,
                            ty: CgTy::U8,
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
            ExprKind::TrustedBlock { body, .. } => {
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

    fn emit_binop(&mut self, op: BinOp, lv: Val, rv: Val) -> Val {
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
            let l = self.coerce_val(lv, &CgTy::F64);
            let r = self.coerce_val(rv, &CgTy::F64);
            let t = self.fresh_tmp();
            let fmf = self.fmf();
            let (instr, res_ty) = match op {
                BinOp::Add => (format!("fadd {fmf}double"), CgTy::F64),
                BinOp::Sub => (format!("fsub {fmf}double"), CgTy::F64),
                BinOp::Mul => (format!("fmul {fmf}double"), CgTy::F64),
                BinOp::Div => (format!("fdiv {fmf}double"), CgTy::F64),
                BinOp::Eq => (format!("fcmp {fmf}oeq double"), CgTy::I1),
                BinOp::Ne => (format!("fcmp {fmf}une double"), CgTy::I1),
                BinOp::Lt => (format!("fcmp {fmf}olt double"), CgTy::I1),
                BinOp::Le => (format!("fcmp {fmf}ole double"), CgTy::I1),
                BinOp::Gt => (format!("fcmp {fmf}ogt double"), CgTy::I1),
                BinOp::Ge => (format!("fcmp {fmf}oge double"), CgTy::I1),
                _ => (format!("fadd {fmf}double"), CgTy::F64),
            };
            writeln!(self.body_ir, "  {t} = {instr} {}, {}", l.reg, r.reg).unwrap();
            return Val { reg: t, ty: res_ty };
        }

        // Integer arithmetic & comparisons
        let common = if lv.ty.int_bits() >= rv.ty.int_bits() {
            lv.ty.clone()
        } else {
            rv.ty.clone()
        };
        let l = self.coerce_val(lv, &common);
        let r = self.coerce_val(rv, &common);
        let lt = common.llvm_name(self.opts.target);
        let u = common.is_unsigned();
        let t = self.fresh_tmp();

        let (instr, res_ty) = match op {
            BinOp::Add => ("add", common),
            BinOp::Sub => ("sub", common),
            BinOp::Mul => ("mul", common),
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

    fn emit_call(
        &mut self,
        callee: &Expr,
        type_args: &[TypeArg],
        args: &[Arg],
        block: Option<&Block>,
        fctx: &mut FnEmitCtx,
    ) -> Val {
        // 0. Payload enum variant constructor: `Shape::Circle(2.5)` / `Shape::Rect(3.0, 4.0)`
        if let ExprKind::Path { base, member } = &callee.kind {
            if let ExprKind::Ident(ename) = &base.kind {
                if let Some(elayout) = self.payload_enums.get(ename).cloned() {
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

        // 1. Free function or built-in call
        if let ExprKind::Ident(name) = &callee.kind {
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
                        if i + 1 == blk.body.len() {
                            if let StmtKind::Expr(e) = &s.kind {
                                last = self.emit_expr(e, fctx);
                                continue;
                            }
                        }
                        self.emit_stmt(s, fctx);
                    }
                    fctx.locals = saved;
                    writeln!(self.body_ir, "  call void @dm_region_free(ptr {arena})").unwrap();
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
                if let Some(meta) = self
                    .method_metas
                    .get(&(owner.clone(), name.clone()))
                    .cloned()
                    .or_else(|| self.ensure_generic_method(&owner, name))
                {
                    return self.emit_direct_call(&meta, Some("%self"), args, fctx);
                }
            }

            // Regular function: check module-local first (private + public), then global public
            if let Some(meta) = self
                .module_fn_metas
                .get(&(self.current_module.clone(), name.clone()))
                .cloned()
                .or_else(|| self.fn_metas.get(name).cloned())
            {
                return self.emit_direct_call(&meta, None, args, fctx);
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
                    _ => {}
                }
                if let Some(emeta) = self
                    .extern_fns
                    .get(&(bname.clone(), field.clone()))
                    .cloned()
                {
                    return self.emit_extern_call(&emeta, args, fctx);
                }
                // Qualified module function call: e.g. `json.parse(s)`, `fs.read_string(p)`
                if let Some(target_mod) = self.import_aliases.get(bname).cloned() {
                    if let Some(meta) = self
                        .module_fn_metas
                        .get(&(target_mod.clone(), field.clone()))
                        .cloned()
                    {
                        return self.emit_direct_call(&meta, None, args, fctx);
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
                // Static methods on struct or primitive types (e.g. `GraphNode.root(...)`, `Int64.default`)
                let has_named = args.iter().any(|a| a.name.is_some());
                if !(field == "new" && has_named) {
                    if let Some(meta) = self
                        .method_metas
                        .get(&(bname.clone(), field.clone()))
                        .cloned()
                    {
                        return self.emit_direct_call(&meta, Some("null"), args, fctx);
                    }
                }
            }
            // Static methods on generic structs: e.g. `Box[Int64].wrap(42)`
            if let ExprKind::Call {
                callee: inner_callee,
                type_args: base_targs,
                ..
            } = &base.kind
            {
                if let ExprKind::Ident(bname) = &inner_callee.kind {
                    if self.generic_structs.contains_key(bname) {
                        let mangled =
                            self.instantiate_struct_from_type_args(bname, base_targs, &fctx.subst);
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
            return self.emit_field_or_method(bval, field, args, block, fctx);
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
        let mut eval_args = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let is_mut = gdecl
                .params
                .get(i)
                .is_some_and(|p| matches!(p, Param::Regular { mode: ParamMode::Mut, .. }));
            if is_mut {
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
            }
            eval_args.push(self.emit_expr(&a.value, fctx));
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
        for (p, av) in gdecl.params.iter().zip(eval_args.iter()) {
            if let Param::Regular { ty, .. } = p {
                self.unify_type_expr(ty, &av.ty, &generic_names, &mut subst);
            }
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

        for ((mode, _, pty), (aval, is_lvalue)) in emeta.params.iter().zip(arg_vals.into_iter()) {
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
            } else if pty.is_aggregate() {
                let cv = self.coerce_val(aval, pty);
                call_parts.push(format!("ptr {}", cv.reg));
            } else {
                let cv = self.coerce_val(aval, pty);
                call_parts.push(format!("{} {}", pty.llvm_name(self.opts.target), cv.reg));
            }
        }

        if let Some(rs) = sret_slot {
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
        }
    }

    fn try_emit_type_constructor(
        &mut self,
        base: &Expr,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Option<Val> {
        match &base.kind {
            ExprKind::Ident(name) => {
                if self.structs.contains_key(name) {
                    return Some(self.emit_struct_init(name, args, fctx));
                }
                if self.generic_structs.contains_key(name) {
                    return Some(self.emit_inferred_generic_struct_init(name, args, fctx));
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
                    let ty = match &fctx.expected_ty {
                        Some(CgTy::FixedArray(e, n)) => CgTy::FixedArray(e.clone(), *n),
                        _ => CgTy::FixedArray(Box::new(fill_val.ty.clone()), 256),
                    };
                    let out = self.zero_val(&ty);
                    return Some(out);
                }
                None
            }
            ExprKind::Call {
                callee, type_args, ..
            } => {
                if let ExprKind::Ident(name) = &callee.kind {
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
                    if self.generic_structs.contains_key(name) {
                        let mangled =
                            self.instantiate_struct_from_type_args(name, type_args, &fctx.subst);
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
                    let iv = self.coerce_val(bval, &CgTy::I64);
                    let is_neg = self.fresh_tmp();
                    let neg = self.fresh_tmp();
                    let res = self.fresh_tmp();
                    writeln!(self.body_ir, "  {is_neg} = icmp slt i64 {}, 0", iv.reg).unwrap();
                    writeln!(self.body_ir, "  {neg} = sub i64 0, {}", iv.reg).unwrap();
                    writeln!(
                        self.body_ir,
                        "  {res} = select i1 {is_neg}, i64 {neg}, i64 {}",
                        iv.reg
                    )
                    .unwrap();
                    return Val { reg: res, ty: CgTy::I64 };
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
                "select" => {
                    if let Some(blk) = block {
                        return self.emit_array_select(&bval.reg, &elem_ty, blk, fctx);
                    }
                }
                "count" | "any?" | "all?" => {
                    if let Some(blk) = block {
                        return self.emit_array_pred(&bval.reg, &elem_ty, field, blk, fctx);
                    }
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
            if let Some(meta) = self
                .method_metas
                .get(&(sname.clone(), field.to_string()))
                .cloned()
                .or_else(|| self.ensure_generic_method(&sname, field))
            {
                return self.emit_direct_call(&meta, Some(&bval.reg), args, fctx);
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

        // 10. Trait / impl methods defined on primitive or builtin types (`impl Hashable for Int64`, `impl Equatable for String`, etc.)
        if let Some(prim_name) = Self::cgty_builtin_name(&bval.ty) {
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
                return self.emit_direct_call(&meta, Some(&self_ptr), args, fctx);
            }
        }

        Val {
            reg: "0".to_string(),
            ty: CgTy::I64,
        }
    }

    fn emit_direct_call(
        &mut self,
        meta: &FnMeta,
        self_ptr: Option<&str>,
        args: &[Arg],
        fctx: &mut FnEmitCtx,
    ) -> Val {
        let mut arg_vals = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let is_mut = meta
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
                    arg_vals.push(Val { reg: ptr, ty });
                    continue;
                }
            }
            let v = self.emit_expr(&a.value, fctx);
            if meta
                .params
                .get(i)
                .is_some_and(|(m, _, _)| *m == ParamMode::Take)
            {
                self.mark_expr_escaped(&a.value, fctx);
            }
            arg_vals.push(v);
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
        for ((mode, _, pty), aval) in meta.params.iter().zip(arg_vals.into_iter()) {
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
            } else {
                let cv = self.coerce_val(aval, pty);
                call_parts.push(format!("{} {}", pty.llvm_name(self.opts.target), cv.reg));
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

        if let Some(rs) = ret_slot {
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
        }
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
            .push((end_lbl.clone(), step_lbl.clone(), drop_depth));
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
        writeln!(self.body_ir, "  {next} = add i64 {}, 1", cur2.reg).unwrap();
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
            .push((end_l.clone(), step_l.clone(), drop_depth));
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

        let res_elem_ty = elem_ty.clone();
        let out_arr = self.alloc_agg(&CgTy::DmArray(Box::new(res_elem_ty.clone())));
        let esz = res_elem_ty
            .byte_size(self.opts.target, &self.structs, &self.payload_enums)
            .max(1);
        writeln!(
            self.body_ir,
            "  call void @dm_rt_array_with_capacity(ptr {}, {sz} {esz}, {sz} {len})",
            out_arr.reg
        )
        .unwrap();

        let idx = self.alloc_and_init_slot(&Val { reg: "0".to_string(), ty: CgTy::I64 });
        let cond_l = self.fresh_lbl("map_c");
        let body_l = self.fresh_lbl("map_b");
        let end_l = self.fresh_lbl("map_e");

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
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(p0.clone(), LocalSlot { ptr: eptr, ty: elem_ty.clone() });
        }
        let mut mapped = self.zero_val(&res_elem_ty);
        for (bi, s) in blk.body.iter().enumerate() {
            if bi + 1 == blk.body.len() {
                if let StmtKind::Expr(e) = &s.kind {
                    mapped = self.emit_expr(e, fctx);
                    continue;
                }
            }
            self.emit_stmt(s, fctx);
        }
        let mc = self.coerce_val(mapped, &res_elem_ty);
        let ms = self.store_to_slot(&mc);
        writeln!(self.body_ir, "  call void @dm_array_push(ptr {}, ptr {})", out_arr.reg, ms.ptr).unwrap();
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        out_arr
    }

    fn emit_array_select(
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

        let idx = self.alloc_and_init_slot(&Val { reg: "0".to_string(), ty: CgTy::I64 });
        let cond_l = self.fresh_lbl("sel_c");
        let body_l = self.fresh_lbl("sel_b");
        let keep_l = self.fresh_lbl("sel_k");
        let step_l = self.fresh_lbl("sel_s");
        let end_l = self.fresh_lbl("sel_e");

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
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(p0.clone(), LocalSlot { ptr: eptr.clone(), ty: elem_ty.clone() });
        }
        let mut cond_val = Val { reg: "false".to_string(), ty: CgTy::I1 };
        for (bi, s) in blk.body.iter().enumerate() {
            if bi + 1 == blk.body.len() {
                if let StmtKind::Expr(e) = &s.kind {
                    cond_val = self.emit_expr(e, fctx);
                    continue;
                }
            }
            self.emit_stmt(s, fctx);
        }
        let ci1 = self.coerce_to_i1(&cond_val);
        writeln!(self.body_ir, "  br i1 {}, label %{keep_l}, label %{step_l}", ci1.reg).unwrap();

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
            writeln!(self.body_ir, "  call void @dm_array_push(ptr {}, ptr {eptr})", out_arr.reg)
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
            "count" => Val { reg: "0".to_string(), ty: CgTy::I64 },
            "any?" => Val { reg: "false".to_string(), ty: CgTy::I1 },
            _ => Val { reg: "true".to_string(), ty: CgTy::I1 },
        };
        let acc = self.alloc_and_init_slot(&acc_init);
        let idx = self.alloc_and_init_slot(&Val { reg: "0".to_string(), ty: CgTy::I64 });

        let cond_l = self.fresh_lbl("pred_c");
        let body_l = self.fresh_lbl("pred_b");
        let step_l = self.fresh_lbl("pred_s");
        let end_l = self.fresh_lbl("pred_e");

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
        if let Some(p0) = blk.params.first() {
            fctx.locals.insert(p0.clone(), LocalSlot { ptr: eptr, ty: elem_ty.clone() });
        }
        let mut pval = Val { reg: "false".to_string(), ty: CgTy::I1 };
        for (bi, s) in blk.body.iter().enumerate() {
            if bi + 1 == blk.body.len() {
                if let StmtKind::Expr(e) = &s.kind {
                    pval = self.emit_expr(e, fctx);
                    continue;
                }
            }
            self.emit_stmt(s, fctx);
        }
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
        writeln!(self.body_ir, "{step_l}:").unwrap();
        let ni = self.fresh_tmp();
        writeln!(self.body_ir, "  {ni} = add i64 {}, 1", i.reg).unwrap();
        writeln!(self.body_ir, "  store i64 {ni}, ptr {}", idx.ptr).unwrap();
        writeln!(self.body_ir, "  br label %{cond_l}").unwrap();

        writeln!(self.body_ir, "{end_l}:").unwrap();
        self.load_slot(&acc)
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
        if self.is_droppable(payload_ty) {
            self.mark_expr_escaped(fallback_expr, fctx);
        }
        let cfv = self.coerce_val(fv, payload_ty);
        self.store_into_ptr(&res_slot.reg, &cfv);
        writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();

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
        let wrapped = if matches!(rval.ty, CgTy::Option(_)) {
            rval
        } else {
            self.make_some(rval)
        };
        let out_ty = wrapped.ty.clone();
        let out_slot = self.alloc_agg(&out_ty);
        self.store_into_ptr(&out_slot.reg, &wrapped);
        writeln!(self.body_ir, "  br label %{end_lbl}").unwrap();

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
                if let Some((break_lbl, _, drop_depth)) = fctx.loop_stack.last().cloned() {
                    self.emit_drop_scopes_from(fctx, drop_depth);
                    writeln!(self.body_ir, "  br label %{break_lbl}").unwrap();
                    fctx.terminated = true;
                }
            }
            OrFallback::Next => {
                if let Some((_, cont_lbl, drop_depth)) = fctx.loop_stack.last().cloned() {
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
            OrFallback::Block(stmts) => {
                // TODO(swarm-sugar): implement `or do ... end` fallback block codegen
                for s in stmts {
                    self.emit_stmt(s, fctx);
                }
                if !fctx.terminated {
                    writeln!(self.body_ir, "  br label %{ok_lbl}").unwrap();
                }
            }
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
        match pat {
            Pattern::Wildcard | Pattern::Literal(_) => {}
            Pattern::Ident(name) => {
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
                            self.bind_runtime_pattern(p, ev, fctx, saved);
                        }
                    }
                }
            }
            Pattern::Variant { .. } => {}
            Pattern::Or(_) | Pattern::Range { .. } => {
                // TODO(swarm-sugar): implement `Pattern::Or` and `Pattern::Range` bindings
            }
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
        let mut then_val = self.emit_branch_stmts(then_branch, fctx);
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
        let else_term = fctx.terminated;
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
            } else if let Some(ref slot) = then_end_slot {
                let c = self.coerce_val(else_val, &slot.ty);
                self.store_into_ptr(&slot.ptr, &c);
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
        if let Some(slot) = then_end_slot {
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
                if let AssignTarget::Expr(lhs) = target {
                    Self::collect_expr_idents(lhs, out);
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
                // TODO(swarm-sugar): collect captured idents inside `for` loops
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
                    _ => {}
                }
            }
            ExprKind::Lambda { body, .. } => Self::collect_expr_idents(body, out),
            ExprKind::TrustedBlock { body, .. } => {
                for s in body {
                    Self::collect_stmt_idents(s, out);
                }
            }
            ExprKind::Forall { domain, body, .. } => {
                Self::collect_expr_idents(domain, out);
                Self::collect_expr_idents(body, out);
            }
            _ => {}
        }
    }

    fn emit_match(&mut self, scrutinee: &Expr, arms: &[MatchArm], fctx: &mut FnEmitCtx) -> Val {
        let prev_exp = fctx.expected_ty.take();
        let sv = self.emit_expr(scrutinee, fctx);
        fctx.expected_ty = prev_exp;
        let merge_lbl = self.fresh_lbl("match_end");
        let mut res_slot: Option<LocalSlot> = None;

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
            let mut arm_payload_binds: Vec<(Pattern, Val)> = Vec::new();
            let mut arm_penum_extract: Option<(String, Vec<CgTy>, Vec<Pattern>)> = None;

            match &arm.pattern {
                Pattern::Wildcard => {
                    writeln!(self.body_ir, "  br label %{arm_lbl}").unwrap();
                }
                Pattern::Ident(_) => {
                    arm_payload_binds.push((arm.pattern.clone(), sv.clone()));
                    writeln!(self.body_ir, "  br label %{arm_lbl}").unwrap();
                }
                Pattern::Variant { path, args } => {
                    let vname = path.last().map(|s| s.as_str()).unwrap_or("");
                    match sv.ty.clone() {
                        CgTy::Option(inner) => {
                            let tag = hoisted_tag_i8.as_deref().unwrap();
                            let expected_tag = if vname == "Some" { 1 } else { 0 };
                            let cmp = self.fresh_tmp();
                            writeln!(self.body_ir, "  {cmp} = icmp eq i8 {tag}, {expected_tag}")
                                .unwrap();
                            writeln!(
                                self.body_ir,
                                "  br i1 {cmp}, label %{arm_lbl}, label %{next_lbl}"
                            )
                            .unwrap();
                            if vname == "Some" {
                                if let Some(p0) = args.first() {
                                    arm_penum_extract = Some((
                                        "__option__".to_string(),
                                        vec![*inner],
                                        vec![p0.clone()],
                                    ));
                                }
                            }
                        }
                        CgTy::Result(ok, err) => {
                            let tag = hoisted_tag_i8.as_deref().unwrap();
                            let expected_tag = if vname == "Ok" { 1 } else { 0 };
                            let cmp = self.fresh_tmp();
                            writeln!(self.body_ir, "  {cmp} = icmp eq i8 {tag}, {expected_tag}")
                                .unwrap();
                            writeln!(
                                self.body_ir,
                                "  br i1 {cmp}, label %{arm_lbl}, label %{next_lbl}"
                            )
                            .unwrap();
                            if let Some(p0) = args.first() {
                                if vname == "Ok" {
                                    arm_penum_extract = Some((
                                        "__result_ok__".to_string(),
                                        vec![*ok],
                                        vec![p0.clone()],
                                    ));
                                } else if vname == "Err" {
                                    arm_penum_extract = Some((
                                        "__result_err__".to_string(),
                                        vec![*err],
                                        vec![p0.clone()],
                                    ));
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
                            let tag = hoisted_tag_i32.as_deref().unwrap();
                            let cmp = self.fresh_tmp();
                            writeln!(self.body_ir, "  {cmp} = icmp eq i32 {tag}, {vtag}").unwrap();
                            writeln!(
                                self.body_ir,
                                "  br i1 {cmp}, label %{arm_lbl}, label %{next_lbl}"
                            )
                            .unwrap();
                            if !args.is_empty() && !ftys.is_empty() {
                                arm_penum_extract = Some((ename, ftys, args.clone()));
                            }
                        }
                        CgTy::Enum(ename) => {
                            let tag = self
                                .enums
                                .get(&ename)
                                .and_then(|m| m.get(vname))
                                .copied()
                                .unwrap_or(0);
                            let cmp = self.fresh_tmp();
                            writeln!(self.body_ir, "  {cmp} = icmp eq i32 {}, {tag}", sv.reg)
                                .unwrap();
                            writeln!(
                                self.body_ir,
                                "  br i1 {cmp}, label %{arm_lbl}, label %{next_lbl}"
                            )
                            .unwrap();
                        }
                        _ => {
                            writeln!(self.body_ir, "  br label %{arm_lbl}").unwrap();
                        }
                    }
                }
                Pattern::Literal(le) => {
                    if matches!(le.kind, ExprKind::Nil) {
                        if let Some(ref tag) = hoisted_tag_i8 {
                            let cmp = self.fresh_tmp();
                            writeln!(self.body_ir, "  {cmp} = icmp eq i8 {tag}, 0").unwrap();
                            writeln!(
                                self.body_ir,
                                "  br i1 {cmp}, label %{arm_lbl}, label %{next_lbl}"
                            )
                            .unwrap();
                        } else {
                            writeln!(self.body_ir, "  br label %{next_lbl}").unwrap();
                        }
                    } else {
                        let lv = self.emit_expr(le, fctx);
                        let cmp = self.emit_binop(BinOp::Eq, sv.clone(), lv);
                        writeln!(
                            self.body_ir,
                            "  br i1 {}, label %{arm_lbl}, label %{next_lbl}",
                            cmp.reg
                        )
                        .unwrap();
                    }
                }
                Pattern::Tuple(_) => {
                    arm_payload_binds.push((arm.pattern.clone(), sv.clone()));
                    writeln!(self.body_ir, "  br label %{arm_lbl}").unwrap();
                }
                Pattern::Or(_) | Pattern::Range { .. } => {
                    // TODO(swarm-sugar): implement `Pattern::Or` and `Pattern::Range` match codegen
                    writeln!(self.body_ir, "  br label %{next_lbl}").unwrap();
                }
            }

            writeln!(self.body_ir, "{arm_lbl}:").unwrap();
            fctx.terminated = false;
            let mut saved_binds = Vec::new();
            for (pat, val) in arm_payload_binds {
                self.bind_runtime_pattern(&pat, val, fctx, &mut saved_binds);
            }
            if let Some((tag_kind, ftys, pats)) = arm_penum_extract {
                if tag_kind == "__option__" {
                    let opt_ll = sv.ty.llvm_name(self.opts.target);
                    let pv = self.load_agg_field(&opt_ll, &sv.reg, 1, &ftys[0]);
                    self.bind_runtime_pattern(&pats[0], pv, fctx, &mut saved_binds);
                } else if tag_kind == "__result_ok__" {
                    let res_ll = sv.ty.llvm_name(self.opts.target);
                    let pv = self.load_agg_field(&res_ll, &sv.reg, 1, &ftys[0]);
                    self.bind_runtime_pattern(&pats[0], pv, fctx, &mut saved_binds);
                } else if tag_kind == "__result_err__" {
                    let res_ll = sv.ty.llvm_name(self.opts.target);
                    let pv = self.load_agg_field(&res_ll, &sv.reg, 2, &ftys[0]);
                    self.bind_runtime_pattern(&pats[0], pv, fctx, &mut saved_binds);
                } else {
                    let tup_ty = CgTy::Tuple(ftys.clone());
                    let tup_slot = self.alloc_agg(&tup_ty);
                    let pgep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {pgep} = getelementptr inbounds %enum.{tag_kind}, ptr {}, i32 0, i32 1",
                        sv.reg
                    )
                    .unwrap();
                    self.emit_memcpy(&tup_slot.reg, &pgep, &tup_ty);
                    let tup_ll = tup_ty.llvm_name(self.opts.target);
                    for (idx, (p, fty)) in pats.iter().zip(ftys.iter()).enumerate() {
                        let fv = self.load_agg_field(&tup_ll, &tup_slot.reg, idx, fty);
                        self.bind_runtime_pattern(p, fv, fctx, &mut saved_binds);
                    }
                }
            }

            let mut aval = self.emit_branch_stmts(&arm.body, fctx);
            Self::restore_pattern_bindings(fctx, saved_binds);
            if !fctx.terminated {
                if let Some(exp) = fctx.expected_ty.clone() {
                    if !matches!(exp, CgTy::Void) && !matches!(aval.ty, CgTy::Void) {
                        if matches!(exp, CgTy::Option(_) | CgTy::Result(_, _)) {
                            aval = self.coerce_val(aval, &exp);
                        }
                    }
                }
                if !matches!(aval.ty, CgTy::Void) {
                    if res_slot.is_none() {
                        res_slot = Some(self.alloc_and_init_slot(&aval));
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
            self.load_slot(&rs)
        } else {
            Val {
                reg: "0".to_string(),
                ty: CgTy::Void,
            }
        }
    }

    // ==================== Coercions ====================

    fn coerce_to_i1(&mut self, v: &Val) -> Val {
        if matches!(v.ty, CgTy::I1) {
            return v.clone();
        }
        let t = self.fresh_tmp();
        if matches!(v.ty, CgTy::RawPtr | CgTy::DmRegion) {
            writeln!(self.body_ir, "  {t} = icmp ne ptr {}, null", v.reg).unwrap();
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

struct FnEmitCtx {
    fn_name: String,
    llvm_name: String,
    is_tail_recursive: bool,
    owner: Option<String>,
    ret_ty: CgTy,
    ret_binding: String,
    locals: HashMap<String, LocalSlot>,
    old_snapshots: HashMap<String, Val>,
    contracts: Vec<ContractClause>,
    defers: Vec<Vec<Stmt>>,
    drop_scopes: Vec<Vec<DropVar>>,
    task_scopes: Vec<Vec<String>>,
    loop_stack: Vec<(String, String, usize)>, // (break_lbl, continue_lbl, drop_depth)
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
                .all(|c| c.is_ascii_hexdigit() || matches!(c, 'x' | 'X' | 'b' | 'B'))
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
        let rt_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("runtime")
            .join("demantoid_rt.c");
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
        let rt_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("runtime")
            .join("demantoid_rt.c");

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
        let rt_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("runtime")
            .join("demantoid_rt.c");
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
        let rt_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("runtime")
            .join("demantoid_rt.c");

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
        let rt_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("runtime")
            .join("demantoid_rt.c");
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
        let rt_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("runtime")
            .join("demantoid_rt.c");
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

        // 2. Internalization, purity, willreturn, MVS pointer attributes
        assert!(ir.contains("define internal i64 @dm_fn_clamp_pos("));
        assert!(ir.contains("memory(none)"));
        assert!(ir.contains("willreturn"));
        assert!(ir.contains("define internal double @dm_fn_norm2_vec(ptr readonly %arg_v)"));
        assert!(ir.contains("memory(read)"));
        assert!(ir.contains("define internal void @dm_fn_bump_both(ptr noalias %arg_a, ptr noalias %arg_b)"));
        assert!(ir.contains("define internal void @dm_fn_make_vec(ptr noalias nonnull %_ret,"));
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

        // 4. `llvm.assume` from Lean-4 verified requires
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
        let rt_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("runtime")
            .join("demantoid_rt.c");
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
}
