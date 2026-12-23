use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::{CheckedProgram, Ty};

use crate::config::{OptConfig, OptLevel, OptStats};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Purity {
    Pure,
    ReadOnly,
    #[default]
    Impure,
}

impl Purity {
    fn meet(self, other: Self) -> Self {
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

#[derive(Debug, Clone, Default)]
pub struct FnOptInfo {
    pub purity: Purity,
    pub will_return: bool,
    pub inline_hint: InlineHint,
    pub tail_recursive: bool,
    pub readonly_params: HashSet<String>,
    pub noalias_mut_params: HashSet<String>,
    pub can_internalize: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ProgramAnalysis {
    pub fn_info: HashMap<String, FnOptInfo>,
    pub vectorizable_loops: HashSet<Span>,
    pub parallel_loops: HashMap<Span, ParallelLoopInfo>,
}

struct CollectedFn<'a> {
    key: String,
    owner: Option<String>,
    decl: &'a FnDecl,
}

struct SharedIndex<'a> {
    checked: &'a CheckedProgram,
    known_fns: HashSet<String>,
    known_free_fns: HashSet<String>,
    methods_by_name: HashMap<String, Vec<String>>,
    struct_fields: HashSet<String>,
    const_names: HashSet<String>,
    extern_libs: HashSet<String>,
    extern_methods: HashSet<String>,
    droppable_types: HashSet<String>,
    fn_param_names: HashMap<String, Vec<String>>,
    fn_mut_param_indices: HashMap<String, Vec<(usize, String)>>,
}

struct CandidateVecLoop {
    span: Span,
    callees: Vec<String>,
}

struct CandidateParLoop {
    span: Span,
    info: ParallelLoopInfo,
    callees: Vec<String>,
}

struct LocalFnAnalysis {
    key: String,
    is_main: bool,
    is_total: bool,
    local_purity: Purity,
    callees: HashSet<String>,
    stmt_count: usize,
    has_loops: bool,
    has_nested_loops: bool,
    has_trusted: bool,
    has_trapping_or_contracts: bool,
    tail_recursive: bool,
    readonly_params: HashSet<String>,
    mut_params: Vec<(usize, String)>,
    aliased_call_targets: Vec<(String, usize)>,
    mut_alias_edges: Vec<((String, usize), (String, usize))>,
    vectorizable_loops: Vec<CandidateVecLoop>,
    parallel_loops: Vec<CandidateParLoop>,
}

pub fn analyze_program(
    checked: &CheckedProgram,
    cfg: &OptConfig,
    stats: &mut OptStats,
) -> ProgramAnalysis {
    let mut all_fns: Vec<CollectedFn<'_>> = Vec::new();
    let mut const_names: HashSet<String> = HashSet::new();
    let mut extern_libs: HashSet<String> = HashSet::new();
    let mut extern_methods: HashSet<String> = HashSet::new();

    for prog in checked
        .imported_programs
        .iter()
        .chain(std::iter::once(&checked.program))
    {
        collect_program_items(
            &prog.items,
            &mut all_fns,
            &mut const_names,
            &mut extern_libs,
            &mut extern_methods,
        );
    }

    // Deduplicate by key keeping the last definition (matches codegen/typeck override semantics).
    let mut dedup_idx: HashMap<String, usize> = HashMap::new();
    for (idx, f) in all_fns.iter().enumerate() {
        dedup_idx.insert(f.key.clone(), idx);
    }
    let collected: Vec<CollectedFn<'_>> = all_fns
        .into_iter()
        .enumerate()
        .filter(|(idx, f)| dedup_idx.get(&f.key) == Some(idx))
        .map(|(_, f)| f)
        .collect();

    let mut known_fns = HashSet::new();
    let mut known_free_fns = HashSet::new();
    let mut methods_by_name: HashMap<String, Vec<String>> = HashMap::new();
    let mut fn_param_names: HashMap<String, Vec<String>> = HashMap::new();
    let mut fn_mut_param_indices: HashMap<String, Vec<(usize, String)>> = HashMap::new();

    for f in &collected {
        known_fns.insert(f.key.clone());
        if f.owner.is_none() {
            known_free_fns.insert(f.decl.name.clone());
        } else {
            methods_by_name
                .entry(f.decl.name.clone())
                .or_default()
                .push(f.key.clone());
        }
        let mut reg_idx = 0usize;
        let mut pnames = Vec::new();
        let mut muts = Vec::new();
        for p in &f.decl.params {
            if let Param::Regular { mode, name, .. } = p {
                pnames.push(name.clone());
                if *mode == ParamMode::Mut {
                    muts.push((reg_idx, name.clone()));
                }
                reg_idx += 1;
            }
        }
        fn_param_names.insert(f.key.clone(), pnames);
        if !muts.is_empty() {
            fn_mut_param_indices.insert(f.key.clone(), muts);
        }
    }

    let mut struct_fields = HashSet::new();
    let mut droppable_types = HashSet::new();
    for (sname, sinfo) in &checked.structs {
        for (fname, _, _) in &sinfo.fields {
            struct_fields.insert(fname.clone());
        }
        if !sinfo.is_view
            && (checked
                .trait_impls
                .get(sname)
                .is_some_and(|trs| trs.contains("Drop"))
                || checked
                    .methods
                    .contains_key(&(sname.clone(), "drop!".to_string()))
                || sinfo.fields.iter().any(|(_, ty, _)| !ty.is_copy()))
        {
            droppable_types.insert(sname.clone());
        }
    }

    let index = SharedIndex {
        checked,
        known_fns,
        known_free_fns,
        methods_by_name,
        struct_fields,
        const_names,
        extern_libs,
        extern_methods,
        droppable_types,
        fn_param_names,
        fn_mut_param_indices,
    };

    // Analyze functions in parallel when total functions >= 16.
    let locals: Vec<LocalFnAnalysis> = if collected.len() >= 16 {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(collected.len());
        let chunk_size = collected.len().div_ceil(threads);
        let mut results: Vec<Vec<LocalFnAnalysis>> = Vec::with_capacity(threads);
        std::thread::scope(|s| {
            let mut handles = Vec::new();
            for chunk in collected.chunks(chunk_size) {
                let idx_ref = &index;
                handles.push(s.spawn(move || {
                    chunk
                        .iter()
                        .map(|f| analyze_single_fn(f, idx_ref, cfg))
                        .collect::<Vec<_>>()
                }));
            }
            for h in handles {
                results.push(h.join().expect("analysis worker panicked"));
            }
        });
        results.into_iter().flatten().collect()
    } else {
        collected
            .iter()
            .map(|f| analyze_single_fn(f, &index, cfg))
            .collect()
    };

    // Build global purity map via bottom-up fixed-point iteration.
    let mut purity_map: HashMap<String, Purity> = HashMap::with_capacity(locals.len());
    let mut call_graph: HashMap<String, &HashSet<String>> = HashMap::with_capacity(locals.len());
    for l in &locals {
        purity_map.insert(l.key.clone(), l.local_purity);
        call_graph.insert(l.key.clone(), &l.callees);
    }

    loop {
        let mut changed = false;
        for l in &locals {
            let mut cur = purity_map[&l.key];
            if cur == Purity::Impure {
                continue;
            }
            for callee in &l.callees {
                let cp = purity_map.get(callee).copied().unwrap_or(Purity::Impure);
                let next = cur.meet(cp);
                if next != cur {
                    cur = next;
                }
            }
            if cur != purity_map[&l.key] {
                purity_map.insert(l.key.clone(), cur);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // Detect recursive functions (can reach themselves in the call graph).
    let mut recursive_fns: HashSet<String> = HashSet::new();
    for l in &locals {
        if can_reach(&l.key, &l.key, &call_graph) {
            recursive_fns.insert(l.key.clone());
        }
    }

    // Compute will_return via fixed-point iteration.
    let mut will_return_map: HashMap<String, bool> = HashMap::with_capacity(locals.len());
    for l in &locals {
        let p = purity_map[&l.key];
        let base_wr = if l.is_total {
            true
        } else {
            matches!(p, Purity::Pure | Purity::ReadOnly)
                && !recursive_fns.contains(&l.key)
                && !l.has_loops
                && !l.has_trusted
                && !l.has_trapping_or_contracts
        };
        will_return_map.insert(l.key.clone(), base_wr);
    }

    loop {
        let mut changed = false;
        for l in &locals {
            if l.is_total || !will_return_map[&l.key] {
                continue;
            }
            for callee in &l.callees {
                if !will_return_map.get(callee).copied().unwrap_or(false) {
                    will_return_map.insert(l.key.clone(), false);
                    changed = true;
                    break;
                }
            }
        }
        if !changed {
            break;
        }
    }

    // Aggregate call-site mut aliasing violations across the whole program,
    // and propagate aliasing transitively through forwarding calls (`outer(mut p, mut q)` -> `inner(mut p, mut q)`).
    let mut aliased_mut_params: HashSet<(String, usize)> = HashSet::new();
    let mut alias_edges: Vec<((String, usize), (String, usize))> = Vec::new();
    for l in &locals {
        for pair in &l.aliased_call_targets {
            aliased_mut_params.insert(pair.clone());
        }
        alias_edges.extend(l.mut_alias_edges.iter().cloned());
    }
    loop {
        let mut changed = false;
        for (src, dst) in &alias_edges {
            if aliased_mut_params.contains(src) && aliased_mut_params.insert(dst.clone()) {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // Finalize ProgramAnalysis & stats.
    let mut analysis = ProgramAnalysis::default();
    let allow_internalize = cfg.level != OptLevel::O0;

    for l in locals {
        let purity = purity_map[&l.key];
        let will_return = will_return_map[&l.key];
        let is_rec = recursive_fns.contains(&l.key);

        let inline_hint = if l.is_main || cfg.level == OptLevel::O0 {
            InlineHint::Normal
        } else if cfg.level.is_minsize() {
            if matches!(purity, Purity::Pure | Purity::ReadOnly)
                && !is_rec
                && l.stmt_count <= 2
                && !l.has_loops
                && !l.has_trusted
            {
                InlineHint::AlwaysInline
            } else {
                InlineHint::Normal
            }
        } else if matches!(purity, Purity::Pure | Purity::ReadOnly)
            && !is_rec
            && l.stmt_count <= 4
            && !l.has_loops
            && !l.has_trusted
        {
            InlineHint::AlwaysInline
        } else if l.stmt_count <= 14 && !l.has_nested_loops && !l.has_trusted {
            InlineHint::InlineHint
        } else {
            InlineHint::Normal
        };

        let mut noalias_mut_params = HashSet::new();
        for (p_idx, p_name) in &l.mut_params {
            if !aliased_mut_params.contains(&(l.key.clone(), *p_idx)) {
                noalias_mut_params.insert(p_name.clone());
            }
        }

        // Update stats.
        match purity {
            Purity::Pure => stats.pure_fns_detected += 1,
            Purity::ReadOnly => stats.readonly_fns_detected += 1,
            Purity::Impure => {}
        }
        if will_return {
            stats.willreturn_fns_detected += 1;
        }
        if matches!(inline_hint, InlineHint::AlwaysInline | InlineHint::InlineHint) {
            stats.inline_hints_applied += 1;
        }
        stats.noalias_params_verified += noalias_mut_params.len();
        if l.tail_recursive {
            stats.tail_calls_detected += 1;
        }

        for cand in l.vectorizable_loops {
            let callees_ok = cand
                .callees
                .iter()
                .all(|c| purity_map.get(c).copied().unwrap_or(Purity::Impure) != Purity::Impure);
            if callees_ok && analysis.vectorizable_loops.insert(cand.span) {
                stats.vector_loops_annotated += 1;
            }
        }
        for cand in l.parallel_loops {
            let callees_ok = cand
                .callees
                .iter()
                .all(|c| purity_map.get(c).copied().unwrap_or(Purity::Impure) != Purity::Impure);
            if callees_ok && analysis.parallel_loops.insert(cand.span, cand.info).is_none() {
                stats.parallel_loops_detected += 1;
            }
        }

        analysis.fn_info.insert(
            l.key,
            FnOptInfo {
                purity,
                will_return,
                inline_hint,
                tail_recursive: l.tail_recursive,
                readonly_params: l.readonly_params,
                noalias_mut_params,
                can_internalize: allow_internalize && !l.is_main,
            },
        );
    }

    analysis
}

fn can_reach(start: &str, target: &str, graph: &HashMap<String, &HashSet<String>>) -> bool {
    let mut visited: HashSet<&str> = HashSet::new();
    let mut stack: Vec<&str> = Vec::new();
    if let Some(callees) = graph.get(start) {
        for c in *callees {
            stack.push(c.as_str());
        }
    }
    while let Some(cur) = stack.pop() {
        if cur == target {
            return true;
        }
        if visited.insert(cur) {
            if let Some(callees) = graph.get(cur) {
                for c in *callees {
                    stack.push(c.as_str());
                }
            }
        }
    }
    false
}

fn collect_program_items<'a>(
    items: &'a [Item],
    out: &mut Vec<CollectedFn<'a>>,
    const_names: &mut HashSet<String>,
    extern_libs: &mut HashSet<String>,
    extern_methods: &mut HashSet<String>,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                collect_program_items(&m.items, out, const_names, extern_libs, extern_methods);
            }
            ItemKind::Const(c) => {
                const_names.insert(c.name.clone());
            }
            ItemKind::Fn(f) => {
                out.push(CollectedFn {
                    key: f.name.clone(),
                    owner: None,
                    decl: f,
                });
            }
            ItemKind::Impl(im) => {
                let owner = type_expr_name(&im.target_ty);
                for m in &im.methods {
                    out.push(CollectedFn {
                        key: format!("{owner}::{}", m.name),
                        owner: Some(owner.clone()),
                        decl: m,
                    });
                }
            }
            ItemKind::Extend(ex) => {
                let owner = type_expr_name(&ex.target_ty);
                for m in &ex.methods {
                    out.push(CollectedFn {
                        key: format!("{owner}::{}", m.name),
                        owner: Some(owner.clone()),
                        decl: m,
                    });
                }
            }
            ItemKind::ExternSpec(es) => {
                extern_libs.insert(es.lib_name.clone());
                for m in &es.methods {
                    extern_methods.insert(m.name.clone());
                    extern_methods.insert(format!("{}::{}", es.lib_name, m.name));
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn type_expr_name(ty: &TypeExpr) -> String {
    match &ty.kind {
        TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
        TypeKind::Any(inner) | TypeKind::Mut(inner) | TypeKind::Optional(inner) => {
            type_expr_name(inner)
        }
        _ => String::new(),
    }
}

fn resolve_simple_ty(ty: &TypeExpr, checked: &CheckedProgram) -> Ty {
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
                "Bytes" | "Slice" => Ty::Bytes,
                "Path" => Ty::Path,
                "CStr" => Ty::CStr,
                "RawPtr" | "Ptr" => Ty::RawPtr,
                "Region" | "Arena" => Ty::Region,
                "Array" => {
                    let inner = args
                        .first()
                        .and_then(|a| match a {
                            TypeArg::Type(t) => Some(resolve_simple_ty(t, checked)),
                            _ => None,
                        })
                        .unwrap_or(Ty::Unknown);
                    Ty::Array(Box::new(inner))
                }
                "FixedArray" => {
                    let inner = args
                        .first()
                        .and_then(|a| match a {
                            TypeArg::Type(t) => Some(resolve_simple_ty(t, checked)),
                            _ => None,
                        })
                        .unwrap_or(Ty::Unknown);
                    Ty::FixedArray(Box::new(inner), None)
                }
                "Map" => {
                    let k = args
                        .first()
                        .and_then(|a| match a {
                            TypeArg::Type(t) => Some(resolve_simple_ty(t, checked)),
                            _ => None,
                        })
                        .unwrap_or(Ty::Unknown);
                    let v = args
                        .get(1)
                        .and_then(|a| match a {
                            TypeArg::Type(t) => Some(resolve_simple_ty(t, checked)),
                            _ => None,
                        })
                        .unwrap_or(Ty::Unknown);
                    Ty::Map(Box::new(k), Box::new(v))
                }
                "Pool" => Ty::Pool(Box::new(Ty::Unknown)),
                "Handle" => Ty::Handle(Box::new(Ty::Unknown)),
                "Option" => {
                    let inner = args
                        .first()
                        .and_then(|a| match a {
                            TypeArg::Type(t) => Some(resolve_simple_ty(t, checked)),
                            _ => None,
                        })
                        .unwrap_or(Ty::Unknown);
                    Ty::Option(Box::new(inner))
                }
                "Result" => Ty::Result(Box::new(Ty::Unknown), Box::new(Ty::Unknown)),
                _ => {
                    if let Some(alias) = checked.type_aliases.get(name) {
                        alias.clone()
                    } else if let Some(st) = checked.structs.get(name) {
                        Ty::Struct {
                            name: st.name.clone(),
                            is_view: st.is_view,
                        }
                    } else if checked.enums.contains_key(name) {
                        Ty::Enum(name.to_string())
                    } else {
                        Ty::Unknown
                    }
                }
            }
        }
        TypeKind::Optional(inner) => Ty::Option(Box::new(resolve_simple_ty(inner, checked))),
        TypeKind::Mut(inner) => resolve_simple_ty(inner, checked),
        TypeKind::Tuple(elems) => {
            Ty::Tuple(elems.iter().map(|t| resolve_simple_ty(t, checked)).collect())
        }
        _ => Ty::Unknown,
    }
}

fn is_scalar_ty(ty: &Ty) -> bool {
    matches!(
        ty.base_ty(),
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
    )
}

fn is_int_ty(ty: &Ty) -> bool {
    matches!(
        ty.base_ty(),
        Ty::Int64
            | Ty::Int32
            | Ty::Int16
            | Ty::Int8
            | Ty::UInt64
            | Ty::UInt32
            | Ty::UInt16
            | Ty::UInt8
    )
}

fn is_impure_capability_ty(ty: &Ty) -> bool {
    match ty.base_ty() {
        Ty::Region | Ty::Pool(_) | Ty::StringBuf | Ty::RawPtr | Ty::CStr => true,
        Ty::Struct { name, .. } => matches!(
            name.as_str(),
            "Clock" | "Env" | "File" | "Ffi" | "Region" | "Arena" | "TaskScope" | "Rng" | "Rand"
        ),
        _ => false,
    }
}

fn is_droppable_ty(ty: &Ty, index: &SharedIndex<'_>) -> bool {
    match ty.base_ty() {
        Ty::String | Ty::StringBuf | Ty::Array(_) | Ty::Map(_, _) | Ty::Pool(_) | Ty::Region | Ty::Path => true,
        Ty::Struct { name, is_view } => !*is_view && index.droppable_types.contains(name),
        Ty::Option(inner) => is_droppable_ty(inner, index),
        Ty::Result(ok, err) => is_droppable_ty(ok, index) || is_droppable_ty(err, index),
        Ty::Tuple(elems) => elems.iter().any(|t| is_droppable_ty(t, index)),
        _ => false,
    }
}

fn is_pure_math_method(name: &str) -> bool {
    matches!(
        name,
        "sqrt"
            | "cbrt"
            | "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "atan2"
            | "sinh"
            | "cosh"
            | "tanh"
            | "exp"
            | "ln"
            | "log"
            | "log2"
            | "log10"
            | "pow"
            | "fmod"
            | "hypot"
            | "floor"
            | "ceil"
            | "round"
            | "trunc"
            | "abs"
            | "min"
            | "max"
            | "clamp"
            | "nan?"
            | "is_nan?"
            | "finite?"
            | "is_finite?"
            | "inf?"
            | "is_inf?"
            | "to_u8"
            | "to_u16"
            | "to_u32"
            | "to_u64"
            | "to_size"
            | "to_i8"
            | "to_i16"
            | "to_i32"
            | "to_i64"
            | "to_int"
            | "to_f32"
            | "to_f64"
            | "to_float"
            | "to_bits"
            | "from_bits"
            | "count_ones"
            | "leading_zeros"
            | "trailing_zeros"
            | "rotate_left"
            | "rotate_right"
            | "swap_bytes"
            | "reverse_bits"
            | "even?"
            | "odd?"
            | "zero?"
            | "positive?"
            | "negative?"
    )
}

fn is_readonly_aggregate_method(name: &str) -> bool {
    matches!(
        name,
        "len"
            | "length"
            | "size"
            | "empty?"
            | "is_empty?"
            | "get"
            | "first"
            | "last"
            | "byte_at"
            | "char_at"
            | "contains?"
            | "starts_with?"
            | "ends_with?"
            | "as_str"
            | "as_bytes"
            | "capacity"
            | "is_some?"
            | "is_none?"
            | "some?"
            | "none?"
            | "ok?"
            | "err?"
            | "is_ok?"
            | "is_err?"
            | "unwrap_or"
    )
}

fn is_impure_builtin_name(name: &str) -> bool {
    name.ends_with('!')
        || matches!(
            name,
            "puts"
                | "print"
                | "eputs"
                | "eprint"
                | "dbg"
                | "assert"
                | "panic"
                | "abort"
                | "exit"
                | "task_scope"
                | "spawn"
                | "join"
                | "sleep"
                | "freeze"
                | "new"
                | "with_capacity"
                | "alloc"
                | "free"
                | "realloc"
                | "dealloc"
                | "read"
                | "write"
                | "open"
                | "close"
                | "to_string"
                | "to_owned"
                | "clone"
                | "concat"
                | "format"
        )
}

fn is_impure_module_or_type(name: &str) -> bool {
    matches!(
        name,
        "Clock"
            | "Env"
            | "File"
            | "Ffi"
            | "Io"
            | "Process"
            | "Net"
            | "Tcp"
            | "Udp"
            | "Http"
            | "Fs"
            | "Dir"
            | "Os"
            | "Rand"
            | "Rng"
            | "System"
            | "Console"
            | "Region"
            | "Arena"
            | "Pool"
            | "StringBuf"
    )
}

struct FnWalker<'a> {
    f: &'a CollectedFn<'a>,
    index: &'a SharedIndex<'a>,
    cfg: &'a OptConfig,
    purity: Purity,
    callees: HashSet<String>,
    stmt_count: usize,
    loop_depth: usize,
    has_loops: bool,
    has_nested_loops: bool,
    has_trusted: bool,
    has_defer: bool,
    has_task_scope: bool,
    has_trapping: bool,
    has_droppable_local: bool,
    local_types: HashMap<String, Ty>,
    param_names: HashSet<String>,
    mut_param_idx_by_name: HashMap<String, usize>,
    borrow_params: HashSet<String>,
    mutated_params: HashSet<String>,
    aliased_call_targets: Vec<(String, usize)>,
    mut_alias_edges: Vec<((String, usize), (String, usize))>,
    vectorizable_loops: Vec<CandidateVecLoop>,
    parallel_loops: Vec<CandidateParLoop>,
    // Track simple local scalar initializations for loop analysis: var -> (init_expr, inferred_ty)
    var_inits: HashMap<String, (Expr, Ty)>,
}

impl<'a> FnWalker<'a> {
    fn new(f: &'a CollectedFn<'a>, index: &'a SharedIndex<'a>, cfg: &'a OptConfig) -> Self {
        let mut purity = Purity::Pure;
        let mut local_types = HashMap::new();
        let mut param_names = HashSet::new();
        let mut mut_param_idx_by_name = HashMap::new();
        let mut borrow_params = HashSet::new();

        if f.decl.modifiers.trusted_reason.is_some()
            || f.decl.body.is_none()
            || (cfg.runtime_contracts && !f.decl.contracts.is_empty())
        {
            purity = Purity::Impure;
        }
        if let Some(owner) = &f.owner {
            if is_impure_module_or_type(owner) {
                purity = Purity::Impure;
            } else {
                // Method reads self aggregate through pointer -> at most ReadOnly.
                purity = purity.meet(Purity::ReadOnly);
            }
            local_types.insert(
                "self".to_string(),
                Ty::Struct {
                    name: owner.clone(),
                    is_view: index
                        .checked
                        .structs
                        .get(owner)
                        .is_some_and(|s| s.is_view),
                },
            );
        }

        let mut reg_p_idx = 0usize;
        for p in &f.decl.params {
            match p {
                Param::Regular { mode, name, ty, .. } => {
                    let rty = resolve_simple_ty(ty, index.checked);
                    if matches!(mode, ParamMode::Mut | ParamMode::Using)
                        || is_impure_capability_ty(&rty)
                    {
                        purity = Purity::Impure;
                    } else if !is_scalar_ty(&rty) {
                        purity = purity.meet(Purity::ReadOnly);
                    }
                    if *mode == ParamMode::Mut {
                        mut_param_idx_by_name.insert(name.clone(), reg_p_idx);
                    }
                    if *mode == ParamMode::Borrow {
                        borrow_params.insert(name.clone());
                    }
                    param_names.insert(name.clone());
                    local_types.insert(name.clone(), rty);
                    reg_p_idx += 1;
                }
                Param::Uses { items, .. } => {
                    for it in items {
                        if it.is_mut {
                            purity = Purity::Impure;
                        } else {
                            purity = purity.meet(Purity::ReadOnly);
                        }
                    }
                }
            }
        }

        if let Some(ret) = &f.decl.ret {
            let rty = resolve_simple_ty(&ret.ty, index.checked);
            if matches!(rty.base_ty(), Ty::String | Ty::StringBuf | Ty::Array(_) | Ty::Pool(_) | Ty::Region) {
                // Returning heap-owned types almost always allocates or transfers heap memory.
                purity = purity.meet(Purity::ReadOnly);
            }
        }

        Self {
            f,
            index,
            cfg,
            purity,
            callees: HashSet::new(),
            stmt_count: 0,
            loop_depth: 0,
            has_loops: false,
            has_nested_loops: false,
            has_trusted: f.decl.modifiers.trusted_reason.is_some(),
            has_defer: false,
            has_task_scope: false,
            has_trapping: cfg.runtime_contracts && !f.decl.contracts.is_empty(),
            has_droppable_local: false,
            local_types,
            param_names,
            mut_param_idx_by_name,
            borrow_params,
            mutated_params: HashSet::new(),
            aliased_call_targets: Vec::new(),
            mut_alias_edges: Vec::new(),
            vectorizable_loops: Vec::new(),
            parallel_loops: Vec::new(),
            var_inits: HashMap::new(),
        }
    }

    fn infer_expr_ty(&self, expr: &Expr) -> Ty {
        match &expr.kind {
            ExprKind::IntLit(raw) => {
                if raw.ends_with("_u8") {
                    Ty::UInt8
                } else if raw.ends_with("_u16") {
                    Ty::UInt16
                } else if raw.ends_with("_u32") {
                    Ty::UInt32
                } else if raw.ends_with("_u64") {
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
            ExprKind::FloatLit(raw) => {
                if raw.ends_with("_f32") {
                    Ty::Float32
                } else {
                    Ty::Float64
                }
            }
            ExprKind::CharLit(_) => Ty::Char,
            ExprKind::BoolLit(_) => Ty::Bool,
            ExprKind::Nil => Ty::Option(Box::new(Ty::Unknown)),
            ExprKind::StringLit(_) => Ty::Str,
            ExprKind::InterpolatedString(_) => Ty::String,
            ExprKind::ArrayLit(elems) => {
                let inner = elems
                    .first()
                    .map(|e| self.infer_expr_ty(e))
                    .unwrap_or(Ty::Unknown);
                Ty::Array(Box::new(inner))
            }
            ExprKind::MapLit(entries) => {
                let (k, v) = entries
                    .first()
                    .map(|(ke, ve)| (self.infer_expr_ty(ke), self.infer_expr_ty(ve)))
                    .unwrap_or((Ty::Unknown, Ty::Unknown));
                Ty::Map(Box::new(k), Box::new(v))
            }
            ExprKind::StructUpdate { base, .. } => self.infer_expr_ty(base),
            ExprKind::Spread(inner) => match self.infer_expr_ty(inner) {
                Ty::Array(t) | Ty::FixedArray(t, _) => *t,
                _ => Ty::Unknown,
            },
            ExprKind::Ident(n) => {
                if let Some(t) = self.local_types.get(n) {
                    t.clone()
                } else if self.index.const_names.contains(n) {
                    Ty::Int64
                } else if let Some(sig) = self.index.checked.functions.get(n) {
                    sig.ret.clone()
                } else {
                    Ty::Unknown
                }
            }
            ExprKind::FieldRef(field) => {
                if let Some(owner) = &self.f.owner {
                    if let Some(st) = self.index.checked.structs.get(owner) {
                        if let Some(ft) = st.field_map.get(field) {
                            return ft.clone();
                        }
                    }
                }
                Ty::Unknown
            }
            ExprKind::Unary { op, expr } => match op {
                UnaryOp::Not => Ty::Bool,
                UnaryOp::Neg | UnaryOp::Take | UnaryOp::Mut => self.infer_expr_ty(expr),
                UnaryOp::Try => match self.infer_expr_ty(expr) {
                    Ty::Option(inner) | Ty::Result(inner, _) => *inner,
                    _ => Ty::Unknown,
                },
            },
            ExprKind::Binary { op, left, right } => match op {
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::In
                | BinOp::And
                | BinOp::Or
                | BinOp::Implies => Ty::Bool,
                BinOp::Coalesce => match self.infer_expr_ty(left) {
                    Ty::Option(inner) => *inner,
                    other => other,
                },
                _ => {
                    let lt = self.infer_expr_ty(left);
                    let rt = self.infer_expr_ty(right);
                    if matches!(lt, Ty::Float64) || matches!(rt, Ty::Float64) {
                        Ty::Float64
                    } else if matches!(lt, Ty::Float32) || matches!(rt, Ty::Float32) {
                        Ty::Float32
                    } else if !matches!(lt, Ty::Unknown) {
                        lt
                    } else {
                        rt
                    }
                }
            },
            ExprKind::Index { base, .. } => match self.infer_expr_ty(base) {
                Ty::Array(inner) | Ty::FixedArray(inner, _) => *inner,
                Ty::Map(_, val) => Ty::Option(val),
                Ty::Bytes | Ty::Str | Ty::String => Ty::UInt8,
                _ => Ty::Unknown,
            },
            ExprKind::FieldAccess { base, field, .. } => {
                match field.as_str() {
                    "to_f64" | "to_float" | "sqrt" | "cbrt" | "sin" | "cos" | "tan" | "exp"
                    | "ln" | "log2" | "log10" | "floor" | "ceil" | "round" => return Ty::Float64,
                    "to_f32" => return Ty::Float32,
                    "to_i64" | "to_int" | "len" | "length" | "size" => return Ty::Int64,
                    "to_u64" | "to_size" => return Ty::UInt64,
                    "to_u32" => return Ty::UInt32,
                    "to_u16" => return Ty::UInt16,
                    "to_u8" => return Ty::UInt8,
                    "to_i32" => return Ty::Int32,
                    "to_i16" => return Ty::Int16,
                    "to_i8" => return Ty::Int8,
                    "abs" => return self.infer_expr_ty(base),
                    "empty?" | "is_empty?" | "nan?" | "is_nan?" | "finite?" | "is_finite?" => {
                        return Ty::Bool
                    }
                    _ => {}
                }
                if let Ty::Struct { name, .. } = self.infer_expr_ty(base) {
                    if let Some(st) = self.index.checked.structs.get(&name) {
                        if let Some(ft) = st.field_map.get(field) {
                            return ft.clone();
                        }
                    }
                    if let Some(sig) = self.index.checked.methods.get(&(name, field.clone())) {
                        return sig.ret.clone();
                    }
                }
                Ty::Unknown
            }
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Ident(n) => self
                    .index
                    .checked
                    .functions
                    .get(n)
                    .map(|s| s.ret.clone())
                    .unwrap_or(Ty::Unknown),
                ExprKind::FieldAccess { base, field, .. } => {
                    if let ExprKind::Ident(bname) = &base.kind {
                        if bname == "Math" {
                            return Ty::Float64;
                        }
                        if bname == "StringBuf" {
                            return Ty::StringBuf;
                        }
                        if bname == "Array" {
                            return Ty::Array(Box::new(Ty::Unknown));
                        }
                        if bname == "Region" {
                            return Ty::Region;
                        }
                        if bname == "Pool" {
                            return Ty::Pool(Box::new(Ty::Unknown));
                        }
                        if let Some(st) = self.index.checked.structs.get(bname) {
                            if field == "new" {
                                return Ty::Struct {
                                    name: st.name.clone(),
                                    is_view: st.is_view,
                                };
                            }
                            if let Some(sig) =
                                self.index.checked.methods.get(&(bname.clone(), field.clone()))
                            {
                                return sig.ret.clone();
                            }
                        }
                    }
                    if let Ty::Struct { name, .. } = self.infer_expr_ty(base) {
                        if let Some(sig) = self.index.checked.methods.get(&(name, field.clone())) {
                            return sig.ret.clone();
                        }
                    }
                    if is_pure_math_method(field) {
                        return self.infer_expr_ty(base);
                    }
                    Ty::Unknown
                }
                _ => Ty::Unknown,
            },
            _ => Ty::Unknown,
        }
    }

    fn walk_body(&mut self) {
        match &self.f.decl.body {
            Some(FnBody::Expr(e)) => {
                self.stmt_count += 1;
                self.walk_expr(e);
            }
            Some(FnBody::Block(stmts)) => {
                self.walk_stmts(stmts, true);
            }
            None => {}
        }
    }

    fn walk_stmts(&mut self, stmts: &[Stmt], allow_loop_patterns: bool) {
        let mut block_inits: HashMap<String, (Expr, Ty)> = HashMap::new();
        for (idx, stmt) in stmts.iter().enumerate() {
            self.stmt_count += 1;
            match &stmt.kind {
                StmtKind::Expr(e) => self.walk_expr(e),
                StmtKind::TypedLet { name, ty, value } => {
                    let rty = resolve_simple_ty(ty, self.index.checked);
                    if is_droppable_ty(&rty, self.index) {
                        self.has_droppable_local = true;
                    }
                    self.walk_expr(value);
                    self.local_types.insert(name.clone(), rty.clone());
                    block_inits.insert(name.clone(), (value.clone(), rty.clone()));
                    self.var_inits.insert(name.clone(), (value.clone(), rty));
                }
                StmtKind::Assign { target, op, value } => {
                    self.walk_expr(value);
                    match target {
                        AssignTarget::Expr(lhs) => match &lhs.kind {
                            ExprKind::Ident(name) => {
                                if self.borrow_params.contains(name) {
                                    self.mutated_params.insert(name.clone());
                                    self.purity = Purity::Impure;
                                } else if self.param_names.contains(name) {
                                    self.purity = Purity::Impure;
                                }
                                let vty = self.infer_expr_ty(value);
                                if is_droppable_ty(&vty, self.index) {
                                    self.has_droppable_local = true;
                                }
                                if *op == AssignOp::Assign {
                                    if !self.local_types.contains_key(name)
                                        || matches!(self.local_types.get(name), Some(Ty::Unknown))
                                    {
                                        self.local_types.insert(name.clone(), vty.clone());
                                    }
                                    let known_ty = self
                                        .local_types
                                        .get(name)
                                        .cloned()
                                        .unwrap_or(vty);
                                    block_inits.insert(name.clone(), (value.clone(), known_ty.clone()));
                                    self.var_inits.insert(name.clone(), (value.clone(), known_ty));
                                } else {
                                    block_inits.remove(name);
                                }
                            }
                            ExprKind::FieldRef(_) => {
                                self.purity = Purity::Impure;
                            }
                            ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => {
                                if let Some(root) = expr_root_ident(base) {
                                    if self.borrow_params.contains(root) {
                                        self.mutated_params.insert(root.to_string());
                                    }
                                }
                                self.purity = Purity::Impure;
                                self.walk_expr(lhs);
                            }
                            _ => {
                                self.purity = Purity::Impure;
                                self.walk_expr(lhs);
                            }
                        },
                        AssignTarget::Tuple(names) => {
                            let vty = self.infer_expr_ty(value);
                            for (i, n) in names.iter().enumerate() {
                                if n == "_" {
                                    continue;
                                }
                                if self.borrow_params.contains(n) {
                                    self.mutated_params.insert(n.clone());
                                    self.purity = Purity::Impure;
                                } else if self.param_names.contains(n) {
                                    self.purity = Purity::Impure;
                                }
                                let ety = match &vty {
                                    Ty::Tuple(ts) => ts.get(i).cloned().unwrap_or(Ty::Unknown),
                                    _ => Ty::Unknown,
                                };
                                if is_droppable_ty(&ety, self.index) {
                                    self.has_droppable_local = true;
                                }
                                self.local_types.entry(n.clone()).or_insert(ety);
                                block_inits.remove(n);
                            }
                        }
                        AssignTarget::Multi(targets) => {
                            let vty = self.infer_expr_ty(value);
                            for (i, t) in targets.iter().enumerate() {
                                let ety = match &vty {
                                    Ty::Tuple(ts) => ts.get(i).cloned().unwrap_or(Ty::Unknown),
                                    _ => Ty::Unknown,
                                };
                                match &t.kind {
                                    ExprKind::Ident(n) => {
                                        if n == "_" {
                                            continue;
                                        }
                                        if self.borrow_params.contains(n) {
                                            self.mutated_params.insert(n.clone());
                                            self.purity = Purity::Impure;
                                        } else if self.param_names.contains(n) {
                                            self.purity = Purity::Impure;
                                        }
                                        if is_droppable_ty(&ety, self.index) {
                                            self.has_droppable_local = true;
                                        }
                                        self.local_types.entry(n.clone()).or_insert(ety);
                                        block_inits.remove(n);
                                    }
                                    ExprKind::FieldRef(_) => {
                                        self.purity = Purity::Impure;
                                    }
                                    ExprKind::FieldAccess { base, .. }
                                    | ExprKind::Index { base, .. } => {
                                        if let Some(root) = expr_root_ident(base) {
                                            if self.borrow_params.contains(root) {
                                                self.mutated_params.insert(root.to_string());
                                            }
                                        }
                                        self.purity = Purity::Impure;
                                        self.walk_expr(t);
                                    }
                                    _ => {
                                        self.purity = Purity::Impure;
                                        self.walk_expr(t);
                                    }
                                }
                            }
                        }
                        AssignTarget::StructFields(fields) => {
                            let vty = self.infer_expr_ty(value);
                            let st_name = match vty.base_ty() {
                                Ty::Struct { name, .. } => Some(name.clone()),
                                _ => None,
                            };
                            for (fname, binding) in fields {
                                if binding == "_" {
                                    continue;
                                }
                                if self.borrow_params.contains(binding) {
                                    self.mutated_params.insert(binding.clone());
                                    self.purity = Purity::Impure;
                                } else if self.param_names.contains(binding) {
                                    self.purity = Purity::Impure;
                                }
                                let fty = st_name
                                    .as_ref()
                                    .and_then(|sn| self.index.checked.structs.get(sn))
                                    .and_then(|st| st.field_map.get(fname))
                                    .cloned()
                                    .unwrap_or(Ty::Unknown);
                                if is_droppable_ty(&fty, self.index) {
                                    self.has_droppable_local = true;
                                }
                                self.local_types.insert(binding.clone(), fty);
                                block_inits.remove(binding);
                            }
                        }
                    }
                }
                StmtKind::Return { value, guard } => {
                    if let Some(g) = guard {
                        self.walk_guard(g);
                    }
                    if let Some(v) = value {
                        self.walk_expr(v);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(g) = guard {
                        self.walk_guard(g);
                    }
                }
                StmtKind::While {
                    cond,
                    contracts,
                    body,
                } => {
                    self.has_loops = true;
                    if self.loop_depth > 0 {
                        self.has_nested_loops = true;
                    }
                    let prior_locals: HashSet<String> = self.local_types.keys().cloned().collect();
                    self.walk_expr(cond);
                    if self.cfg.runtime_contracts && !contracts.is_empty() {
                        self.has_trapping = true;
                        self.purity = Purity::Impure;
                        for c in contracts {
                            self.walk_expr(&c.expr);
                        }
                    }
                    self.loop_depth += 1;
                    self.walk_stmts(body, false);
                    self.loop_depth -= 1;

                    if allow_loop_patterns
                        && self.loop_depth == 0
                        && !(self.cfg.runtime_contracts && !contracts.is_empty())
                    {
                        self.analyze_while_loop(
                            stmt.span,
                            cond,
                            body,
                            &stmts[..idx],
                            &block_inits,
                            &prior_locals,
                        );
                    }
                }
                StmtKind::Defer(body) => {
                    self.has_defer = true;
                    self.purity = Purity::Impure;
                    self.walk_stmts(body, false);
                }
                StmtKind::For {
                    pattern,
                    iter,
                    body,
                } => {
                    self.has_loops = true;
                    if self.loop_depth > 0 {
                        self.has_nested_loops = true;
                    }
                    self.walk_expr(iter);
                    self.walk_pattern(pattern);
                    let elem_ty = if matches!(iter.kind, ExprKind::Range { .. }) {
                        Ty::Int64
                    } else {
                        match self.infer_expr_ty(iter).base_ty() {
                            Ty::Array(t) | Ty::FixedArray(t, _) => {
                                self.purity = self.purity.meet(Purity::ReadOnly);
                                (**t).clone()
                            }
                            Ty::Str | Ty::String | Ty::Bytes => {
                                self.purity = self.purity.meet(Purity::ReadOnly);
                                Ty::UInt8
                            }
                            Ty::Map(k, v) => {
                                self.purity = self.purity.meet(Purity::ReadOnly);
                                Ty::Tuple(vec![(**k).clone(), (**v).clone()])
                            }
                            _ => {
                                // Custom iterator/enumerable (`next!`/`iter`/`each`) may mutate state.
                                self.purity = Purity::Impure;
                                Ty::Unknown
                            }
                        }
                    };
                    self.bind_pattern_locals(pattern, &elem_ty);
                    self.loop_depth += 1;
                    self.walk_stmts(body, false);
                    self.loop_depth -= 1;
                }
                StmtKind::Proof(_) => {}
            }
        }
    }

    fn walk_pattern(&mut self, pat: &Pattern) {
        match pat {
            Pattern::Literal(e) => self.walk_expr(e),
            Pattern::Range { start, end, .. } => {
                self.walk_expr(start);
                self.walk_expr(end);
            }
            Pattern::Or(ps) | Pattern::Tuple(ps) => {
                for p in ps {
                    self.walk_pattern(p);
                }
            }
            Pattern::Variant { args, .. } => {
                for a in args {
                    self.walk_pattern(a);
                }
            }
            Pattern::Wildcard | Pattern::Ident(_) => {}
        }
    }

    fn bind_pattern_locals(&mut self, pat: &Pattern, ty: &Ty) {
        match pat {
            Pattern::Ident(n) if n != "_" => {
                if is_droppable_ty(ty, self.index) {
                    self.has_droppable_local = true;
                }
                self.local_types.insert(n.clone(), ty.clone());
            }
            Pattern::Tuple(ps) => {
                for (i, p) in ps.iter().enumerate() {
                    let elem = match ty {
                        Ty::Tuple(ts) => ts.get(i).cloned().unwrap_or(Ty::Unknown),
                        _ => Ty::Unknown,
                    };
                    self.bind_pattern_locals(p, &elem);
                }
            }
            Pattern::Or(ps) => {
                for p in ps {
                    self.bind_pattern_locals(p, ty);
                }
            }
            Pattern::Variant { args, .. } => {
                for a in args {
                    self.bind_pattern_locals(a, &Ty::Unknown);
                }
            }
            _ => {}
        }
    }

    fn walk_guard(&mut self, guard: &PostfixGuard) {
        match guard {
            PostfixGuard::If(e) | PostfixGuard::Unless(e) => self.walk_expr(e),
        }
    }

    fn walk_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::Nil
            | ExprKind::Symbol(_) => {}
            ExprKind::StringLit(_) => {
                // String literal may read static rodata; keep at most ReadOnly.
                self.purity = self.purity.meet(Purity::ReadOnly);
            }
            ExprKind::InterpolatedString(parts) => {
                // Heap allocates a String!
                self.purity = Purity::Impure;
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.walk_expr(e);
                    }
                }
            }
            ExprKind::ArrayLit(elems) => {
                // Heap allocates an Array!
                self.purity = Purity::Impure;
                for e in elems {
                    self.walk_expr(e);
                }
            }
            ExprKind::Tuple(elems) => {
                for e in elems {
                    self.walk_expr(e);
                }
            }
            ExprKind::Ident(name) => {
                if !self.local_types.contains_key(name) && !self.index.const_names.contains(name) {
                    // Possible 0-arg function or method call!
                    if self.index.extern_methods.contains(name) || is_impure_builtin_name(name) {
                        self.purity = Purity::Impure;
                    } else if let Some(owner) = &self.f.owner {
                        let mkey = format!("{owner}::{name}");
                        if self.index.known_fns.contains(&mkey) {
                            self.callees.insert(mkey);
                        } else if self.index.known_free_fns.contains(name) {
                            self.callees.insert(name.clone());
                        } else if !self.index.checked.structs.contains_key(name)
                            && !self.index.checked.enums.contains_key(name)
                            && !self.index.checked.traits.contains_key(name)
                            && !matches!(name.as_str(), "Math" | "Int64" | "Float64" | "String" | "Array" | "Option" | "Result")
                        {
                            self.purity = Purity::Impure;
                        }
                    } else if self.index.known_free_fns.contains(name) {
                        self.callees.insert(name.clone());
                    } else if !self.index.checked.structs.contains_key(name)
                        && !self.index.checked.enums.contains_key(name)
                        && !self.index.checked.traits.contains_key(name)
                        && !matches!(name.as_str(), "Math" | "Int64" | "Float64" | "String" | "Array" | "Option" | "Result")
                    {
                        self.purity = Purity::Impure;
                    }
                }
            }
            ExprKind::FieldRef(_) => {
                self.purity = self.purity.meet(Purity::ReadOnly);
            }
            ExprKind::Unary { op, expr } => {
                if matches!(op, UnaryOp::Mut | UnaryOp::Take) {
                    if let Some(root) = expr_root_ident(expr) {
                        if self.borrow_params.contains(root) {
                            self.mutated_params.insert(root.to_string());
                        }
                    }
                    if matches!(op, UnaryOp::Mut) {
                        if let ExprKind::FieldRef(_) = &expr.kind {
                            self.purity = Purity::Impure;
                        }
                    }
                }
                self.walk_expr(expr);
            }
            ExprKind::Binary { op, left, right } => {
                self.walk_expr(left);
                self.walk_expr(right);
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    let lt = self.infer_expr_ty(left);
                    if !matches!(lt.base_ty(), Ty::Float64 | Ty::Float32) {
                        self.has_trapping = true;
                    }
                }
                if *op == BinOp::Shl {
                    let lt = self.infer_expr_ty(left);
                    if !is_int_ty(&lt) {
                        // Likely `StringBuf << ...` or `Array << ...` heap mutation!
                        self.purity = Purity::Impure;
                    }
                } else if *op == BinOp::In {
                    if !matches!(right.kind, ExprKind::Range { .. } | ExprKind::Tuple(_)) {
                        self.purity = self.purity.meet(Purity::ReadOnly);
                        if let Ty::Struct { name, .. } = self.infer_expr_ty(right) {
                            for m in ["contains?", "has?"] {
                                let mkey = format!("{name}::{m}");
                                if self.index.known_fns.contains(&mkey) {
                                    self.callees.insert(mkey);
                                }
                            }
                        }
                    }
                } else if *op == BinOp::Add {
                    let lt = self.infer_expr_ty(left);
                    let rt = self.infer_expr_ty(right);
                    if matches!(
                        lt.base_ty(),
                        Ty::String | Ty::Str | Ty::StringBuf
                    ) || matches!(rt.base_ty(), Ty::String | Ty::Str | Ty::StringBuf)
                    {
                        // String concatenation allocates on heap!
                        self.purity = Purity::Impure;
                    }
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.walk_expr(s);
                }
                if let Some(e) = end {
                    self.walk_expr(e);
                }
            }
            ExprKind::Path { base, member } => {
                self.walk_expr(base);
                if let ExprKind::Ident(bname) = &base.kind {
                    if self.index.extern_libs.contains(bname) || is_impure_module_or_type(bname) {
                        self.purity = Purity::Impure;
                    } else {
                        let key = format!("{bname}::{member}");
                        if self.index.known_fns.contains(&key) {
                            self.callees.insert(key);
                        }
                    }
                }
            }
            ExprKind::FieldAccess { base, field, .. } => {
                self.walk_expr(base);
                let bty = self.infer_expr_ty(base);
                if let ExprKind::Ident(bname) = &base.kind {
                    if self.index.extern_libs.contains(bname) || is_impure_module_or_type(bname) {
                        self.purity = Purity::Impure;
                        return;
                    }
                }
                if is_impure_builtin_name(field) {
                    self.purity = Purity::Impure;
                    return;
                }
                if matches!(field.as_str(), "unwrap" | "unwrap_err") {
                    self.has_trapping = true;
                    self.purity = Purity::Impure;
                    return;
                }
                if let Ty::Struct { name, .. } = &bty {
                    if self
                        .index
                        .checked
                        .structs
                        .get(name)
                        .is_some_and(|st| st.field_map.contains_key(field))
                    {
                        self.purity = self.purity.meet(Purity::ReadOnly);
                        return;
                    }
                    let mkey = format!("{name}::{field}");
                    if self.index.known_fns.contains(&mkey) {
                        self.callees.insert(mkey);
                        return;
                    }
                }
                if is_scalar_ty(&bty) && is_pure_math_method(field) {
                    return;
                }
                if is_readonly_aggregate_method(field) {
                    self.purity = self.purity.meet(Purity::ReadOnly);
                    return;
                }
                if let Some(candidates) = self.index.methods_by_name.get(field) {
                    for c in candidates {
                        self.callees.insert(c.clone());
                    }
                    self.purity = self.purity.meet(Purity::ReadOnly);
                } else if self.index.struct_fields.contains(field) {
                    self.purity = self.purity.meet(Purity::ReadOnly);
                } else {
                    self.purity = Purity::Impure;
                }
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                for a in args {
                    self.walk_expr(&a.value);
                }
                if let Some(blk) = block {
                    self.has_loops = true;
                    if self.loop_depth > 0 {
                        self.has_nested_loops = true;
                    }
                    self.loop_depth += 1;
                    self.walk_stmts(&blk.body, false);
                    self.loop_depth -= 1;
                }
                self.analyze_call(callee, args);
            }
            ExprKind::Index { base, index } => {
                self.walk_expr(base);
                self.walk_expr(index);
                self.has_trapping = true;
                self.purity = self.purity.meet(Purity::ReadOnly);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let allow_loops = self.loop_depth == 0;
                self.walk_if_cond(cond);
                self.walk_stmts(then_branch, allow_loops);
                for (c, b) in elsifs {
                    self.walk_if_cond(c);
                    self.walk_stmts(b, allow_loops);
                }
                if let Some(eb) = else_branch {
                    self.walk_stmts(eb, allow_loops);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.walk_expr(scrutinee);
                for arm in arms {
                    self.walk_pattern(&arm.pattern);
                    self.walk_stmts(&arm.body, false);
                }
            }
            ExprKind::OrControl { expr, fallback } => {
                self.walk_expr(expr);
                match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => self.walk_expr(e),
                    OrFallback::Block(stmts) => {
                        self.walk_stmts(stmts, false);
                    }
                    OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
                }
            }
            ExprKind::Lambda { body, .. } => {
                self.walk_expr(body);
            }
            ExprKind::TrustedBlock { body, .. } => {
                self.has_trusted = true;
                self.purity = Purity::Impure;
                self.walk_stmts(body, false);
            }
            ExprKind::Forall { domain, body, .. } => {
                self.walk_expr(domain);
                self.walk_expr(body);
            }
            ExprKind::StructUpdate { base, updates } => {
                self.walk_expr(base);
                for (_, v) in updates {
                    self.walk_expr(v);
                }
                let bty = self.infer_expr_ty(base);
                if is_droppable_ty(&bty, self.index) {
                    // Cloning non-Copy fields (e.g. String) allocates on heap.
                    self.purity = Purity::Impure;
                    self.has_droppable_local = true;
                } else {
                    self.purity = self.purity.meet(Purity::ReadOnly);
                }
            }
            ExprKind::MapLit(entries) => {
                self.purity = Purity::Impure;
                self.has_droppable_local = true;
                for (k, v) in entries {
                    self.walk_expr(k);
                    self.walk_expr(v);
                }
            }
            ExprKind::Yield(args) => {
                self.purity = Purity::Impure;
                for a in args {
                    self.walk_expr(a);
                }
            }
            ExprKind::Spread(inner) => {
                self.purity = self.purity.meet(Purity::ReadOnly);
                self.walk_expr(inner);
            }
        }
    }

    fn walk_if_cond(&mut self, cond: &IfCond) {
        match cond {
            IfCond::Expr(e) => self.walk_expr(e),
            IfCond::Binding { value, .. } => self.walk_expr(value),
        }
    }

    fn analyze_call(&mut self, callee: &Expr, args: &[Arg]) {
        match &callee.kind {
            ExprKind::Ident(name) => {
                if name == "task_scope" {
                    self.has_task_scope = true;
                }
                if matches!(name.as_str(), "assert" | "panic" | "abort") {
                    self.has_trapping = true;
                }
                if is_impure_builtin_name(name) || self.index.extern_methods.contains(name) {
                    self.purity = Purity::Impure;
                    return;
                }
                if let Some(owner) = &self.f.owner {
                    let mkey = format!("{owner}::{name}");
                    if self.index.known_fns.contains(&mkey) {
                        self.callees.insert(mkey.clone());
                        self.check_call_mut_aliasing(&mkey, None, args);
                        return;
                    }
                }
                if self.index.known_free_fns.contains(name) {
                    self.callees.insert(name.clone());
                    self.check_call_mut_aliasing(name, None, args);
                    return;
                }
                if is_pure_math_method(name) {
                    return;
                }
                // Unknown call -> conservatively Impure.
                self.purity = Purity::Impure;
            }
            ExprKind::FieldAccess { base, field, .. } => {
                self.walk_expr(base);

                // Check for mutating method call on borrow param (e.g. `arr.push!(x)`).
                if field.ends_with('!') {
                    if let Some(root) = expr_root_ident(base) {
                        if self.borrow_params.contains(root) {
                            self.mutated_params.insert(root.to_string());
                        }
                    }
                    self.purity = Purity::Impure;
                    return;
                }

                // Static module/type call (e.g. `Math.sqrt(x)`, `File.open(...)`, `Point.new(...)`).
                if let ExprKind::Ident(bname) = &base.kind {
                    if bname == "Math" && is_pure_math_method(field) {
                        return;
                    }
                    if self.index.extern_libs.contains(bname) || is_impure_module_or_type(bname) {
                        self.purity = Purity::Impure;
                        return;
                    }
                    if field == "new" {
                        // Value struct constructor vs heap container constructor.
                        if matches!(
                            bname.as_str(),
                            "Array" | "StringBuf" | "String" | "Pool" | "Region" | "Bytes"
                        ) {
                            self.purity = Purity::Impure;
                            return;
                        }
                        if let Some(st) = self.index.checked.structs.get(bname) {
                            if st.fields.iter().all(|(_, ty, _)| is_scalar_ty(ty)) {
                                // Pure value struct construction (all scalar fields) -> at most ReadOnly.
                                self.purity = self.purity.meet(Purity::ReadOnly);
                            } else {
                                self.purity = Purity::Impure;
                            }
                            return;
                        }
                    }
                    let mkey = format!("{bname}::{field}");
                    if self.index.known_fns.contains(&mkey) {
                        self.callees.insert(mkey.clone());
                        self.check_call_mut_aliasing(&mkey, None, args);
                        return;
                    }
                }

                let bty = self.infer_expr_ty(base);
                if is_impure_builtin_name(field) {
                    self.purity = Purity::Impure;
                    return;
                }
                if matches!(field.as_str(), "unwrap" | "unwrap_err") {
                    self.has_trapping = true;
                    self.purity = Purity::Impure;
                    return;
                }
                if matches!(field.as_str(), "times" | "each" | "map" | "filter" | "fold") {
                    self.has_loops = true;
                }
                if let Ty::Struct { name, .. } = &bty {
                    let mkey = format!("{name}::{field}");
                    if self.index.known_fns.contains(&mkey) {
                        self.callees.insert(mkey.clone());
                        self.check_call_mut_aliasing(&mkey, Some(base), args);
                        return;
                    }
                }
                if is_scalar_ty(&bty) && is_pure_math_method(field) {
                    return;
                }
                if is_readonly_aggregate_method(field) {
                    self.purity = self.purity.meet(Purity::ReadOnly);
                    return;
                }
                if let Some(candidates) = self.index.methods_by_name.get(field) {
                    for c in candidates {
                        self.callees.insert(c.clone());
                        self.check_call_mut_aliasing(c, Some(base), args);
                    }
                    return;
                }
                self.purity = Purity::Impure;
            }
            ExprKind::Path { base, member } => {
                self.walk_expr(base);
                if let ExprKind::Ident(bname) = &base.kind {
                    if self.index.extern_libs.contains(bname) || is_impure_module_or_type(bname) {
                        self.purity = Purity::Impure;
                        return;
                    }
                    let mkey = format!("{bname}::{member}");
                    if self.index.known_fns.contains(&mkey) {
                        self.callees.insert(mkey.clone());
                        self.check_call_mut_aliasing(&mkey, None, args);
                        return;
                    }
                    if self.index.checked.enums.contains_key(bname) {
                        // Enum variant constructor.
                        return;
                    }
                }
                self.purity = Purity::Impure;
            }
            _ => {
                self.walk_expr(callee);
                self.purity = Purity::Impure;
            }
        }
    }

    fn check_call_mut_aliasing(&mut self, callee_key: &str, receiver: Option<&Expr>, args: &[Arg]) {
        let Some(mut_params) = self.index.fn_mut_param_indices.get(callee_key) else {
            return;
        };
        // Resolve positional + named arguments into formal parameter order.
        let pnames = self.index.fn_param_names.get(callee_key);
        let formal_len = pnames.map_or(args.len(), |v| v.len().max(args.len()));
        let mut ordered: Vec<Option<&Arg>> = vec![None; formal_len];
        let mut pos_idx = 0usize;
        for a in args {
            if let Some(ref aname) = a.name {
                if let Some(idx) = pnames.and_then(|v| v.iter().position(|n| n == aname)) {
                    ordered[idx] = Some(a);
                    continue;
                }
            }
            while pos_idx < ordered.len() && ordered[pos_idx].is_some() {
                pos_idx += 1;
            }
            if pos_idx < ordered.len() {
                ordered[pos_idx] = Some(a);
                pos_idx += 1;
            }
        }

        let recv_root = receiver.and_then(expr_root_ident);
        for &(p_idx, _) in mut_params {
            let Some(arg) = ordered.get(p_idx).copied().flatten() else {
                continue;
            };
            let Some(arg_root) = expr_root_ident(&arg.value) else {
                // Unknown root expression passed to mut param -> conservatively mark aliased.
                self.aliased_call_targets.push((callee_key.to_string(), p_idx));
                continue;
            };
            if self.borrow_params.contains(arg_root) {
                self.mutated_params.insert(arg_root.to_string());
            }
            // If this mut argument forwards one of the caller's own `mut` params,
            // propagate aliasing from caller -> callee!
            if let Some(&caller_p_idx) = self.mut_param_idx_by_name.get(arg_root) {
                self.mut_alias_edges.push((
                    (self.f.key.clone(), caller_p_idx),
                    (callee_key.to_string(), p_idx),
                ));
            }
            let mut aliases = false;
            if let Some(rr) = recv_root {
                if rr == arg_root {
                    aliases = true;
                }
            }
            for (other_idx, other_arg_opt) in ordered.iter().enumerate() {
                if other_idx == p_idx {
                    continue;
                }
                let Some(other_arg) = other_arg_opt else {
                    continue;
                };
                match expr_root_ident(&other_arg.value) {
                    Some(oroot) if oroot == arg_root => {
                        aliases = true;
                        break;
                    }
                    None if expr_mentions_ident(&other_arg.value, arg_root) => {
                        aliases = true;
                        break;
                    }
                    _ => {}
                }
            }
            if aliases {
                self.aliased_call_targets.push((callee_key.to_string(), p_idx));
            }
        }
    }

    fn analyze_while_loop(
        &mut self,
        loop_span: Span,
        cond: &Expr,
        body: &[Stmt],
        prior_stmts: &[Stmt],
        block_inits: &HashMap<String, (Expr, Ty)>,
        prior_locals: &HashSet<String>,
    ) {
        if body.len() < 2 {
            return;
        }
        // 1. Match `while idx < end`
        let (idx_var, end_expr) = match &cond.kind {
            ExprKind::Binary {
                op: BinOp::Lt,
                left,
                right,
            } => match &left.kind {
                ExprKind::Ident(n) => (n.clone(), right.as_ref().clone()),
                _ => return,
            },
            _ => return,
        };

        // 2. Match trailing `idx += 1` or `idx = idx + 1`
        let step_stmt = body.last().unwrap();
        if !is_unit_increment(step_stmt, &idx_var) {
            return;
        }
        let inner_body = &body[..body.len() - 1];
        if inner_body.is_empty() {
            return;
        }

        // 3. Ensure `idx_var` is not modified in `inner_body` and `end_expr` is loop-invariant.
        let mut modified_vars = HashSet::new();
        collect_modified_vars(inner_body, &mut modified_vars);
        if modified_vars.contains(&idx_var) {
            return;
        }
        for mv in &modified_vars {
            if expr_mentions_ident(&end_expr, mv) {
                return;
            }
        }

        // 4. Vectorizability check: pure/numeric body with no control jumps/defer/trusted/impure calls.
        let mut loop_callees = Vec::new();
        let is_vec_safe = self.is_expr_loop_pure(&end_expr, &mut loop_callees)
            && self.is_body_vectorizable(inner_body, &mut loop_callees);
        if is_vec_safe {
            self.vectorizable_loops.push(CandidateVecLoop {
                span: loop_span,
                callees: loop_callees.clone(),
            });
        }

        // 5. Parallel reduction loop check (when cfg.auto_parallel).
        if !self.cfg.auto_parallel || !is_vec_safe {
            return;
        }

        // Parallel reduction codegen requires Int64 induction variable.
        let idx_ty = block_inits
            .get(&idx_var)
            .map(|(_, t)| t.clone())
            .or_else(|| self.local_types.get(&idx_var).cloned())
            .unwrap_or(Ty::Unknown);
        if !matches!(idx_ty.base_ty(), Ty::Int64) {
            return;
        }

        let start_expr = match block_inits.get(&idx_var) {
            Some((e, _)) => e.clone(),
            None => match find_last_assign_expr(prior_stmts, &idx_var) {
                Some(e) => e,
                None => return,
            },
        };

        if let Some((par_info, mut par_callees)) = self.match_parallel_reduction(
            loop_span,
            &idx_var,
            start_expr,
            end_expr,
            inner_body,
            block_inits,
            prior_locals,
        ) {
            par_callees.extend(loop_callees);
            self.parallel_loops.push(CandidateParLoop {
                span: loop_span,
                info: par_info,
                callees: par_callees,
            });
        }
    }

    fn is_body_vectorizable(&self, stmts: &[Stmt], callees: &mut Vec<String>) -> bool {
        for s in stmts {
            match &s.kind {
                StmtKind::Return { .. }
                | StmtKind::Break { .. }
                | StmtKind::Next { .. }
                | StmtKind::While { .. }
                | StmtKind::Defer(_) => return false,
                StmtKind::Proof(_) => {}
                StmtKind::Expr(e) => {
                    if !self.is_expr_loop_pure(e, callees) {
                        return false;
                    }
                }
                StmtKind::TypedLet { value, .. } => {
                    if !self.is_expr_loop_pure(value, callees) {
                        return false;
                    }
                }
                StmtKind::Assign { target, op, value } => {
                    if *op == AssignOp::CoalesceAssign || !self.is_expr_loop_pure(value, callees) {
                        return false;
                    }
                    match target {
                        AssignTarget::Expr(lhs) => match &lhs.kind {
                            ExprKind::Ident(_) => {}
                            ExprKind::Index { base, index } => {
                                if !self.is_expr_loop_pure(base, callees)
                                    || !self.is_expr_loop_pure(index, callees)
                                {
                                    return false;
                                }
                            }
                            _ => return false,
                        },
                        _ => return false,
                    }
                }
                StmtKind::For { .. } => return false,
            }
        }
        true
    }

    fn is_expr_loop_pure(&self, expr: &Expr, callees: &mut Vec<String>) -> bool {
        match &expr.kind {
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::Nil
            | ExprKind::Symbol(_)
            | ExprKind::FieldRef(_) => true,
            ExprKind::Ident(n) => {
                if is_impure_builtin_name(n) || self.index.extern_methods.contains(n) {
                    return false;
                }
                if !self.local_types.contains_key(n)
                    && !self.index.const_names.contains(n)
                    && self.index.known_free_fns.contains(n)
                {
                    callees.push(n.clone());
                }
                true
            }
            ExprKind::StringLit(_) | ExprKind::InterpolatedString(_) | ExprKind::ArrayLit(_) => {
                false
            }
            ExprKind::Tuple(es) => es.iter().all(|e| self.is_expr_loop_pure(e, callees)),
            ExprKind::Unary { op, expr } => {
                !matches!(op, UnaryOp::Mut | UnaryOp::Take | UnaryOp::Try)
                    && self.is_expr_loop_pure(expr, callees)
            }
            ExprKind::Binary { op, left, right } => {
                if *op == BinOp::In {
                    return false;
                }
                if *op == BinOp::Shl && !is_int_ty(&self.infer_expr_ty(left)) {
                    return false;
                }
                self.is_expr_loop_pure(left, callees) && self.is_expr_loop_pure(right, callees)
            }
            ExprKind::Index { base, index } => {
                self.is_expr_loop_pure(base, callees) && self.is_expr_loop_pure(index, callees)
            }
            ExprKind::FieldAccess { base, field, .. } => {
                !is_impure_builtin_name(field) && self.is_expr_loop_pure(base, callees)
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                if block.is_some() {
                    return false;
                }
                if !args.iter().all(|a| self.is_expr_loop_pure(&a.value, callees)) {
                    return false;
                }
                match &callee.kind {
                    ExprKind::Ident(n) => {
                        if is_impure_builtin_name(n) || self.index.extern_methods.contains(n) {
                            return false;
                        }
                        if is_pure_math_method(n) {
                            return true;
                        }
                        if self.index.known_free_fns.contains(n) {
                            callees.push(n.clone());
                            return true;
                        }
                        false
                    }
                    ExprKind::FieldAccess { base, field, .. } => {
                        if is_impure_builtin_name(field) {
                            return false;
                        }
                        if let ExprKind::Ident(bname) = &base.kind {
                            if bname == "Math" && is_pure_math_method(field) {
                                return true;
                            }
                            if is_impure_module_or_type(bname)
                                || self.index.extern_libs.contains(bname)
                            {
                                return false;
                            }
                        }
                        self.is_expr_loop_pure(base, callees)
                            && (is_pure_math_method(field) || is_readonly_aggregate_method(field))
                    }
                    _ => false,
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let cond_ok = match cond.as_ref() {
                    IfCond::Expr(e) => self.is_expr_loop_pure(e, callees),
                    IfCond::Binding { .. } => false,
                };
                cond_ok
                    && self.is_pure_expr_branch(then_branch, callees)
                    && elsifs.iter().all(|(c, b)| {
                        matches!(c, IfCond::Expr(e) if self.is_expr_loop_pure(e, callees))
                            && self.is_pure_expr_branch(b, callees)
                    })
                    && else_branch
                        .as_deref()
                        .is_none_or(|b| self.is_pure_expr_branch(b, callees))
            }
            ExprKind::TrustedBlock { .. }
            | ExprKind::Match { .. }
            | ExprKind::OrControl { .. }
            | ExprKind::Lambda { .. }
            | ExprKind::Range { .. }
            | ExprKind::Path { .. }
            | ExprKind::Forall { .. }
            | ExprKind::StructUpdate { .. }
            | ExprKind::MapLit(_)
            | ExprKind::Yield(_)
            | ExprKind::Spread(_) => false,
        }
    }

    fn is_pure_expr_branch(&self, stmts: &[Stmt], callees: &mut Vec<String>) -> bool {
        stmts.iter().all(|s| match &s.kind {
            StmtKind::Expr(e) => self.is_expr_loop_pure(e, callees),
            StmtKind::Proof(_) => true,
            _ => false,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn match_parallel_reduction(
        &self,
        loop_span: Span,
        idx_var: &str,
        start_expr: Expr,
        end_expr: Expr,
        inner_body: &[Stmt],
        block_inits: &HashMap<String, (Expr, Ty)>,
        prior_locals: &HashSet<String>,
    ) -> Option<(ParallelLoopInfo, Vec<String>)> {
        // Must be zero or more pure local bindings followed by one reduction assignment.
        let (prefix_stmts, red_stmt) = inner_body.split_at(inner_body.len() - 1);
        let red_stmt = &red_stmt[0];

        let mut local_subs: Vec<(String, Expr)> = Vec::new();
        let mut loop_locals: HashSet<String> = HashSet::new();
        let mut callees: Vec<String> = Vec::new();

        for s in prefix_stmts {
            match &s.kind {
                StmtKind::TypedLet { name, value, .. } => {
                    if name == idx_var
                        || block_inits.contains_key(name)
                        || prior_locals.contains(name)
                        || self.param_names.contains(name)
                    {
                        return None;
                    }
                    if !self.is_expr_loop_pure(value, &mut callees) {
                        return None;
                    }
                    let expanded = substitute_locals(value, &local_subs);
                    loop_locals.insert(name.clone());
                    local_subs.push((name.clone(), expanded));
                }
                StmtKind::Assign {
                    target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(name), .. }),
                    op: AssignOp::Assign,
                    value,
                } => {
                    if name == idx_var
                        || block_inits.contains_key(name)
                        || prior_locals.contains(name)
                        || self.param_names.contains(name)
                    {
                        return None;
                    }
                    if !self.is_expr_loop_pure(value, &mut callees) {
                        return None;
                    }
                    let expanded = substitute_locals(value, &local_subs);
                    loop_locals.insert(name.clone());
                    local_subs.push((name.clone(), expanded));
                }
                _ => return None,
            }
        }

        // Extract reduction variable, operation kind (Add vs Mul), and RHS expression.
        let (red_var, is_mul, raw_rhs) = match &red_stmt.kind {
            StmtKind::Assign {
                target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(acc), .. }),
                op,
                value,
            } => {
                if acc == idx_var || loop_locals.contains(acc) {
                    return None;
                }
                match op {
                    AssignOp::AddAssign => (acc.clone(), false, value.clone()),
                    AssignOp::MulAssign => (acc.clone(), true, value.clone()),
                    AssignOp::Assign => match &value.kind {
                        ExprKind::Binary {
                            op: BinOp::Add,
                            left,
                            right,
                        } => {
                            if matches!(&left.kind, ExprKind::Ident(n) if n == acc) {
                                (acc.clone(), false, right.as_ref().clone())
                            } else if matches!(&right.kind, ExprKind::Ident(n) if n == acc) {
                                (acc.clone(), false, left.as_ref().clone())
                            } else {
                                return None;
                            }
                        }
                        ExprKind::Binary {
                            op: BinOp::Mul,
                            left,
                            right,
                        } => {
                            if matches!(&left.kind, ExprKind::Ident(n) if n == acc) {
                                (acc.clone(), true, right.as_ref().clone())
                            } else if matches!(&right.kind, ExprKind::Ident(n) if n == acc) {
                                (acc.clone(), true, left.as_ref().clone())
                            } else {
                                return None;
                            }
                        }
                        _ => return None,
                    },
                    _ => return None,
                }
            }
            _ => return None,
        };

        let rhs_expr = substitute_locals(&raw_rhs, &local_subs);

        // RHS must be pure and must NOT read `red_var` (no loop-carried dep outside reduction).
        if !self.is_expr_loop_pure(&rhs_expr, &mut callees) || expr_mentions_ident(&rhs_expr, &red_var) {
            return None;
        }
        // `red_var` must have been initialized before the loop.
        let acc_ty = block_inits
            .get(&red_var)
            .map(|(_, t)| t.clone())
            .or_else(|| self.local_types.get(&red_var).cloned())
            .unwrap_or(Ty::Unknown);
        let rhs_ty = self.infer_expr_ty(&rhs_expr);

        let is_f64 = matches!(acc_ty.base_ty(), Ty::Float64)
            || (matches!(acc_ty, Ty::Unknown) && matches!(rhs_ty.base_ty(), Ty::Float64));
        let is_i64 = matches!(acc_ty.base_ty(), Ty::Int64)
            || (matches!(acc_ty, Ty::Unknown) && matches!(rhs_ty.base_ty(), Ty::Int64));

        let reduction_op = if is_f64 {
            if is_mul {
                ReductionOp::MulF64
            } else {
                ReductionOp::AddF64
            }
        } else if is_i64 {
            if is_mul {
                ReductionOp::MulI64
            } else {
                ReductionOp::AddI64
            }
        } else {
            return None;
        };

        Some((
            ParallelLoopInfo {
                loop_span,
                induction_var: idx_var.to_string(),
                start_expr,
                end_expr,
                reduction_var: red_var,
                reduction_op,
                rhs_expr,
            },
            callees,
        ))
    }
}

fn analyze_single_fn(
    f: &CollectedFn<'_>,
    index: &SharedIndex<'_>,
    cfg: &OptConfig,
) -> LocalFnAnalysis {
    let mut walker = FnWalker::new(f, index, cfg);
    walker.walk_body();

    let mut mut_params = Vec::new();
    let mut reg_idx = 0usize;
    let mut has_any_mut_param = false;
    for p in &f.decl.params {
        match p {
            Param::Regular { mode, name, .. } => {
                if *mode == ParamMode::Mut {
                    mut_params.push((reg_idx, name.clone()));
                    has_any_mut_param = true;
                } else if *mode == ParamMode::Using {
                    has_any_mut_param = true;
                }
                reg_idx += 1;
            }
            Param::Uses { items, .. } => {
                if items.iter().any(|i| i.is_mut) {
                    has_any_mut_param = true;
                }
            }
        }
    }

    let readonly_params: HashSet<String> = walker
        .borrow_params
        .difference(&walker.mutated_params)
        .cloned()
        .collect();

    let has_ensures = cfg.runtime_contracts
        && f.decl
            .contracts
            .iter()
            .any(|c| matches!(c.kind, ContractKind::Ensures));

    let tail_recursive = f.decl.name != "main"
        && !walker.has_defer
        && !walker.has_task_scope
        && !has_ensures
        && !walker.has_droppable_local
        && !has_any_mut_param
        && check_strict_tail_recursion(f);

    LocalFnAnalysis {
        key: f.key.clone(),
        is_main: f.owner.is_none() && f.decl.name == "main",
        is_total: f.decl.modifiers.is_total,
        local_purity: walker.purity,
        callees: walker.callees,
        stmt_count: walker.stmt_count,
        has_loops: walker.has_loops,
        has_nested_loops: walker.has_nested_loops,
        has_trusted: walker.has_trusted,
        has_trapping_or_contracts: walker.has_trapping,
        tail_recursive,
        readonly_params,
        mut_params,
        aliased_call_targets: walker.aliased_call_targets,
        mut_alias_edges: walker.mut_alias_edges,
        vectorizable_loops: walker.vectorizable_loops,
        parallel_loops: walker.parallel_loops,
    }
}

fn check_strict_tail_recursion(f: &CollectedFn<'_>) -> bool {
    let mut tail_calls = 0usize;
    let mut non_tail_calls = 0usize;
    match &f.decl.body {
        Some(FnBody::Expr(e)) => {
            count_self_calls_expr(
                e,
                &f.decl.name,
                f.owner.is_some(),
                true,
                &mut tail_calls,
                &mut non_tail_calls,
            );
        }
        Some(FnBody::Block(stmts)) => {
            count_self_calls_stmts(
                stmts,
                &f.decl.name,
                f.owner.is_some(),
                true,
                &mut tail_calls,
                &mut non_tail_calls,
            );
        }
        None => return false,
    }
    tail_calls > 0 && non_tail_calls == 0
}

fn is_self_call_callee(callee: &Expr, fn_name: &str, is_method: bool) -> bool {
    match &callee.kind {
        ExprKind::Ident(n) => n == fn_name,
        ExprKind::FieldAccess { base, field, .. } if is_method => {
            field == fn_name && matches!(&base.kind, ExprKind::Ident(b) if b == "self")
        }
        _ => false,
    }
}

fn count_self_calls_stmts(
    stmts: &[Stmt],
    fn_name: &str,
    is_method: bool,
    in_tail: bool,
    tail_calls: &mut usize,
    non_tail_calls: &mut usize,
) {
    let last_idx = stmts.len().saturating_sub(1);
    for (idx, stmt) in stmts.iter().enumerate() {
        let stmt_tail = in_tail && idx == last_idx;
        match &stmt.kind {
            StmtKind::Expr(e) => {
                count_self_calls_expr(e, fn_name, is_method, stmt_tail, tail_calls, non_tail_calls);
            }
            StmtKind::Return { value, guard } => {
                if let Some(g) = guard {
                    let ge = match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => e,
                    };
                    count_self_calls_expr(ge, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
                if let Some(v) = value {
                    count_self_calls_expr(v, fn_name, is_method, true, tail_calls, non_tail_calls);
                }
            }
            StmtKind::TypedLet { value, .. } => {
                count_self_calls_expr(value, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::Assign { target, value, .. } => {
                match target {
                    AssignTarget::Expr(lhs) => {
                        count_self_calls_expr(
                            lhs,
                            fn_name,
                            is_method,
                            false,
                            tail_calls,
                            non_tail_calls,
                        );
                    }
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            count_self_calls_expr(
                                t,
                                fn_name,
                                is_method,
                                false,
                                tail_calls,
                                non_tail_calls,
                            );
                        }
                    }
                    AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                }
                count_self_calls_expr(value, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::While { cond, body, .. } => {
                count_self_calls_expr(cond, fn_name, is_method, false, tail_calls, non_tail_calls);
                count_self_calls_stmts(body, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(g) = guard {
                    let ge = match g {
                        PostfixGuard::If(e) | PostfixGuard::Unless(e) => e,
                    };
                    count_self_calls_expr(ge, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
            }
            StmtKind::Defer(body) => {
                count_self_calls_stmts(body, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::For { iter, body, .. } => {
                count_self_calls_expr(iter, fn_name, is_method, false, tail_calls, non_tail_calls);
                count_self_calls_stmts(body, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            StmtKind::Proof(_) => {}
        }
    }
}

fn count_self_calls_expr(
    expr: &Expr,
    fn_name: &str,
    is_method: bool,
    in_tail: bool,
    tail_calls: &mut usize,
    non_tail_calls: &mut usize,
) {
    match &expr.kind {
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            if is_self_call_callee(callee, fn_name, is_method) && block.is_none() {
                if in_tail {
                    *tail_calls += 1;
                } else {
                    *non_tail_calls += 1;
                }
            } else {
                count_self_calls_expr(callee, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            for a in args {
                count_self_calls_expr(&a.value, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            if let Some(blk) = block {
                count_self_calls_stmts(&blk.body, fn_name, is_method, false, tail_calls, non_tail_calls);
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
                    count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
            }
            count_self_calls_stmts(then_branch, fn_name, is_method, in_tail, tail_calls, non_tail_calls);
            for (c, b) in elsifs {
                match c {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
                    }
                }
                count_self_calls_stmts(b, fn_name, is_method, in_tail, tail_calls, non_tail_calls);
            }
            if let Some(eb) = else_branch {
                count_self_calls_stmts(eb, fn_name, is_method, in_tail, tail_calls, non_tail_calls);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            count_self_calls_expr(scrutinee, fn_name, is_method, false, tail_calls, non_tail_calls);
            for arm in arms {
                count_self_calls_pattern(
                    &arm.pattern,
                    fn_name,
                    is_method,
                    tail_calls,
                    non_tail_calls,
                );
                count_self_calls_stmts(&arm.body, fn_name, is_method, in_tail, tail_calls, non_tail_calls);
            }
        }
        ExprKind::Unary { expr, .. } => {
            count_self_calls_expr(expr, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::Binary { left, right, .. } => {
            count_self_calls_expr(left, fn_name, is_method, false, tail_calls, non_tail_calls);
            count_self_calls_expr(right, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::Index { base, index } => {
            count_self_calls_expr(base, fn_name, is_method, false, tail_calls, non_tail_calls);
            count_self_calls_expr(index, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            count_self_calls_expr(base, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
            for e in es {
                count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                count_self_calls_expr(s, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
            if let Some(e) = end {
                count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::OrControl { expr, fallback } => {
            count_self_calls_expr(expr, fn_name, is_method, false, tail_calls, non_tail_calls);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
                }
                OrFallback::Block(stmts) => {
                    count_self_calls_stmts(
                        stmts,
                        fn_name,
                        is_method,
                        false,
                        tail_calls,
                        non_tail_calls,
                    );
                }
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
            }
        }
        ExprKind::Lambda { body, .. } => {
            count_self_calls_expr(body, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::TrustedBlock { body, .. } => {
            count_self_calls_stmts(body, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        ExprKind::Forall { domain, body, .. } => {
            count_self_calls_expr(domain, fn_name, is_method, false, tail_calls, non_tail_calls);
            count_self_calls_expr(body, fn_name, is_method, false, tail_calls, non_tail_calls);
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
        ExprKind::StructUpdate { base, updates } => {
            count_self_calls_expr(base, fn_name, is_method, false, tail_calls, non_tail_calls);
            for (_, v) in updates {
                count_self_calls_expr(v, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                count_self_calls_expr(k, fn_name, is_method, false, tail_calls, non_tail_calls);
                count_self_calls_expr(v, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::Yield(args) => {
            for a in args {
                count_self_calls_expr(a, fn_name, is_method, false, tail_calls, non_tail_calls);
            }
        }
        ExprKind::Spread(inner) => {
            count_self_calls_expr(inner, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
    }
}

fn count_self_calls_pattern(
    pat: &Pattern,
    fn_name: &str,
    is_method: bool,
    tail_calls: &mut usize,
    non_tail_calls: &mut usize,
) {
    match pat {
        Pattern::Literal(e) => {
            count_self_calls_expr(e, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        Pattern::Range { start, end, .. } => {
            count_self_calls_expr(start, fn_name, is_method, false, tail_calls, non_tail_calls);
            count_self_calls_expr(end, fn_name, is_method, false, tail_calls, non_tail_calls);
        }
        Pattern::Or(ps) | Pattern::Tuple(ps) => {
            for p in ps {
                count_self_calls_pattern(p, fn_name, is_method, tail_calls, non_tail_calls);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                count_self_calls_pattern(a, fn_name, is_method, tail_calls, non_tail_calls);
            }
        }
        Pattern::Wildcard | Pattern::Ident(_) => {}
    }
}

fn expr_root_ident(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Ident(n) => Some(n.as_str()),
        ExprKind::FieldRef(f) => Some(f.as_str()),
        ExprKind::Unary {
            op: UnaryOp::Mut | UnaryOp::Take,
            expr,
        } => expr_root_ident(expr),
        ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => expr_root_ident(base),
        _ => None,
    }
}

fn expr_mentions_ident(expr: &Expr, name: &str) -> bool {
    match &expr.kind {
        ExprKind::Ident(n) => n == name,
        ExprKind::Unary { expr, .. } => expr_mentions_ident(expr, name),
        ExprKind::Binary { left, right, .. } => {
            expr_mentions_ident(left, name) || expr_mentions_ident(right, name)
        }
        ExprKind::Index { base, index } => {
            expr_mentions_ident(base, name) || expr_mentions_ident(index, name)
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            expr_mentions_ident(base, name)
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            expr_mentions_ident(callee, name)
                || args.iter().any(|a| expr_mentions_ident(&a.value, name))
                || block
                    .as_ref()
                    .is_some_and(|b| b.body.iter().any(|s| stmt_mentions_ident(s, name)))
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
            es.iter().any(|e| expr_mentions_ident(e, name))
        }
        ExprKind::InterpolatedString(parts) => parts.iter().any(|p| match p {
            StringPart::Expr(e) => expr_mentions_ident(e, name),
            StringPart::Literal(_) => false,
        }),
        ExprKind::Range { start, end, .. } => {
            start.as_deref().is_some_and(|e| expr_mentions_ident(e, name))
                || end.as_deref().is_some_and(|e| expr_mentions_ident(e, name))
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let c_hit = match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => expr_mentions_ident(e, name),
            };
            c_hit
                || then_branch.iter().any(|s| stmt_mentions_ident(s, name))
                || elsifs.iter().any(|(c, b)| {
                    (match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            expr_mentions_ident(e, name)
                        }
                    }) || b.iter().any(|s| stmt_mentions_ident(s, name))
                })
                || else_branch
                    .as_deref()
                    .is_some_and(|b| b.iter().any(|s| stmt_mentions_ident(s, name)))
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_mentions_ident(scrutinee, name)
                || arms.iter().any(|a| {
                    pattern_mentions_ident(&a.pattern, name)
                        || (!pattern_binds_ident(&a.pattern, name)
                            && a.body.iter().any(|s| stmt_mentions_ident(s, name)))
                })
        }
        ExprKind::OrControl { expr, fallback } => {
            expr_mentions_ident(expr, name)
                || match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                        expr_mentions_ident(e, name)
                    }
                    OrFallback::Block(stmts) => stmts.iter().any(|s| stmt_mentions_ident(s, name)),
                    _ => false,
                }
        }
        ExprKind::Lambda { params, body } => {
            !params.iter().any(|p| p == name) && expr_mentions_ident(body, name)
        }
        ExprKind::TrustedBlock { body, .. } => body.iter().any(|s| stmt_mentions_ident(s, name)),
        ExprKind::Forall { var, domain, body } => {
            expr_mentions_ident(domain, name) || (var != name && expr_mentions_ident(body, name))
        }
        ExprKind::StructUpdate { base, updates } => {
            expr_mentions_ident(base, name)
                || updates.iter().any(|(_, v)| expr_mentions_ident(v, name))
        }
        ExprKind::MapLit(entries) => entries
            .iter()
            .any(|(k, v)| expr_mentions_ident(k, name) || expr_mentions_ident(v, name)),
        ExprKind::Yield(args) => args.iter().any(|a| expr_mentions_ident(a, name)),
        ExprKind::Spread(inner) => expr_mentions_ident(inner, name),
        _ => false,
    }
}

fn pattern_binds_ident(pat: &Pattern, name: &str) -> bool {
    match pat {
        Pattern::Ident(n) => n == name,
        Pattern::Tuple(ps) | Pattern::Or(ps) => ps.iter().any(|p| pattern_binds_ident(p, name)),
        Pattern::Variant { args, .. } => args.iter().any(|a| pattern_binds_ident(a, name)),
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => false,
    }
}

fn pattern_mentions_ident(pat: &Pattern, name: &str) -> bool {
    match pat {
        Pattern::Literal(e) => expr_mentions_ident(e, name),
        Pattern::Range { start, end, .. } => {
            expr_mentions_ident(start, name) || expr_mentions_ident(end, name)
        }
        Pattern::Or(ps) | Pattern::Tuple(ps) => ps.iter().any(|p| pattern_mentions_ident(p, name)),
        Pattern::Variant { args, .. } => args.iter().any(|a| pattern_mentions_ident(a, name)),
        Pattern::Wildcard | Pattern::Ident(_) => false,
    }
}

fn collect_pattern_bound_vars(pat: &Pattern, out: &mut HashSet<String>) {
    match pat {
        Pattern::Ident(n) if n != "_" => {
            out.insert(n.clone());
        }
        Pattern::Tuple(ps) | Pattern::Or(ps) => {
            for p in ps {
                collect_pattern_bound_vars(p, out);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                collect_pattern_bound_vars(a, out);
            }
        }
        _ => {}
    }
}

fn stmt_mentions_ident(stmt: &Stmt, name: &str) -> bool {
    match &stmt.kind {
        StmtKind::Expr(e) => expr_mentions_ident(e, name),
        StmtKind::TypedLet { value, .. } => expr_mentions_ident(value, name),
        StmtKind::Assign { target, value, .. } => {
            expr_mentions_ident(value, name)
                || match target {
                    AssignTarget::Expr(lhs) => expr_mentions_ident(lhs, name),
                    AssignTarget::Multi(targets) => {
                        targets.iter().any(|t| expr_mentions_ident(t, name))
                    }
                    AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => false,
                }
        }
        StmtKind::Return { value, guard } => {
            value.as_ref().is_some_and(|v| expr_mentions_ident(v, name))
                || guard.as_ref().is_some_and(|g| match g {
                    PostfixGuard::If(e) | PostfixGuard::Unless(e) => expr_mentions_ident(e, name),
                })
        }
        StmtKind::Break { guard } | StmtKind::Next { guard } => {
            guard.as_ref().is_some_and(|g| match g {
                PostfixGuard::If(e) | PostfixGuard::Unless(e) => expr_mentions_ident(e, name),
            })
        }
        StmtKind::While { cond, body, .. } => {
            expr_mentions_ident(cond, name) || body.iter().any(|s| stmt_mentions_ident(s, name))
        }
        StmtKind::For {
            pattern,
            iter,
            body,
        } => {
            expr_mentions_ident(iter, name)
                || pattern_mentions_ident(pattern, name)
                || (!pattern_binds_ident(pattern, name)
                    && body.iter().any(|s| stmt_mentions_ident(s, name)))
        }
        StmtKind::Defer(body) | StmtKind::Proof(body) => {
            body.iter().any(|s| stmt_mentions_ident(s, name))
        }
    }
}

fn is_int_lit_one(expr: &Expr) -> bool {
    if let ExprKind::IntLit(raw) = &expr.kind {
        let num_part = raw.split('_').next().unwrap_or("");
        num_part == "1" || num_part == "0x1" || num_part == "0b1"
    } else {
        false
    }
}

fn is_unit_increment(stmt: &Stmt, idx_var: &str) -> bool {
    match &stmt.kind {
        StmtKind::Assign {
            target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
            op: AssignOp::AddAssign,
            value,
        } => n == idx_var && is_int_lit_one(value),
        StmtKind::Assign {
            target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
            op: AssignOp::Assign,
            value:
                Expr {
                    kind:
                        ExprKind::Binary {
                            op: BinOp::Add,
                            left,
                            right,
                        },
                    ..
                },
        } => {
            n == idx_var
                && ((matches!(&left.kind, ExprKind::Ident(l) if l == idx_var) && is_int_lit_one(right))
                    || (matches!(&right.kind, ExprKind::Ident(r) if r == idx_var)
                        && is_int_lit_one(left)))
        }
        _ => false,
    }
}

fn collect_modified_vars(stmts: &[Stmt], out: &mut HashSet<String>) {
    for s in stmts {
        match &s.kind {
            StmtKind::TypedLet { name, value, .. } => {
                out.insert(name.clone());
                collect_modified_vars_expr(value, out);
            }
            StmtKind::Assign { target, value, .. } => {
                collect_modified_vars_expr(value, out);
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let Some(root) = expr_root_ident(lhs) {
                            out.insert(root.to_string());
                        }
                        collect_modified_vars_expr(lhs, out);
                    }
                    AssignTarget::Tuple(names) => {
                        for n in names {
                            out.insert(n.clone());
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            if let Some(root) = expr_root_ident(t) {
                                if root != "_" {
                                    out.insert(root.to_string());
                                }
                            }
                            collect_modified_vars_expr(t, out);
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        for (_, binding) in fields {
                            if binding != "_" {
                                out.insert(binding.clone());
                            }
                        }
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    collect_modified_vars_expr(v, out);
                }
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    collect_modified_vars_expr(e, out);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    collect_modified_vars_expr(e, out);
                }
            }
            StmtKind::While { cond, body, .. } => {
                collect_modified_vars_expr(cond, out);
                collect_modified_vars(body, out);
            }
            StmtKind::Defer(body) => {
                collect_modified_vars(body, out);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                collect_modified_vars_expr(iter, out);
                collect_pattern_bound_vars(pattern, out);
                collect_modified_vars(body, out);
            }
            StmtKind::Expr(e) => collect_modified_vars_expr(e, out),
            StmtKind::Proof(_) => {}
        }
    }
}

fn collect_modified_vars_expr(expr: &Expr, out: &mut HashSet<String>) {
    match &expr.kind {
        ExprKind::Unary { op, expr: inner } => {
            if matches!(op, UnaryOp::Mut) {
                if let Some(root) = expr_root_ident(inner) {
                    out.insert(root.to_string());
                }
            }
            collect_modified_vars_expr(inner, out);
        }
        ExprKind::Binary { left, right, .. } => {
            collect_modified_vars_expr(left, out);
            collect_modified_vars_expr(right, out);
        }
        ExprKind::Index { base, index } => {
            collect_modified_vars_expr(base, out);
            collect_modified_vars_expr(index, out);
        }
        ExprKind::FieldAccess { base, field, .. } => {
            if field.ends_with('!') {
                if let Some(root) = expr_root_ident(base) {
                    out.insert(root.to_string());
                }
            }
            collect_modified_vars_expr(base, out);
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            match cond.as_ref() {
                IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                    collect_modified_vars_expr(e, out);
                }
            }
            collect_modified_vars(then_branch, out);
            for (c, b) in elsifs {
                match c {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        collect_modified_vars_expr(e, out);
                    }
                }
                collect_modified_vars(b, out);
            }
            if let Some(eb) = else_branch {
                collect_modified_vars(eb, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_modified_vars_expr(scrutinee, out);
            for a in arms {
                collect_modified_vars(&a.body, out);
            }
        }
        ExprKind::OrControl { expr, fallback } => {
            collect_modified_vars_expr(expr, out);
            match fallback {
                OrFallback::Block(stmts) => collect_modified_vars(stmts, out),
                OrFallback::Expr(e) | OrFallback::Return(Some(e)) => {
                    collect_modified_vars_expr(e, out);
                }
                _ => {}
            }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            collect_modified_vars_expr(callee, out);
            for a in args {
                collect_modified_vars_expr(&a.value, out);
            }
            if let Some(blk) = block {
                collect_modified_vars(&blk.body, out);
            }
        }
        ExprKind::Tuple(es) | ExprKind::ArrayLit(es) | ExprKind::Yield(es) => {
            for e in es {
                collect_modified_vars_expr(e, out);
            }
        }
        ExprKind::TrustedBlock { body, .. } => collect_modified_vars(body, out),
        _ => {}
    }
}

fn find_last_assign_expr(stmts: &[Stmt], var: &str) -> Option<Expr> {
    for s in stmts.iter().rev() {
        match &s.kind {
            StmtKind::TypedLet { name, value, .. } if name == var => return Some(value.clone()),
            StmtKind::Assign {
                target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(n), .. }),
                op: AssignOp::Assign,
                value,
            } if n == var => return Some(value.clone()),
            _ => {}
        }
    }
    None
}

fn substitute_locals(expr: &Expr, subs: &[(String, Expr)]) -> Expr {
    if subs.is_empty() {
        return expr.clone();
    }
    let kind = match &expr.kind {
        ExprKind::Ident(n) => {
            for (k, v) in subs.iter().rev() {
                if k == n {
                    return v.clone();
                }
            }
            expr.kind.clone()
        }
        ExprKind::Unary { op, expr: inner } => ExprKind::Unary {
            op: *op,
            expr: Box::new(substitute_locals(inner, subs)),
        },
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op: *op,
            left: Box::new(substitute_locals(left, subs)),
            right: Box::new(substitute_locals(right, subs)),
        },
        ExprKind::Index { base, index } => ExprKind::Index {
            base: Box::new(substitute_locals(base, subs)),
            index: Box::new(substitute_locals(index, subs)),
        },
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav,
        } => ExprKind::FieldAccess {
            base: Box::new(substitute_locals(base, subs)),
            field: field.clone(),
            safe_nav: *safe_nav,
        },
        ExprKind::Call {
            callee,
            type_args,
            args,
            block,
        } => ExprKind::Call {
            callee: Box::new(substitute_locals(callee, subs)),
            type_args: type_args.clone(),
            args: args
                .iter()
                .map(|a| Arg {
                    name: a.name.clone(),
                    value: substitute_locals(&a.value, subs),
                    span: a.span,
                })
                .collect(),
            block: block.clone(),
        },
        ExprKind::Tuple(es) => ExprKind::Tuple(es.iter().map(|e| substitute_locals(e, subs)).collect()),
        ExprKind::StructUpdate { base, updates } => ExprKind::StructUpdate {
            base: Box::new(substitute_locals(base, subs)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), substitute_locals(v, subs)))
                .collect(),
        },
        ExprKind::MapLit(entries) => ExprKind::MapLit(
            entries
                .iter()
                .map(|(k, v)| (substitute_locals(k, subs), substitute_locals(v, subs)))
                .collect(),
        ),
        ExprKind::Yield(args) => {
            ExprKind::Yield(args.iter().map(|a| substitute_locals(a, subs)).collect())
        }
        ExprKind::Spread(inner) => ExprKind::Spread(Box::new(substitute_locals(inner, subs))),
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let sub_cond = |c: &IfCond| -> IfCond {
                match c {
                    IfCond::Expr(e) => IfCond::Expr(substitute_locals(e, subs)),
                    IfCond::Binding { pattern, value } => IfCond::Binding {
                        pattern: pattern.clone(),
                        value: substitute_locals(value, subs),
                    },
                }
            };
            let sub_stmts = |stmts: &[Stmt]| -> Vec<Stmt> {
                stmts
                    .iter()
                    .map(|s| match &s.kind {
                        StmtKind::Expr(e) => Stmt {
                            kind: StmtKind::Expr(substitute_locals(e, subs)),
                            span: s.span,
                        },
                        _ => s.clone(),
                    })
                    .collect()
            };
            ExprKind::If {
                cond: Box::new(sub_cond(cond)),
                then_branch: sub_stmts(then_branch),
                elsifs: elsifs
                    .iter()
                    .map(|(c, b)| (sub_cond(c), sub_stmts(b)))
                    .collect(),
                else_branch: else_branch.as_ref().map(|b| sub_stmts(b)),
            }
        }
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => ExprKind::Range {
            start: start.as_ref().map(|e| Box::new(substitute_locals(e, subs))),
            end: end.as_ref().map(|e| Box::new(substitute_locals(e, subs))),
            inclusive: *inclusive,
        },
        _ => expr.kind.clone(),
    };
    Expr {
        kind,
        span: expr.span,
    }
}
