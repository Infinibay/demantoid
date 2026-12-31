mod analysis;
mod checks_block;
mod checks_expr;
mod havoc;
mod ir;
mod loop_infer;
mod lower_ctrl;
mod lower_expr;
mod lower_stmt;
mod obligations;
mod types;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::{CheckedProgram, Ty};

use crate::bigint::BigInt;

use analysis::*;
pub use analysis::parse_int_lit;
pub use ir::*;

#[derive(Debug, Clone)]
struct DivCheck {
    lhs: VirExpr,
    rhs: VirExpr,
    signed_min: Option<BigInt>,
    guards: Vec<VirExpr>,
    span: Span,
}

#[derive(Debug, Clone)]
struct CallCheck {
    callee: String,
    args: Vec<VirExpr>,
    guards: Vec<VirExpr>,
    span: Span,
}

#[derive(Debug, Clone)]
struct CastCheck {
    expr: VirExpr,
    min: BigInt,
    max: BigInt,
    guards: Vec<VirExpr>,
    span: Span,
}

#[derive(Debug, Clone)]
struct ExtraCheck {
    name_suffix: String,
    kind: ObligationKind,
    extra_params: Vec<(String, VirType)>,
    guards: Vec<VirExpr>,
    goal: VirExpr,
    span: Span,
}

#[derive(Debug, Clone)]
struct GpuBarrierCheck {
    guards: Vec<VirExpr>,
    span: Span,
}

#[derive(Debug, Clone)]
struct GpuWriteCheck {
    slice_name: String,
    index: VirExpr,
    guards: Vec<VirExpr>,
    span: Span,
}

#[derive(Default)]
struct CheckCollector {
    divs: Vec<DivCheck>,
    calls: Vec<CallCheck>,
    casts: Vec<CastCheck>,
    extra: Vec<ExtraCheck>,
    gpu_barriers: Vec<GpuBarrierCheck>,
    gpu_writes: Vec<GpuWriteCheck>,
    callees_seen: Vec<(String, Span)>,
}

type CpsCont<'c> =
    dyn Fn(VirExpr, Option<&Expr>, &HashMap<String, VirExpr>, &HashMap<String, Ty>) -> VirExpr + 'c;
type EnvCont<'c> = dyn Fn(&HashMap<String, VirExpr>) -> VirExpr + 'c;

struct LoopKont<'c> {
    on_break: &'c CpsCont<'c>,
    on_next: &'c CpsCont<'c>,
}

struct StructInvTarget<'a> {
    field_path: Vec<String>,
    struct_name: String,
    struct_ty: TypeExpr,
    outer_const_env: HashMap<String, VirExpr>,
    const_env: HashMap<String, VirExpr>,
    const_types: HashMap<String, Ty>,
    inv_expr: &'a Expr,
    is_view: bool,
}

struct FnEntry<'a> {
    decl: &'a FnDecl,
    full_name: String,
    bare_name: Option<String>,
    mod_prefix: Option<String>,
    program_idx: usize,
    owner_ty: Option<&'a TypeExpr>,
    impl_generics: &'a [GenericParam],
    is_extern_spec: bool,
}

pub struct VirLowerer<'a> {
    checked: &'a CheckedProgram,
    refinements: HashMap<String, Expr>,
    structs: HashMap<String, StructDecl>,
    enums: HashMap<String, EnumDecl>,
    consts: HashMap<String, (TypeExpr, Expr)>,
    module_consts: HashMap<(String, String), (TypeExpr, Expr)>,
    known_modules: HashSet<String>,
    all_entry_full_names: HashSet<String>,
    known_summary_fns: HashSet<String>,
    fn_has_mut_params: HashMap<String, bool>,
    fn_summaries: HashMap<String, VirFnSummary>,
    fn_param_info: HashMap<String, Vec<(String, ParamMode, Option<Expr>)>>,
    fn_decreases: HashMap<String, Vec<VirExpr>>,
    verified_fns: HashSet<String>,
    mutating_self_fns: HashSet<String>,
    current_mod_prefix: RefCell<Option<String>>,
    current_program_idx: Cell<usize>,
    current_var_type_exprs: RefCell<HashMap<String, TypeExpr>>,
    current_const_env: RefCell<HashMap<String, VirExpr>>,
    in_bool_obligation_cps: Cell<bool>,
    in_spec_fn: Cell<bool>,
    tmp_counter: Cell<usize>,
}

