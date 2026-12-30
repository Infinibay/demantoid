mod alloc_hints;
mod ast_helpers;
mod classify;
mod facts;
mod stack_promo;
mod tail_rec;
mod types;
mod walker;

use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::{CheckedProgram, Ty};

use crate::config::{OptConfig, OptLevel, OptStats};

pub(crate) use classify::type_expr_name;
pub use facts::{
    collect_const_i128s, collect_type_refinements, eval_const_i128, extract_bounds_from_expr,
    extract_fn_param_bounds, is_safe_assume_expr, rewrite_self_to_ident, split_conjunctions,
    subst_ident_in_expr,
};
pub use types::{
    AssumeBaseTy, CalleeEnsuresFact, ContainerAllocHint, FnOptInfo, InlineHint, IntRangeBound,
    ParallelLoopInfo, ProgramAnalysis, Purity, ReductionOp,
};

use classify::{resolve_simple_ty, type_expr_mentions_trait};
use facts::{extract_callee_ensures_fact, resolve_ty_with_aliases};
use alloc_hints::compute_container_alloc_hints;
use stack_promo::compute_stack_promoted_arrays;
use tail_rec::check_strict_tail_recursion;
use types::{
    AliasEntity, CaptureEntity, CollectedFn, LocalFnAnalysis, SharedIndex,
};
use walker::FnWalker;

