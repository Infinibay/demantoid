mod bindings;
mod bounds;
mod const_eval;
mod const_prop;
mod dfe;
mod fold;

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use demantoid_ast::*;
use demantoid_typeck::{CheckedProgram, Ty};

use crate::analysis::{
    analyze_program, collect_type_refinements, eval_const_i128, ProgramAnalysis,
};
use crate::config::{OptConfig, OptLevel, OptStats};

use bindings::{collect_local_bindings_expr, collect_local_bindings_stmts, collect_old_vars};
use bounds::simplify_verified_bounds_fn;
use const_eval::{
    extract_int_const, fits_signed_for_lit, fits_unsigned, ConstValue, IntConst, IntSuffix,
};
use const_prop::propagate_single_assign_consts;
use dfe::{eliminate_dead_functions, has_main_fn};
use fold::{fold_expr, optimize_stmts};

pub fn optimize_program(
    checked: &CheckedProgram,
    cfg: &OptConfig,
) -> (CheckedProgram, ProgramAnalysis, OptStats) {
    if cfg.level == OptLevel::O0 {
        return (
            checked.clone(),
            ProgramAnalysis::default(),
            OptStats::default(),
        );
    }

    let t0 = Instant::now();
    let mut opt = checked.clone();
    let mut stats = OptStats::default();

    // 1. Pre-pass Dead Function Elimination (when `main` exists) so constant folding,
    //    propagation, and bound simplification never waste time on hundreds of unreachable
    //    imported stdlib functions.
    let has_main = has_main_fn(&opt.program.items);
    if has_main {
        eliminate_dead_functions(&mut opt, cfg, &mut stats);
    }

    // 2. Collect top-level ConstDecl values per program with tombstones so local
    //    non-foldable/colliding consts shadow imported pub consts instead of leaking them.
    let mut pub_const_values: HashMap<String, Option<ConstValue>> = HashMap::new();
    let mut imported_local_envs: Vec<HashMap<String, Option<ConstValue>>> =
        Vec::with_capacity(opt.imported_programs.len());
    for prog in &opt.imported_programs {
        let mut local_env = HashMap::new();
        collect_const_decls(&prog.items, &mut local_env, false);
        let mut pub_only = HashMap::new();
        collect_const_decls(&prog.items, &mut pub_only, true);
        for (k, v) in pub_only {
            pub_const_values
                .entry(k)
                .and_modify(|slot| {
                    if *slot != v {
                        *slot = None;
                    }
                })
                .or_insert(v);
        }
        imported_local_envs.push(local_env);
    }
    let pub_const_env: HashMap<String, ConstValue> = pub_const_values
        .into_iter()
        .filter_map(|(k, v)| v.map(|val| (k, val)))
        .collect();
    let imported_const_envs: Vec<HashMap<String, ConstValue>> = imported_local_envs
        .into_iter()
        .map(|local| {
            let mut merged = pub_const_env.clone();
            for (k, v) in local {
                match v {
                    Some(val) => {
                        merged.insert(k, val);
                    }
                    None => {
                        merged.remove(&k);
                    }
                }
            }
            merged
        })
        .collect();
    let mut main_local = HashMap::new();
    collect_const_decls(&opt.program.items, &mut main_local, false);
    let mut main_const_env = pub_const_env;
    for (k, v) in main_local {
        match v {
            Some(val) => {
                main_const_env.insert(k, val);
            }
            None => {
                main_const_env.remove(&k);
            }
        }
    }

    // 1b. Collect named refinement aliases and per-program i128 const values for verified bound simplification.
    let mut type_refinements: HashMap<String, (TypeExpr, Expr)> = HashMap::new();
    let mut pub_i128s: HashMap<String, Option<i128>> = HashMap::new();
    let mut imported_i128_envs: Vec<HashMap<String, i128>> =
        Vec::with_capacity(opt.imported_programs.len());
    for prog in &opt.imported_programs {
        collect_type_refinements(&prog.items, &mut type_refinements);
        let mut local_i = HashMap::new();
        collect_const_i128s_checked(&prog.items, &mut local_i);
        for (k, v) in &local_i {
            pub_i128s
                .entry(k.clone())
                .and_modify(|slot| {
                    if slot != v {
                        *slot = None;
                    }
                })
                .or_insert(*v);
        }
        imported_i128_envs.push(
            local_i
                .into_iter()
                .filter_map(|(k, v)| v.map(|val| (k, val)))
                .collect(),
        );
    }
    collect_type_refinements(&opt.program.items, &mut type_refinements);
    let mut main_i128_local = HashMap::new();
    collect_const_i128s_checked(&opt.program.items, &mut main_i128_local);
    let mut main_const_i128s: HashMap<String, i128> = pub_i128s
        .iter()
        .filter_map(|(k, v)| v.map(|val| (k.clone(), val)))
        .collect();
    for (k, v) in main_i128_local {
        match v {
            Some(val) => {
                main_const_i128s.insert(k, val);
            }
            None => {
                main_const_i128s.remove(&k);
            }
        }
    }
    let enable_verified_bound_simp =
        !cfg.runtime_contracts && cfg.level.llvm_numeric() >= 2;

    // 2. Run AST optimization rounds (1 round at O1, up to 3 fixpoint rounds at O2+).
    let max_rounds = if cfg.level == OptLevel::O1 { 1 } else { 3 };
    let enable_const_prop = cfg.level != OptLevel::O1;

    for _round in 0..max_rounds {
        let before = stats_change_sum(&stats);

        for ((prog, p_const_env), p_i128s) in opt
            .imported_programs
            .iter_mut()
            .zip(imported_const_envs.iter())
            .zip(imported_i128_envs.iter())
        {
            optimize_items(
                &mut prog.items,
                p_const_env,
                &opt.type_aliases,
                &type_refinements,
                p_i128s,
                enable_const_prop,
                enable_verified_bound_simp,
                &mut stats,
            );
        }
        optimize_items(
            &mut opt.program.items,
            &main_const_env,
            &opt.type_aliases,
            &type_refinements,
            &main_const_i128s,
            enable_const_prop,
            enable_verified_bound_simp,
            &mut stats,
        );

        let after = stats_change_sum(&stats);
        if after == before {
            break;
        }
    }

    // 3. Post-pass Dead Function Elimination (only if constant folding eliminated dead
    //    branches that may have made additional functions unreachable).
    if has_main && stats.dead_branches_removed > 0 {
        eliminate_dead_functions(&mut opt, cfg, &mut stats);
    }

    // 4. Semantic, purity, aliasing, tail-call, and loop analyses.
    let analysis = analyze_program(&opt, cfg, &mut stats);
    stats.ast_opt_ms = t0.elapsed().as_millis() as u64;

    (opt, analysis, stats)
}