impl<'a> VirLowerer<'a> {
    pub fn new(checked: &'a CheckedProgram) -> Self {
        let mut refinements = HashMap::new();
        let mut structs = HashMap::new();
        let mut enums = HashMap::new();
        let mut consts = HashMap::new();
        let mut module_consts = HashMap::new();
        let mut known_modules = HashSet::new();

        if let Some(m) = &checked.program.module {
            known_modules.insert(m.clone());
        }
        for p in &checked.imported_programs {
            if let Some(m) = &p.module {
                known_modules.insert(m.clone());
            }
        }
        for alias in checked.import_aliases.keys() {
            known_modules.insert(alias.clone());
        }
        for target in checked.import_aliases.values() {
            known_modules.insert(target.clone());
        }

        #[allow(clippy::too_many_arguments)]
        fn collect_decls(
            items: &[Item],
            mod_name: Option<&str>,
            refinements: &mut HashMap<String, Expr>,
            structs: &mut HashMap<String, StructDecl>,
            enums: &mut HashMap<String, EnumDecl>,
            consts: &mut HashMap<String, (TypeExpr, Expr)>,
            module_consts: &mut HashMap<(String, String), (TypeExpr, Expr)>,
            known_modules: &mut HashSet<String>,
        ) {
            for item in items {
                match &item.kind {
                    ItemKind::Module(m) => {
                        known_modules.insert(m.name.clone());
                        collect_decls(
                            &m.items,
                            Some(&m.name),
                            refinements,
                            structs,
                            enums,
                            consts,
                            module_consts,
                            known_modules,
                        );
                    }
                    ItemKind::TypeAlias(ta) => {
                        if let Some(pred) = &ta.refinement {
                            refinements.insert(ta.name.clone(), pred.clone());
                        }
                    }
                    ItemKind::Struct(st) => {
                        structs.insert(st.name.clone(), st.clone());
                    }
                    ItemKind::Enum(en) => {
                        enums.insert(en.name.clone(), en.clone());
                    }
                    ItemKind::Const(c) => {
                        consts.insert(c.name.clone(), (c.ty.clone(), c.value.clone()));
                        if let Some(m) = mod_name {
                            module_consts.insert(
                                (m.to_string(), c.name.clone()),
                                (c.ty.clone(), c.value.clone()),
                            );
                        }
                    }
                    ItemKind::ExternSpec(es) => {
                        known_modules.insert(es.lib_name.clone());
                    }
                    _ => {}
                }
            }
        }

        for p in &checked.imported_programs {
            collect_decls(
                &p.items,
                p.module.as_deref(),
                &mut refinements,
                &mut structs,
                &mut enums,
                &mut consts,
                &mut module_consts,
                &mut known_modules,
            );
        }
        collect_decls(
            &checked.program.items,
            checked.program.module.as_deref(),
            &mut refinements,
            &mut structs,
            &mut enums,
            &mut consts,
            &mut module_consts,
            &mut known_modules,
        );

        Self {
            checked,
            refinements,
            structs,
            enums,
            consts,
            module_consts,
            known_modules,
            all_entry_full_names: HashSet::new(),
            known_summary_fns: HashSet::new(),
            fn_has_mut_params: HashMap::new(),
            fn_summaries: HashMap::new(),
            fn_param_info: HashMap::new(),
            fn_decreases: HashMap::new(),
            verified_fns: HashSet::new(),
            mutating_self_fns: HashSet::new(),
            current_mod_prefix: RefCell::new(None),
            current_program_idx: Cell::new(checked.imported_programs.len()),
            current_var_type_exprs: RefCell::new(HashMap::new()),
            current_const_env: RefCell::new(HashMap::new()),
            in_bool_obligation_cps: Cell::new(false),
            in_spec_fn: Cell::new(false),
            tmp_counter: Cell::new(0),
        }
    }