pub fn analyze_program(
    checked: &CheckedProgram,
    cfg: &OptConfig,
    stats: &mut OptStats,
) -> ProgramAnalysis {
    let mut all_fns: Vec<CollectedFn<'_>> = Vec::new();
    let mut const_names: HashSet<String> = HashSet::new();
    let mut static_names: HashSet<String> = HashSet::new();
    let mut const_vals_opt: HashMap<String, Option<i128>> = HashMap::new();
    let mut type_refinements: HashMap<String, (TypeExpr, Expr)> = HashMap::new();
    let mut spec_fns: HashSet<String> = HashSet::new();
    let mut raw_struct_invs: HashMap<String, Vec<Expr>> = HashMap::new();
    let mut extern_specs: Vec<&ExternSpecDecl> = Vec::new();
    let mut extern_libs: HashSet<String> = HashSet::new();
    let mut extern_methods: HashSet<String> = HashSet::new();

    for prog in checked
        .imported_programs
        .iter()
        .chain(std::iter::once(&checked.program))
    {
        let prog_no_alloc = checked.no_alloc
            || prog
                .directives
                .iter()
                .any(|d| matches!(d, Directive::NoAlloc { .. } | Directive::Freestanding { .. }));
        collect_program_items(
            &prog.items,
            prog_no_alloc,
            &mut all_fns,
            &mut const_names,
            &mut static_names,
            &mut const_vals_opt,
            &mut type_refinements,
            &mut spec_fns,
            &mut raw_struct_invs,
            &mut extern_specs,
            &mut extern_libs,
            &mut extern_methods,
        );
    }
    let const_vals: HashMap<String, i128> = const_vals_opt
        .into_iter()
        .filter_map(|(k, v)| v.map(|val| (k, val)))
        .collect();

    // Resolve chained type alias refinements (e.g. `type A = PositiveU64`).
    let alias_keys: Vec<String> = type_refinements.keys().cloned().collect();
    for _ in 0..alias_keys.len().min(8) {
        let mut changed = false;
        let snapshot = type_refinements.clone();
        for (name, (target, _)) in &snapshot {
            let tname = type_expr_name(target);
            if let Some((_, parent_ref)) = snapshot.get(&tname) {
                if let Some((cur_target, cur_ref)) = type_refinements.get_mut(name) {
                    let combined = Expr {
                        kind: ExprKind::Binary {
                            op: BinOp::And,
                            left: Box::new(parent_ref.clone()),
                            right: Box::new(cur_ref.clone()),
                        },
                        span: cur_ref.span,
                    };
                    if let Some((parent_target, _)) = snapshot.get(&tname) {
                        *cur_target = parent_target.clone();
                    }
                    *cur_ref = combined;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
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
    let mut fn_param_modes: HashMap<String, Vec<(ParamMode, String)>> = HashMap::new();
    let mut fn_mut_param_indices: HashMap<String, Vec<(usize, String)>> = HashMap::new();

    for f in &collected {
        if f.decl.modifiers.is_spec {
            spec_fns.insert(f.decl.name.clone());
            spec_fns.insert(f.key.clone());
        }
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
        let mut pmodes = Vec::new();
        let mut muts = Vec::new();
        for p in &f.decl.params {
            if let Param::Regular { mode, name, .. } = p {
                pnames.push(name.clone());
                pmodes.push((*mode, name.clone()));
                if *mode == ParamMode::Mut {
                    muts.push((reg_idx, name.clone()));
                }
                reg_idx += 1;
            }
        }
        fn_param_names.insert(f.key.clone(), pnames);
        fn_param_modes.insert(f.key.clone(), pmodes);
        if !muts.is_empty() {
            fn_mut_param_indices.insert(f.key.clone(), muts);
        }
    }

    let mut struct_fields = HashSet::new();
    let mut struct_field_types: HashMap<String, HashMap<String, AssumeBaseTy>> = HashMap::new();
    let mut droppable_types = HashSet::new();
    for (sname, sinfo) in &checked.structs {
        let mut fm = HashMap::new();
        for (fname, fty, _) in &sinfo.fields {
            struct_fields.insert(fname.clone());
            fm.insert(fname.clone(), AssumeBaseTy::from_ty(fty));
        }
        struct_field_types.insert(sname.clone(), fm);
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

    // Filter struct invariants to safe, non-trapping, non-spec, non-forall clauses.
    let mut struct_invariants: HashMap<String, Vec<Expr>> = HashMap::new();
    for (sname, invs) in raw_struct_invs {
        let mut allowed_types = HashMap::new();
        allowed_types.insert("self".to_string(), AssumeBaseTy::Struct(sname.clone()));
        let mut safe_invs = Vec::new();
        for inv in &invs {
            for part in split_conjunctions(inv) {
                if is_safe_assume_expr(
                    part,
                    &allowed_types,
                    &struct_field_types,
                    &const_names,
                    &spec_fns,
                ) {
                    safe_invs.push(part.clone());
                }
            }
        }
        if !safe_invs.is_empty() {
            struct_invariants.insert(sname, safe_invs);
        }
    }

    // Extract safe `extern_spec` postconditions and return bounds.
    let mut extern_ensures: HashMap<(String, String), CalleeEnsuresFact> = HashMap::new();
    for es in extern_specs {
        for m in &es.methods {
            if let Some(fact) = extract_callee_ensures_fact(
                m,
                true,
                checked,
                &type_refinements,
                &struct_field_types,
                &const_names,
                &const_vals,
                &spec_fns,
            ) {
                extern_ensures.insert((es.lib_name.clone(), m.name.clone()), fact);
            }
        }
    }

    let index = SharedIndex {
        checked,
        known_fns,
        known_free_fns,
        methods_by_name,
        struct_fields,
        struct_field_types,
        const_names,
        static_names,
        const_vals,
        type_refinements,
        spec_fns,
        extern_libs,
        extern_methods,
        droppable_types,
        fn_param_names,
        fn_param_modes,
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
    let mut static_called_methods: HashSet<String> = HashSet::new();
    for l in &locals {
        purity_map.insert(l.key.clone(), l.local_purity);
        call_graph.insert(l.key.clone(), &l.callees);
        static_called_methods.extend(l.static_method_calls.iter().cloned());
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
        // H10: Never trust `total` on `trusted` functions (verifier skips their bodies).
        let base_wr = if l.is_total && !l.has_trusted {
            true
        } else {
            matches!(p, Purity::Pure | Purity::ReadOnly)
                && !recursive_fns.contains(&l.key)
                && !l.has_unbounded_loop
                && !l.has_trusted
                && !l.has_trapping_or_contracts
        };
        will_return_map.insert(l.key.clone(), base_wr);
    }

    loop {
        let mut changed = false;
        for l in &locals {
            if (l.is_total && !l.has_trusted) || !will_return_map[&l.key] {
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

    // Compute `nofree` and `nosync` via call-graph fixed-point iteration.
    let mut nofree_map: HashMap<String, bool> = HashMap::with_capacity(locals.len());
    let mut nosync_map: HashMap<String, bool> = HashMap::with_capacity(locals.len());
    for l in &locals {
        // C2: Never override `local_nofree == false` back to `true` (e.g. `Take` droppable params
        // or `impl Drop` values may call `free()` even in otherwise ReadOnly functions!).
        let base_nofree = l.local_nofree;
        let base_nosync = l.local_nosync
            && l.parallel_loops.is_empty()
            && !l.has_trusted;
        nofree_map.insert(l.key.clone(), base_nofree);
        nosync_map.insert(l.key.clone(), base_nosync);
    }
    loop {
        let mut changed = false;
        for l in &locals {
            if nofree_map[&l.key] {
                for callee in &l.callees {
                    if !nofree_map.get(callee).copied().unwrap_or(false) {
                        nofree_map.insert(l.key.clone(), false);
                        changed = true;
                        break;
                    }
                }
            }
            if nosync_map[&l.key] {
                for callee in &l.callees {
                    if !nosync_map.get(callee).copied().unwrap_or(false) {
                        nosync_map.insert(l.key.clone(), false);
                        changed = true;
                        break;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    // Aggregate call-site aliasing violations across the whole program (both `mut` params
    // and `%self`), and propagate aliasing transitively through forwarding calls.
    let mut aliased_entities: HashSet<AliasEntity> = HashSet::new();
    let mut alias_edges: Vec<(AliasEntity, AliasEntity)> = Vec::new();
    for l in &locals {
        for ent in &l.aliased_entities {
            aliased_entities.insert(ent.clone());
        }
        alias_edges.extend(l.alias_edges.iter().cloned());
    }
    loop {
        let mut changed = false;
        for (src, dst) in &alias_edges {
            if aliased_entities.contains(src) && aliased_entities.insert(dst.clone()) {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // Interprocedural fixed-point for `non_capturing_params` & `self_non_capturing`:
    // a param or `%self` passed to a known Demantoid callee stays non-capturing iff
    // the callee's corresponding param or `%self` is also non-capturing.
    let mut non_cap_map: HashMap<String, HashSet<CaptureEntity>> =
        HashMap::with_capacity(locals.len());
    for l in &locals {
        let mut set = HashSet::new();
        for p in &l.all_param_names {
            if !l.captured_params.contains(p) {
                set.insert(CaptureEntity::Param(p.clone()));
            }
        }
        if l.owner.is_some() && !l.self_captured {
            set.insert(CaptureEntity::SelfPtr);
        }
        non_cap_map.insert(l.key.clone(), set);
    }
    loop {
        let mut changed = false;
        for l in &locals {
            for (caller_ent, callee_key, callee_ent) in &l.capture_deps {
                let callee_nc = non_cap_map
                    .get(callee_key)
                    .is_some_and(|s| s.contains(callee_ent));
                if !callee_nc {
                    if let Some(caller_set) = non_cap_map.get_mut(&l.key) {
                        if caller_set.remove(caller_ent) {
                            changed = true;
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    // Interprocedural fixed-point for `readonly_params`: a borrowed parameter passed
    // to a known Demantoid function's `ParamMode::Borrow` parameter stays `readonly`
    // iff the callee's corresponding parameter is also `readonly`.
    let mut readonly_map: HashMap<String, HashSet<String>> = locals
        .iter()
        .map(|l| (l.key.clone(), l.readonly_params.clone()))
        .collect();
    loop {
        let mut changed = false;
        for l in &locals {
            for (caller_p, callee_key, callee_p) in &l.borrow_readonly_deps {
                let callee_is_ro = readonly_map
                    .get(callee_key)
                    .is_some_and(|s| s.contains(callee_p));
                if !callee_is_ro {
                    if let Some(caller_ro) = readonly_map.get_mut(&l.key) {
                        if caller_ro.remove(caller_p) {
                            changed = true;
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    // Extract constant integer bounds on struct fields from refined field types and struct invariants.
    let mut struct_field_bounds: HashMap<(String, String), IntRangeBound> = HashMap::new();
    for prog in checked
        .imported_programs
        .iter()
        .chain(std::iter::once(&checked.program))
    {
        collect_struct_field_bounds(
            &prog.items,
            &checked.type_aliases,
            &index.type_refinements,
            &index.const_vals,
            &mut struct_field_bounds,
        );
    }

    // Finalize ProgramAnalysis & stats.
    let mut analysis = ProgramAnalysis {
        struct_invariants,
        struct_field_types: index.struct_field_types.clone(),
        struct_field_bounds,
        type_refinements: index
            .type_refinements
            .iter()
            .map(|(k, (_, e))| (k.clone(), e.clone()))
            .collect(),
        extern_ensures,
        spec_fns: index.spec_fns.clone(),
        ..Default::default()
    };
    let allow_internalize = cfg.level != OptLevel::O0;

    for l in locals {
        let purity = purity_map[&l.key];
        let will_return = will_return_map[&l.key];
        let is_nofree = nofree_map[&l.key];
        let is_nosync = nosync_map[&l.key];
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
            if !aliased_entities.contains(&AliasEntity::MutParam(l.key.clone(), *p_idx)) {
                noalias_mut_params.insert(p_name.clone());
            }
        }

        let self_nonnull = l.owner.is_some()
            && l.uses_self
            && !static_called_methods.contains(&l.key)
            && !matches!(
                l.fn_name.as_str(),
                "new" | "with_capacity" | "default" | "empty" | "from" | "filled" | "wrap"
            );

        let self_is_aliased = aliased_entities.contains(&AliasEntity::SelfPtr(l.key.clone()));
        let self_noalias = self_nonnull
            && !l.has_trusted
            && !l.has_addr_of_or_raw_ptr
            && !l.has_uses_param
            && (!self_is_aliased
                || (matches!(purity, Purity::Pure | Purity::ReadOnly)
                    && is_nofree
                    && is_nosync));

        let fn_non_cap_set = non_cap_map.get(&l.key);
        let self_non_capturing = self_nonnull
            && fn_non_cap_set.is_some_and(|s| s.contains(&CaptureEntity::SelfPtr));
        let non_capturing_params: HashSet<String> = fn_non_cap_set
            .map(|s| {
                s.iter()
                    .filter_map(|e| match e {
                        CaptureEntity::Param(p) => Some(p.clone()),
                        CaptureEntity::SelfPtr => None,
                    })
                    .collect()
            })
            .unwrap_or_default();

        // Update stats.
        match purity {
            Purity::Pure => stats.pure_fns_detected += 1,
            Purity::ReadOnly => stats.readonly_fns_detected += 1,
            Purity::Impure => {}
        }
        if will_return {
            stats.willreturn_fns_detected += 1;
        }
        if is_nofree {
            stats.nofree_fns_detected += 1;
        }
        if is_nosync {
            stats.nosync_fns_detected += 1;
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
            if callees_ok {
                if analysis.vectorizable_loops.insert(cand.span) {
                    stats.vector_loops_annotated += 1;
                }
                if cand.is_verified_bounded
                    && analysis.verified_bounded_while_loops.insert(cand.span)
                {
                    stats.verified_while_loops += 1;
                }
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
        for sp in l.non_wrapping_inc_spans {
            analysis.non_wrapping_inc_spans.insert(sp);
        }
        if let Some(ce) = l.callee_ensures {
            analysis.callee_ensures.insert(l.key.clone(), ce);
        }

        let copy_mono_opt = if let Some((mut cp, mut cnf, mut cns, ctrap, cm_cap_params, cm_self_cap)) =
            l.copy_mono_local
        {
            for callee in &l.callees {
                cp = cp.meet(purity_map.get(callee).copied().unwrap_or(Purity::Impure));
                if !nofree_map.get(callee).copied().unwrap_or(false) {
                    cnf = false;
                }
                if !nosync_map.get(callee).copied().unwrap_or(false) {
                    cns = false;
                }
            }
            let cwr = if l.is_total && !l.has_trusted {
                true
            } else {
                matches!(cp, Purity::Pure | Purity::ReadOnly)
                    && !is_rec
                    && !l.has_unbounded_loop
                    && !l.has_trusted
                    && !ctrap
                    && l.callees
                        .iter()
                        .all(|c| will_return_map.get(c).copied().unwrap_or(false))
            };
            let cinline = if l.is_main || cfg.level == OptLevel::O0 {
                InlineHint::Normal
            } else if cfg.level.is_minsize() {
                if matches!(cp, Purity::Pure | Purity::ReadOnly)
                    && !is_rec
                    && l.stmt_count <= 2
                    && !l.has_loops
                    && !l.has_trusted
                {
                    InlineHint::AlwaysInline
                } else {
                    InlineHint::Normal
                }
            } else if matches!(cp, Purity::Pure | Purity::ReadOnly)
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
            // Compute non-capturing params for Copy monomorphization:
            // start from locally non-captured params (where `Take` T has no `drop!`)
            // and filter out any whose interprocedural capture dependency is captured.
            let mut cm_non_cap: HashSet<CaptureEntity> = HashSet::new();
            for p in &l.all_param_names {
                if !cm_cap_params.contains(p) {
                    cm_non_cap.insert(CaptureEntity::Param(p.clone()));
                }
            }
            if l.owner.is_some() && !cm_self_cap {
                cm_non_cap.insert(CaptureEntity::SelfPtr);
            }
            for (caller_ent, callee_key, callee_ent) in &l.capture_deps {
                let callee_nc = if callee_key == &l.key {
                    cm_non_cap.contains(callee_ent)
                } else {
                    non_cap_map
                        .get(callee_key)
                        .is_some_and(|s| s.contains(callee_ent))
                };
                if !callee_nc {
                    cm_non_cap.remove(caller_ent);
                }
            }
            let cm_self_nc = self_nonnull && cm_non_cap.contains(&CaptureEntity::SelfPtr);
            let cm_nc_params: HashSet<String> = cm_non_cap
                .into_iter()
                .filter_map(|e| match e {
                    CaptureEntity::Param(p) => Some(p),
                    CaptureEntity::SelfPtr => None,
                })
                .collect();
            let cm_self_noalias = self_nonnull
                && !l.has_trusted
                && !l.has_addr_of_or_raw_ptr
                && !l.has_uses_param
                && (!self_is_aliased
                    || (matches!(cp, Purity::Pure | Purity::ReadOnly) && cnf && cns));
            Some(FnOptInfo {
                purity: cp,
                will_return: cwr,
                is_verified: false,
                is_no_alloc: l.is_no_alloc,
                is_nofree: cnf,
                is_nosync: cns,
                self_nonnull,
                self_noalias: cm_self_noalias,
                self_non_capturing: cm_self_nc,
                inline_hint: cinline,
                tail_recursive: l.tail_recursive,
                readonly_params: readonly_map.get(&l.key).cloned().unwrap_or_default(),
                noalias_mut_params: noalias_mut_params.clone(),
                non_capturing_params: cm_nc_params,
                mutated_params: l.mutated_params.clone(),
                param_bounds: HashMap::new(),
                ret_bound: None,
                param_refinements: Vec::new(),
                can_internalize: allow_internalize && !l.is_main,
                stack_promoted_arrays: HashMap::new(),
                container_alloc_hints: HashMap::new(),
            })
        } else {
            None
        };
        if let Some(cm) = copy_mono_opt {
            analysis.copy_mono_fn_info.insert(l.key.clone(), cm);
        }

        let fn_readonly_params = readonly_map.remove(&l.key).unwrap_or_default();
        analysis.fn_info.insert(
            l.key,
            FnOptInfo {
                purity,
                will_return,
                is_verified: l.is_verified,
                is_no_alloc: l.is_no_alloc,
                is_nofree,
                is_nosync,
                self_nonnull,
                self_noalias,
                self_non_capturing,
                inline_hint,
                tail_recursive: l.tail_recursive,
                readonly_params: fn_readonly_params,
                noalias_mut_params,
                non_capturing_params,
                mutated_params: l.mutated_params,
                param_bounds: l.param_bounds,
                ret_bound: l.ret_bound,
                param_refinements: l.param_refinements,
                can_internalize: allow_internalize && !l.is_main,
                stack_promoted_arrays: HashMap::new(),
                container_alloc_hints: HashMap::new(),
            },
        );
    }

    if cfg.level != OptLevel::O0 {
        compute_stack_promoted_arrays(&collected, &index, &recursive_fns, &mut analysis);
        compute_container_alloc_hints(&collected, &index, &mut analysis);
    }

    analysis
}

fn rewrite_struct_field_to_var(expr: &Expr, field_name: &str, var_name: &str) -> Expr {
    let kind = match &expr.kind {
        ExprKind::FieldRef(f) if f == field_name => ExprKind::Ident(var_name.to_string()),
        ExprKind::FieldAccess { base, field, .. }
            if field == field_name && matches!(&base.kind, ExprKind::Ident(b) if b == "self") =>
        {
            ExprKind::Ident(var_name.to_string())
        }
        ExprKind::Unary { op, expr: inner } => ExprKind::Unary {
            op: *op,
            expr: Box::new(rewrite_struct_field_to_var(inner, field_name, var_name)),
        },
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op: *op,
            left: Box::new(rewrite_struct_field_to_var(left, field_name, var_name)),
            right: Box::new(rewrite_struct_field_to_var(right, field_name, var_name)),
        },
        _ => expr.kind.clone(),
    };
    Expr {
        kind,
        span: expr.span,
    }
}

fn collect_struct_field_bounds(
    items: &[Item],
    checked_aliases: &HashMap<String, Ty>,
    type_refinements: &HashMap<String, (TypeExpr, Expr)>,
    const_vals: &HashMap<String, i128>,
    out: &mut HashMap<(String, String), IntRangeBound>,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => collect_struct_field_bounds(
                &m.items,
                checked_aliases,
                type_refinements,
                const_vals,
                out,
            ),
            ItemKind::Struct(s) if s.generics.is_empty() => {
                for field in &s.fields {
                    let rty = resolve_ty_with_aliases(&field.ty, checked_aliases);
                    let Some(mut bound) = IntRangeBound::from_ty(&rty) else {
                        continue;
                    };
                    let alias_name = type_expr_name(&field.ty);
                    if let Some((_, ref_expr)) = type_refinements.get(&alias_name) {
                        extract_bounds_from_expr(ref_expr, "self", const_vals, &mut bound);
                    }
                    for inv in &s.invariants {
                        let rewritten =
                            rewrite_struct_field_to_var(inv, &field.name, "__dm_field");
                        extract_bounds_from_expr(&rewritten, "__dm_field", const_vals, &mut bound);
                    }
                    if bound.is_tighter_than_full() {
                        out.insert((s.name.clone(), field.name.clone()), bound);
                    }
                }
            }
            _ => {}
        }
    }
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

#[allow(clippy::too_many_arguments)]
fn collect_program_items<'a>(
    items: &'a [Item],
    no_alloc: bool,
    out: &mut Vec<CollectedFn<'a>>,
    const_names: &mut HashSet<String>,
    static_names: &mut HashSet<String>,
    const_vals: &mut HashMap<String, Option<i128>>,
    type_refinements: &mut HashMap<String, (TypeExpr, Expr)>,
    spec_fns: &mut HashSet<String>,
    struct_invs: &mut HashMap<String, Vec<Expr>>,
    extern_specs: &mut Vec<&'a ExternSpecDecl>,
    extern_libs: &mut HashSet<String>,
    extern_methods: &mut HashSet<String>,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                let mod_no_alloc = no_alloc
                    || m.directives
                        .iter()
                        .any(|d| matches!(d, Directive::NoAlloc { .. } | Directive::Freestanding { .. }));
                collect_program_items(
                    &m.items,
                    mod_no_alloc,
                    out,
                    const_names,
                    static_names,
                    const_vals,
                    type_refinements,
                    spec_fns,
                    struct_invs,
                    extern_specs,
                    extern_libs,
                    extern_methods,
                );
            }
            ItemKind::Const(c) => {
                const_names.insert(c.name.clone());
                let flat: HashMap<String, i128> = const_vals
                    .iter()
                    .filter_map(|(k, v)| v.map(|val| (k.clone(), val)))
                    .collect();
                let val = eval_const_i128(&c.value, &flat);
                // C3/C4: Tombstone collisions or non-integer consts so another module's
                // same-named integer const can never leak into this symbol!
                const_vals
                    .entry(c.name.clone())
                    .and_modify(|slot| {
                        if *slot != val {
                            *slot = None;
                        }
                    })
                    .or_insert(val);
            }
            ItemKind::Static(s) => {
                static_names.insert(s.name.clone());
            }
            ItemKind::TypeAlias(ta) => {
                if let Some(ref pred) = ta.refinement {
                    type_refinements.insert(ta.name.clone(), (ta.target.clone(), pred.clone()));
                }
            }
            ItemKind::Struct(st) => {
                if st.generics.is_empty() && !st.invariants.is_empty() {
                    struct_invs.insert(st.name.clone(), st.invariants.clone());
                }
            }
            ItemKind::Fn(f) => {
                if f.modifiers.is_spec {
                    spec_fns.insert(f.name.clone());
                }
                let is_generic = !f.generics.is_empty();
                out.push(CollectedFn {
                    key: f.name.clone(),
                    owner: None,
                    no_alloc,
                    is_generic,
                    decl: f,
                });
            }
            ItemKind::Impl(im) => {
                let owner = type_expr_name(&im.target_ty);
                let impl_generic = !im.generics.is_empty();
                for m in &im.methods {
                    let key = format!("{owner}::{}", m.name);
                    if m.modifiers.is_spec {
                        spec_fns.insert(m.name.clone());
                        spec_fns.insert(key.clone());
                    }
                    let is_generic = impl_generic || !m.generics.is_empty();
                    out.push(CollectedFn {
                        key,
                        owner: Some(owner.clone()),
                        no_alloc,
                        is_generic,
                        decl: m,
                    });
                }
            }
            ItemKind::Extend(ex) => {
                let owner = type_expr_name(&ex.target_ty);
                for m in &ex.methods {
                    let key = format!("{owner}::{}", m.name);
                    if m.modifiers.is_spec {
                        spec_fns.insert(m.name.clone());
                        spec_fns.insert(key.clone());
                    }
                    let is_generic = !m.generics.is_empty();
                    out.push(CollectedFn {
                        key,
                        owner: Some(owner.clone()),
                        no_alloc,
                        is_generic,
                        decl: m,
                    });
                }
            }
            ItemKind::ExternSpec(es) => {
                extern_libs.insert(es.lib_name.clone());
                extern_specs.push(es);
                for m in &es.methods {
                    extern_methods.insert(m.name.clone());
                    extern_methods.insert(format!("{}::{}", es.lib_name, m.name));
                }
            }
            _ => {}
        }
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
    let mut all_param_names = Vec::new();
    let mut reg_idx = 0usize;
    let mut has_any_mut_param = false;
    for p in &f.decl.params {
        match p {
            Param::Regular { mode, name, .. } => {
                all_param_names.push(name.clone());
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
        && !walker.has_addr_of_or_raw_ptr
        && !has_ensures
        && !walker.has_droppable_local
        && !has_any_mut_param
        && check_strict_tail_recursion(f);

    let is_verified = f.decl.modifiers.is_verified && f.decl.modifiers.trusted_reason.is_none();

    let (param_bounds, ret_bound, param_refinements, callee_ensures) = if is_verified && !f.is_generic {
        let pbounds = extract_fn_param_bounds(
            f.decl,
            &index.type_refinements,
            &index.checked.type_aliases,
            &index.const_vals,
        );
        let mut prefs = Vec::new();
        for p in &f.decl.params {
            if let Param::Regular { name, ty, .. } = p {
                let alias_name = type_expr_name(ty);
                if let Some((_, ref_expr)) = index.type_refinements.get(&alias_name) {
                    let rewritten = subst_ident_in_expr(ref_expr, "self", name);
                    let rty = resolve_simple_ty(ty, index.checked);
                    let mut single_allowed = HashMap::new();
                    single_allowed.insert(name.clone(), AssumeBaseTy::from_ty(&rty));
                    for part in split_conjunctions(&rewritten) {
                        if is_safe_assume_expr(
                            part,
                            &single_allowed,
                            &index.struct_field_types,
                            &index.const_names,
                            &index.spec_fns,
                        ) {
                            prefs.push((name.clone(), part.clone()));
                        }
                    }
                }
            }
        }
        let ce = extract_callee_ensures_fact(
            f.decl,
            false,
            index.checked,
            &index.type_refinements,
            &index.struct_field_types,
            &index.const_names,
            &index.const_vals,
            &index.spec_fns,
        );
        let rbound = ce.as_ref().and_then(|c| c.ret_bound.clone());
        (pbounds, rbound, prefs, ce)
    } else {
        (HashMap::new(), None, Vec::new(), None)
    };

    let local_nofree = !walker.has_free_or_unknown_call
        && !walker.has_trusted
        && !walker.has_defer
        && !walker.has_task_scope
        && !walker.has_droppable_local;
    let local_nosync = !walker.has_sync_or_io_call
        && !walker.has_trusted
        && !walker.has_task_scope
        && !walker.has_defer;

    let has_trait_param = f.decl.params.iter().any(|p| match p {
        Param::Regular { ty, .. } => type_expr_mentions_trait(ty, &index.checked.traits),
        _ => false,
    });
    let copy_mono_local = if f.is_generic && !has_trait_param {
        let mut cw = FnWalker::new_with_mode(f, index, cfg, true);
        cw.walk_body();
        let c_nofree = !cw.has_free_or_unknown_call
            && !cw.has_trusted
            && !cw.has_defer
            && !cw.has_task_scope
            && !cw.has_droppable_local;
        let c_nosync = !cw.has_sync_or_io_call
            && !cw.has_trusted
            && !cw.has_task_scope
            && !cw.has_defer
            && cw.parallel_loops.is_empty();
        Some((
            cw.purity,
            c_nofree,
            c_nosync,
            cw.has_trapping,
            cw.captured_params,
            cw.self_captured,
        ))
    } else {
        None
    };

    LocalFnAnalysis {
        key: f.key.clone(),
        owner: f.owner.clone(),
        fn_name: f.decl.name.clone(),
        is_main: f.owner.is_none() && f.decl.name == "main",
        is_total: f.decl.modifiers.is_total,
        is_verified,
        is_no_alloc: f.no_alloc,
        local_purity: walker.purity,
        local_nofree,
        local_nosync,
        copy_mono_local,
        uses_self: walker.uses_self,
        static_method_calls: walker.static_method_calls,
        callees: walker.callees,
        stmt_count: walker.stmt_count,
        has_loops: walker.has_loops,
        has_unbounded_loop: walker.has_unbounded_loop,
        has_nested_loops: walker.has_nested_loops,
        has_trusted: walker.has_trusted,
        has_addr_of_or_raw_ptr: walker.has_addr_of_or_raw_ptr,
        has_uses_param: walker.has_uses_param,
        has_trapping_or_contracts: walker.has_trapping,
        tail_recursive,
        all_param_names,
        readonly_params,
        borrow_readonly_deps: walker.borrow_readonly_deps,
        captured_params: walker.captured_params,
        self_captured: walker.self_captured,
        capture_deps: walker.capture_deps,
        mut_params,
        mutated_params: walker.all_mutated_params,
        param_bounds,
        ret_bound,
        param_refinements,
        callee_ensures,
        aliased_entities: walker.aliased_entities,
        alias_edges: walker.alias_edges,
        vectorizable_loops: walker.vectorizable_loops,
        parallel_loops: walker.parallel_loops,
        non_wrapping_inc_spans: walker.non_wrapping_inc_spans,
    }
}