fn stats_change_sum(s: &OptStats) -> usize {
    s.constants_folded
        + s.consts_propagated
        + s.algebraic_simplifications
        + s.dead_branches_removed
        + s.dead_stmts_removed
        + s.verified_elided_checks
}

fn collect_const_decls(
    items: &[Item],
    out: &mut HashMap<String, Option<ConstValue>>,
    pub_only: bool,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                // Nested modules can shadow or redefine const names with different values;
                // collect with tombstones on collision.
                let mut nested = HashMap::new();
                collect_const_decls(&m.items, &mut nested, pub_only);
                for (k, v) in nested {
                    out.entry(k)
                        .and_modify(|slot| {
                            if *slot != v {
                                *slot = None;
                            }
                        })
                        .or_insert(v);
                }
            }
            ItemKind::Const(c) if !pub_only || c.is_pub => {
                let flat: HashMap<String, ConstValue> = out
                    .iter()
                    .filter_map(|(k, v)| v.clone().map(|val| (k.clone(), val)))
                    .collect();
                let val = eval_const_decl_expr(&c.value, &c.ty, &flat);
                out.insert(c.name.clone(), val);
            }
            _ => {}
        }
    }
}

fn collect_const_i128s_checked(items: &[Item], out: &mut HashMap<String, Option<i128>>) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                let mut nested = HashMap::new();
                collect_const_i128s_checked(&m.items, &mut nested);
                for (k, v) in nested {
                    out.entry(k)
                        .and_modify(|slot| {
                            if *slot != v {
                                *slot = None;
                            }
                        })
                        .or_insert(v);
                }
            }
            ItemKind::Const(c) => {
                let flat: HashMap<String, i128> = out
                    .iter()
                    .filter_map(|(k, v)| v.map(|val| (k.clone(), val)))
                    .collect();
                let val = eval_const_i128(&c.value, &flat);
                out.insert(c.name.clone(), val);
            }
            _ => {}
        }
    }
}