    pub(super) fn resolve_module_alias(&self, dotted: &str) -> Option<String> {
        let prog_idx = self.current_program_idx.get();
        if let Some(local_map) = self.checked.imported_local_aliases.get(prog_idx) {
            if let Some(target) = local_map.get(dotted) {
                return Some(target.clone());
            }
        }
        if let Some(target) = self.checked.import_aliases.get(dotted) {
            return Some(target.clone());
        }
        if self.known_modules.contains(dotted) {
            return Some(dotted.to_string());
        }
        None
    }

    pub(super) fn resolve_unqualified_summary_fn(&self, name: &str) -> Option<String> {
        let cur_mod = self.current_mod_prefix.borrow().clone();
        if let Some(ref mp) = cur_mod {
            let mut prefix: &str = mp.as_str();
            loop {
                let cand = format!("{prefix}::{name}");
                if self.known_summary_fns.contains(&cand) || self.fn_summaries.contains_key(&cand) {
                    return Some(cand);
                }
                if self.all_entry_full_names.contains(&cand) {
                    return None;
                }
                match prefix.rfind('.') {
                    Some(dot) => prefix = &prefix[..dot],
                    None => break,
                }
            }
            // Inside an imported module, do not bind unqualified calls to an unrelated
            // root-program or cross-package function with the same bare name.
            if self.current_program_idx.get() < self.checked.imported_programs.len() {
                return None;
            }
        }
        if self.known_summary_fns.contains(name) || self.fn_summaries.contains_key(name) {
            return Some(name.to_string());
        }
        None
    }

    pub(super) fn resolve_unqualified_any_fn(&self, name: &str) -> String {
        let cur_mod = self.current_mod_prefix.borrow().clone();
        if let Some(ref mp) = cur_mod {
            let mut prefix: &str = mp.as_str();
            loop {
                let cand = format!("{prefix}::{name}");
                if self.all_entry_full_names.contains(&cand) {
                    return cand;
                }
                match prefix.rfind('.') {
                    Some(dot) => prefix = &prefix[..dot],
                    None => break,
                }
            }
        }
        name.to_string()
    }

    pub(super) fn lookup_unqualified_const<'b>(
        &'b self,
        name: &str,
    ) -> Option<(Option<String>, String, &'b (TypeExpr, Expr))> {
        let cur_mod = self.current_mod_prefix.borrow().clone();
        if let Some(ref mp) = cur_mod {
            let mut prefix: &str = mp.as_str();
            loop {
                if let Some(c) = self.module_consts.get(&(prefix.to_string(), name.to_string())) {
                    return Some((Some(prefix.to_string()), format!("{prefix}.{name}"), c));
                }
                match prefix.rfind('.') {
                    Some(dot) => prefix = &prefix[..dot],
                    None => break,
                }
            }
            if self.current_program_idx.get() < self.checked.imported_programs.len() {
                return None;
            }
        }
        self.consts
            .get(name)
            .map(|c| (None, name.to_string(), c))
    }

    fn enter_entry_scope(&self, entry: &FnEntry<'a>) -> (Option<String>, usize) {
        let prev_mod = self
            .current_mod_prefix
            .replace(entry.mod_prefix.clone());
        let prev_idx = self.current_program_idx.replace(entry.program_idx);
        (prev_mod, prev_idx)
    }

    fn leave_entry_scope(&self, prev: (Option<String>, usize)) {
        self.current_mod_prefix.replace(prev.0);
        self.current_program_idx.set(prev.1);
    }

    fn collect_fn_entries<'b>(
        items: &'b [Item],
        mod_prefix: Option<&str>,
        program_idx: usize,
        out: &mut Vec<FnEntry<'b>>,
    ) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => {
                    let nested = match mod_prefix {
                        Some(p) => format!("{p}.{}", m.name),
                        None => m.name.clone(),
                    };
                    Self::collect_fn_entries(&m.items, Some(&nested), program_idx, out);
                }
                ItemKind::Fn(f) => {
                    let full_name = match mod_prefix {
                        Some(p) => format!("{p}::{}", f.name),
                        None => f.name.clone(),
                    };
                    let bare_name = mod_prefix.map(|_| f.name.clone());
                    out.push(FnEntry {
                        decl: f,
                        full_name,
                        bare_name,
                        mod_prefix: mod_prefix.map(str::to_string),
                        program_idx,
                        owner_ty: None,
                        impl_generics: &[],
                        is_extern_spec: false,
                    });
                }
                ItemKind::Impl(im) => {
                    let target = format_type_owner(&im.target_ty);
                    for m in &im.methods {
                        out.push(FnEntry {
                            decl: m,
                            full_name: format!("{target}.{}", m.name),
                            bare_name: None,
                            mod_prefix: mod_prefix.map(str::to_string),
                            program_idx,
                            owner_ty: Some(&im.target_ty),
                            impl_generics: &im.generics,
                            is_extern_spec: false,
                        });
                    }
                }
                ItemKind::Extend(ex) => {
                    let target = format_type_owner(&ex.target_ty);
                    for m in &ex.methods {
                        out.push(FnEntry {
                            decl: m,
                            full_name: format!("{target}.{}", m.name),
                            bare_name: None,
                            mod_prefix: mod_prefix.map(str::to_string),
                            program_idx,
                            owner_ty: Some(&ex.target_ty),
                            impl_generics: &[],
                            is_extern_spec: false,
                        });
                    }
                }
                ItemKind::ExternSpec(es) => {
                    for m in &es.methods {
                        out.push(FnEntry {
                            decl: m,
                            full_name: format!("{}::{}", es.lib_name, m.name),
                            bare_name: None,
                            mod_prefix: mod_prefix.map(str::to_string),
                            program_idx,
                            owner_ty: None,
                            impl_generics: &[],
                            is_extern_spec: true,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    pub fn lower_module(&mut self, module: &str) -> Result<VirModule, Vec<Diagnostic>> {
        self.lower_module_with_opts(module, false)
    }

    pub fn lower_module_with_opts(
        &mut self,
        module: &str,
        all_modules: bool,
    ) -> Result<VirModule, Vec<Diagnostic>> {
        let mut all_entries: Vec<FnEntry<'a>> = Vec::new();
        let mut entry_is_stdlib: Vec<bool> = Vec::new();
        let mut fn_source_files: HashMap<String, std::path::PathBuf> = HashMap::new();
        for (idx, p) in self.checked.imported_programs.iter().enumerate() {
            let is_std = self
                .checked
                .imported_is_stdlib
                .get(idx)
                .copied()
                .unwrap_or(false);
            let imp_path = self
                .checked
                .imported_paths
                .get(idx)
                .and_then(|o| o.clone());
            let before = all_entries.len();
            Self::collect_fn_entries(&p.items, p.module.as_deref(), idx, &mut all_entries);
            entry_is_stdlib.resize(all_entries.len(), is_std);
            if let Some(ref path) = imp_path {
                for entry in &all_entries[before..] {
                    fn_source_files.insert(entry.full_name.clone(), path.clone());
                }
            }
        }
        let local_start = all_entries.len();
        let root_prog_idx = self.checked.imported_programs.len();
        Self::collect_fn_entries(&self.checked.program.items, None, root_prog_idx, &mut all_entries);
        entry_is_stdlib.resize(all_entries.len(), false);
        for entry in &all_entries {
            self.all_entry_full_names.insert(entry.full_name.clone());
        }

        // Pass 0: compute the transitive fixed-point closure of methods that mutate `self`
        // (either directly via `@field = ...` / `!` methods, or transitively by calling
        // another mutating method on `self` or a field of `self`, even without `!` suffix).
        for entry in &all_entries {
            let f = entry.decl;
            if entry.owner_ty.is_some()
                && (f.name.ends_with('!') || body_mutates_field_ref(f.body.as_ref()))
            {
                self.mutating_self_fns.insert(entry.full_name.clone());
                self.mutating_self_fns.insert(f.name.clone());
            }
        }
        loop {
            let mut changed = false;
            for entry in &all_entries {
                if entry.owner_ty.is_none() || self.mutating_self_fns.contains(&entry.full_name) {
                    continue;
                }
                if let Some(body) = entry.decl.body.as_ref() {
                    if body_calls_mutating_self_fn(body, &self.mutating_self_fns) {
                        self.mutating_self_fns.insert(entry.full_name.clone());
                        self.mutating_self_fns.insert(entry.decl.name.clone());
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }

        // Pass 1a: pre-register every summary-eligible function's qualified name, parameter
        // metadata, and mutability before lowering any contract/body so forward references
        // within a module (and across imported modules) resolve to canonical qualified names.
        let mut bare_seen_pre: HashSet<String> = HashSet::new();
        let mut bare_collided_pre: HashSet<String> = HashSet::new();
        for entry in &all_entries[local_start..] {
            if entry.bare_name.is_none() {
                bare_seen_pre.insert(entry.full_name.clone());
            }
        }
        let mut entry_flags: Vec<(bool, bool, bool)> = Vec::with_capacity(all_entries.len());
        for entry in &all_entries {
            let f = entry.decl;
            let is_spec = f.modifiers.is_spec;
            let is_verifiable = (f.modifiers.is_verified || f.modifiers.is_total)
                && f.modifiers.trusted_reason.is_none();
            let is_dmh = fn_source_files
                .get(&entry.full_name)
                .is_some_and(|p| p.extension().and_then(|e| e.to_str()) == Some("dmh"));
            if (is_verifiable || is_spec) && (f.body.is_some() || is_dmh) {
                self.verified_fns.insert(entry.full_name.clone());
            }
            let is_trusted_contracted = (f.modifiers.trusted_reason.is_some() || entry.is_extern_spec)
                && (!f.contracts.is_empty() || self.has_refined_params(f));
            let has_requires = f
                .contracts
                .iter()
                .any(|c| matches!(c.kind, ContractKind::Requires))
                || self.has_refined_params(f);
            let want_summary = is_verifiable || is_spec || is_trusted_contracted || has_requires;
            entry_flags.push((
                want_summary,
                is_verifiable || is_spec,
                is_verifiable || is_spec || is_trusted_contracted,
            ));
            if want_summary {
                let mut param_info = Vec::new();
                let mut has_mut = false;
                if entry.owner_ty.is_some() {
                    let self_mut = f.name.ends_with('!')
                        || body_mutates_field_ref(f.body.as_ref())
                        || self.mutating_self_fns.contains(&entry.full_name);
                    let mode = if self_mut {
                        has_mut = true;
                        ParamMode::Mut
                    } else {
                        ParamMode::Borrow
                    };
                    param_info.push(("self".to_string(), mode, None));
                }
                for p in &f.params {
                    if let Param::Regular {
                        mode,
                        name,
                        default,
                        ..
                    } = p
                    {
                        if *mode == ParamMode::Mut {
                            has_mut = true;
                        }
                        param_info.push((name.clone(), *mode, default.clone()));
                    }
                }
                self.known_summary_fns.insert(entry.full_name.clone());
                self.fn_has_mut_params.insert(entry.full_name.clone(), has_mut);
                self.fn_param_info
                    .insert(entry.full_name.clone(), param_info.clone());
                if let Some(bare) = &entry.bare_name {
                    if bare_seen_pre.contains(bare) {
                        bare_collided_pre.insert(bare.clone());
                        if !all_entries[local_start..]
                            .iter()
                            .any(|e| e.bare_name.is_none() && e.full_name == *bare)
                        {
                            self.known_summary_fns.remove(bare);
                            self.fn_has_mut_params.remove(bare);
                            self.fn_param_info.remove(bare);
                        }
                    } else if !bare_collided_pre.contains(bare) {
                        bare_seen_pre.insert(bare.clone());
                        self.known_summary_fns.insert(bare.clone());
                        self.fn_has_mut_params.insert(bare.clone(), has_mut);
                        self.fn_param_info.insert(bare.clone(), param_info);
                    }
                }
            }
        }

        // Pass 1b: build summaries for all verified/total/spec functions (and contracted/trusted fns for call-site requires)
        let mut bare_seen: HashSet<String> = HashSet::new();
        let mut bare_collided: HashSet<String> = HashSet::new();
        for entry in &all_entries[local_start..] {
            if entry.bare_name.is_none() {
                bare_seen.insert(entry.full_name.clone());
            }
        }
        for (entry, &(want_summary, include_pure_body, include_ensures)) in
            all_entries.iter().zip(entry_flags.iter())
        {
            if want_summary {
                let prev_scope = self.enter_entry_scope(entry);
                let (summary, param_info, decreases) =
                    self.build_fn_summary(entry, include_pure_body, include_ensures);
                self.leave_entry_scope(prev_scope);
                self.fn_summaries
                    .insert(entry.full_name.clone(), summary.clone());
                self.fn_param_info
                    .insert(entry.full_name.clone(), param_info.clone());
                if !decreases.is_empty() {
                    self.fn_decreases
                        .insert(entry.full_name.clone(), decreases.clone());
                }
                // Register unambiguous bare alias for imported/nested free functions so unqualified
                // calls still resolve, while removing bare aliases on cross-module collisions!
                if let Some(bare) = &entry.bare_name {
                    if bare_seen.contains(bare) {
                        bare_collided.insert(bare.clone());
                        if !all_entries[local_start..]
                            .iter()
                            .any(|e| e.bare_name.is_none() && e.full_name == *bare)
                        {
                            self.fn_summaries.remove(bare);
                            self.fn_param_info.remove(bare);
                            self.fn_decreases.remove(bare);
                        }
                    } else if !bare_collided.contains(bare) {
                        bare_seen.insert(bare.clone());
                        self.fn_summaries.insert(bare.clone(), summary);
                        self.fn_param_info.insert(bare.clone(), param_info);
                        if !decreases.is_empty() {
                            self.fn_decreases.insert(bare.clone(), decreases);
                        }
                    }
                }
            }
        }

        // Pass 2: collect all proof obligations for local verified/total/spec functions with bodies
        // (or across all loaded non-stdlib project modules when `all_modules` is true).
        let mut obligations = Vec::new();
        let mut spec_profiles = Vec::new();
        let mut call_graph: HashMap<String, Vec<(String, Span)>> = HashMap::new();
        let mut checked_in_graph: HashSet<String> = HashSet::new();
        let mut diagnostics = Vec::new();

        for (entry_idx, entry) in all_entries.iter().enumerate() {
            if !all_modules && entry_idx < local_start {
                continue;
            }
            if all_modules && entry_idx < local_start && entry_is_stdlib[entry_idx] {
                continue;
            }
            let f = entry.decl;
            let is_checked_fn =
                (f.modifiers.is_verified || f.modifiers.is_total || f.modifiers.is_spec)
                    && f.modifiers.trusted_reason.is_none();
            if is_checked_fn && f.body.is_some() {
                let prev_scope = self.enter_entry_scope(entry);
                let prev_spec = self.in_spec_fn.replace(f.modifiers.is_spec);
                let callees_res =
                    self.collect_fn_obligations(entry, &mut obligations, &mut spec_profiles);
                self.in_spec_fn.set(prev_spec);
                let mut callees = match callees_res {
                    Ok(c) => c,
                    Err(mut errs) => {
                        self.leave_entry_scope(prev_scope);
                        if let Some(src_path) = fn_source_files.get(&entry.full_name) {
                            for d in &mut errs {
                                if d.file.is_none() {
                                    d.file = Some(src_path.clone());
                                }
                            }
                        }
                        return Err(errs);
                    }
                };
                // Also record calls to unverified local helpers so mutual recursion
                // `verified f -> unverified g -> verified f` is caught even with `ensures true`!
                if let Some(body) = &f.body {
                    let mut all_body_callees = Vec::new();
                    self.collect_all_callees_in_body(body, entry.owner_ty, &mut all_body_callees);
                    for (c, sp) in all_body_callees {
                        if !callees.iter().any(|(existing, _)| existing == &c) {
                            callees.push((c, sp));
                        }
                    }
                }
                self.leave_entry_scope(prev_scope);
                checked_in_graph.insert(entry.full_name.clone());
                call_graph.insert(entry.full_name.clone(), callees);
            } else if let Some(body) = &f.body {
                // Record call edges through unverified local helpers so mutual recursion
                // `verified f -> unverified g -> verified f` is caught!
                let prev_scope = self.enter_entry_scope(entry);
                let mut helper_callees = Vec::new();
                self.collect_all_callees_in_body(body, entry.owner_ty, &mut helper_callees);
                self.leave_entry_scope(prev_scope);
                call_graph.insert(entry.full_name.clone(), helper_callees);
            }
        }

        // Check for unguarded recursion / mutual recursion cycles among verified/total/spec functions
        for (fn_name, callees) in &call_graph {
            if !checked_in_graph.contains(fn_name) {
                continue;
            }
            let has_decreases = self
                .fn_decreases
                .get(fn_name)
                .map(|d| !d.is_empty())
                .unwrap_or(false);
            for (callee, span) in callees {
                if callee == fn_name {
                    if !has_decreases {
                        let mut diag = Diagnostic::new(
                            format!(
                                "recursive verified/total/spec function `{fn_name}` requires a `decreases` termination measure"
                            ),
                            *span,
                        )
                        .with_code("V0011")
                        .with_label(format!(
                            "recursive call to `{fn_name}` without a `decreases` clause"
                        ))
                        .with_help(format!(
                            "add `decreases <expr>` to `{fn_name}` (e.g. `decreases n`) where `<expr>` stays >= 0 and strictly decreases on each recursive call"
                        ));
                        if let Some(src_path) = fn_source_files.get(fn_name) {
                            diag.file = Some(src_path.clone());
                        }
                        diagnostics.push(diag);
                    }
                } else if can_reach(&call_graph, callee, fn_name, &mut HashSet::new()) {
                    let mut diag = Diagnostic::new(
                        format!(
                            "mutually recursive verified/total/spec cycle between `{fn_name}` and `{callee}` lacks a termination proof"
                        ),
                        *span,
                    )
                    .with_code("V0012")
                    .with_label(format!(
                        "mutual recursion cycle `{fn_name}` -> `{callee}` -> `{fn_name}`"
                    ))
                    .with_help(
                        "refactor the mutual recursion into a single self-recursive function with a `decreases` measure, or into a `while` loop with `invariant` and `decreases`",
                    );
                    if let Some(src_path) = fn_source_files.get(fn_name) {
                        diag.file = Some(src_path.clone());
                    }
                    diagnostics.push(diag);
                }
            }
        }

        if !diagnostics.is_empty() {
            return Err(diagnostics);
        }

        Ok(VirModule {
            name: module.to_string(),
            functions: self.fn_summaries.clone(),
            obligations,
            spec_profiles,
            fn_source_files,
        })
    }

}