fn eval_const_decl_expr(
    expr: &Expr,
    declared_ty: &TypeExpr,
    env: &HashMap<String, ConstValue>,
) -> Option<ConstValue> {
    let mut cloned = expr.clone();
    let empty_shadow = HashSet::new();
    let empty_types = HashMap::new();
    let mut dummy_stats = OptStats::default();
    fold_expr(&mut cloned, env, &empty_shadow, &empty_types, &mut dummy_stats);

    if let Some(ic) = extract_int_const(&cloned) {
        // Ensure declared type suffix matches if specified.
        let target_suf = IntSuffix::from_type_expr(declared_ty).unwrap_or(ic.suffix());
        match ic {
            IntConst::Signed(v, _) => {
                if target_suf.is_unsigned() {
                    let uv = u64::try_from(v).ok()?;
                    if fits_unsigned(uv, target_suf) {
                        return Some(ConstValue::Int(IntConst::Unsigned(uv, target_suf)));
                    }
                    return None;
                }
                if fits_signed_for_lit(v, target_suf) {
                    return Some(ConstValue::Int(IntConst::Signed(v, target_suf)));
                }
                None
            }
            IntConst::Unsigned(v, _) => {
                if target_suf.is_unsigned() && fits_unsigned(v, target_suf) {
                    Some(ConstValue::Int(IntConst::Unsigned(v, target_suf)))
                } else {
                    None
                }
            }
        }
    } else if let ExprKind::BoolLit(b) = cloned.kind {
        Some(ConstValue::Bool(b))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn optimize_items(
    items: &mut [Item],
    const_env: &HashMap<String, ConstValue>,
    type_aliases: &HashMap<String, Ty>,
    type_refinements: &HashMap<String, (TypeExpr, Expr)>,
    const_i128s: &HashMap<String, i128>,
    enable_const_prop: bool,
    enable_verified_bound_simp: bool,
    stats: &mut OptStats,
) {
    for item in items {
        match &mut item.kind {
            ItemKind::Module(m) => {
                optimize_items(
                    &mut m.items,
                    const_env,
                    type_aliases,
                    type_refinements,
                    const_i128s,
                    enable_const_prop,
                    enable_verified_bound_simp,
                    stats,
                );
            }
            ItemKind::Fn(f) => {
                optimize_fn(
                    f,
                    const_env,
                    type_aliases,
                    type_refinements,
                    const_i128s,
                    enable_const_prop,
                    enable_verified_bound_simp,
                    stats,
                );
            }
            ItemKind::Impl(im) => {
                for m in &mut im.methods {
                    optimize_fn(
                        m,
                        const_env,
                        type_aliases,
                        type_refinements,
                        const_i128s,
                        enable_const_prop,
                        enable_verified_bound_simp,
                        stats,
                    );
                }
            }
            ItemKind::Extend(ex) => {
                for m in &mut ex.methods {
                    optimize_fn(
                        m,
                        const_env,
                        type_aliases,
                        type_refinements,
                        const_i128s,
                        enable_const_prop,
                        enable_verified_bound_simp,
                        stats,
                    );
                }
            }
            _ => {}
        }
    }
}

pub(super) fn resolve_param_ty(ty: &TypeExpr, aliases: &HashMap<String, Ty>) -> Ty {
    match &ty.kind {
        TypeKind::Named { path, .. } => {
            let name = path.last().map(String::as_str).unwrap_or("");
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
                "StrView" => Ty::Str,
                _ => aliases.get(name).cloned().unwrap_or(Ty::Unknown),
            }
        }
        TypeKind::Mut(inner) => resolve_param_ty(inner, aliases),
        _ => Ty::Unknown,
    }
}

#[allow(clippy::too_many_arguments)]
fn optimize_fn(
    f: &mut FnDecl,
    const_env: &HashMap<String, ConstValue>,
    type_aliases: &HashMap<String, Ty>,
    type_refinements: &HashMap<String, (TypeExpr, Expr)>,
    const_i128s: &HashMap<String, i128>,
    enable_const_prop: bool,
    enable_verified_bound_simp: bool,
    stats: &mut OptStats,
) {
    let mut local_types: HashMap<String, Ty> = HashMap::new();
    let mut shadowed: HashSet<String> = HashSet::new();

    for p in &mut f.params {
        if let Param::Regular {
            name, ty, default, ..
        } = p
        {
            if let Some(def_expr) = default {
                fold_expr(def_expr, const_env, &shadowed, &local_types, stats);
            }
            shadowed.insert(name.clone());
            local_types.insert(name.clone(), resolve_param_ty(ty, type_aliases));
        }
    }

    // Collect local variable names & types so we never confuse shadowed locals with ConstDecl.
    if let Some(body) = &f.body {
        match body {
            FnBody::Expr(e) => {
                collect_local_bindings_expr(e, type_aliases, &mut shadowed, &mut local_types);
            }
            FnBody::Block(stmts) => {
                collect_local_bindings_stmts(stmts, type_aliases, &mut shadowed, &mut local_types);
            }
        }
    }

    let is_unit_ret = f
        .ret
        .as_ref()
        .is_none_or(|r| matches!(resolve_param_ty(&r.ty, type_aliases), Ty::Unit));

    // Pass A: Intra-block single-assignment constant propagation (at O2+).
    if enable_const_prop {
        if let Some(FnBody::Block(stmts)) = &mut f.body {
            let mut old_vars = HashSet::new();
            for c in &f.contracts {
                collect_old_vars(&c.expr, &mut old_vars);
            }
            propagate_single_assign_consts(stmts, &f.params, &old_vars, type_aliases, stats);
        }
    }

    // Pass A2: Verified refinement/contract-aware comparison simplification
    // (100% sound: ONLY on `verified` non-trusted functions with `!runtime_contracts` and
    // ONLY on unmodified parameters whose constant range proves the comparison!).
    if enable_verified_bound_simp
        && f.modifiers.is_verified
        && f.modifiers.trusted_reason.is_none()
    {
        simplify_verified_bounds_fn(f, type_refinements, type_aliases, const_i128s, stats);
    }

    // Pass B, C, D: Constant folding, algebraic simplification, dead branch & unreachable stmt elim.
    match &mut f.body {
        Some(FnBody::Expr(e)) => {
            fold_expr(e, const_env, &shadowed, &local_types, stats);
        }
        Some(FnBody::Block(stmts)) => {
            optimize_stmts(
                stmts,
                const_env,
                &shadowed,
                &local_types,
                is_unit_ret,
                stats,
            );
        }
        None => {}
    }
}
