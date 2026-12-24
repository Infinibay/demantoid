use std::collections::{HashMap, HashSet};
use std::time::Instant;

use demantoid_ast::*;
use demantoid_typeck::{CheckedProgram, Ty};

use crate::analysis::{
    analyze_program, collect_type_refinements, eval_const_i128,
    extract_fn_param_bounds, type_expr_name, IntRangeBound, ProgramAnalysis,
};
use crate::config::{OptConfig, OptLevel, OptStats};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IntSuffix {
    None, // unsuffixed i64
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
}

impl IntSuffix {
    fn as_str(self) -> &'static str {
        match self {
            Self::None => "",
            Self::I8 => "_i8",
            Self::I16 => "_i16",
            Self::I32 => "_i32",
            Self::I64 => "_i64",
            Self::U8 => "_u8",
            Self::U16 => "_u16",
            Self::U32 => "_u32",
            Self::U64 => "_u64",
        }
    }

    fn is_unsigned(self) -> bool {
        matches!(self, Self::U8 | Self::U16 | Self::U32 | Self::U64)
    }

    fn bit_width(self) -> u32 {
        match self {
            Self::I8 | Self::U8 => 8,
            Self::I16 | Self::U16 => 16,
            Self::I32 | Self::U32 => 32,
            Self::None | Self::I64 | Self::U64 => 64,
        }
    }

    fn from_ty(ty: &Ty) -> Option<Self> {
        match ty.base_ty() {
            Ty::Int64 => Some(Self::None),
            Ty::Int32 => Some(Self::I32),
            Ty::Int16 => Some(Self::I16),
            Ty::Int8 => Some(Self::I8),
            Ty::UInt64 => Some(Self::U64),
            Ty::UInt32 => Some(Self::U32),
            Ty::UInt16 => Some(Self::U16),
            Ty::UInt8 => Some(Self::U8),
            _ => None,
        }
    }

    fn from_type_expr(ty: &TypeExpr) -> Option<Self> {
        match &ty.kind {
            TypeKind::Named { path, .. } => match path.last().map(String::as_str).unwrap_or("") {
                "Int" | "Int64" | "I64" => Some(Self::None),
                "Int32" | "I32" => Some(Self::I32),
                "Int16" | "I16" => Some(Self::I16),
                "Int8" | "I8" => Some(Self::I8),
                "UInt" | "UInt64" | "U64" | "Size" | "USize" => Some(Self::U64),
                "UInt32" | "U32" => Some(Self::U32),
                "UInt16" | "U16" => Some(Self::U16),
                "UInt8" | "U8" | "Byte" => Some(Self::U8),
                _ => None,
            },
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IntConst {
    Signed(i64, IntSuffix),
    Unsigned(u64, IntSuffix),
}

impl IntConst {
    fn suffix(self) -> IntSuffix {
        match self {
            Self::Signed(_, s) | Self::Unsigned(_, s) => s,
        }
    }

    fn is_zero(self) -> bool {
        match self {
            Self::Signed(v, _) => v == 0,
            Self::Unsigned(v, _) => v == 0,
        }
    }

    fn is_one(self) -> bool {
        match self {
            Self::Signed(v, _) => v == 1,
            Self::Unsigned(v, _) => v == 1,
        }
    }

    fn to_expr(self, span: Span) -> Option<Expr> {
        match self {
            Self::Unsigned(v, suf) => {
                if !fits_unsigned(v, suf) {
                    return None;
                }
                Some(Expr {
                    kind: ExprKind::IntLit(format!("{v}{}", suf.as_str())),
                    span,
                })
            }
            Self::Signed(v, suf) => {
                if !fits_signed_for_lit(v, suf) {
                    return None;
                }
                if v >= 0 {
                    Some(Expr {
                        kind: ExprKind::IntLit(format!("{v}{}", suf.as_str())),
                        span,
                    })
                } else {
                    // CRITICAL: NEVER emit IntLit("-5")! Always wrap positive literal in UnaryOp::Neg.
                    let mag = v.unsigned_abs();
                    Some(Expr {
                        kind: ExprKind::Unary {
                            op: UnaryOp::Neg,
                            expr: Box::new(Expr {
                                kind: ExprKind::IntLit(format!("{mag}{}", suf.as_str())),
                                span,
                            }),
                        },
                        span,
                    })
                }
            }
        }
    }
}

fn fits_unsigned(v: u64, suf: IntSuffix) -> bool {
    match suf {
        IntSuffix::U8 => v <= u8::MAX as u64,
        IntSuffix::U16 => v <= u16::MAX as u64,
        IntSuffix::U32 => v <= u32::MAX as u64,
        IntSuffix::U64 => true,
        _ => false,
    }
}

/// Ensures `v` is within `(MIN + 1)..=MAX` for signed width `suf` so `v.unsigned_abs()`
/// never produces an out-of-range positive literal (e.g., never folds `-i64::MIN`).
fn fits_signed_for_lit(v: i64, suf: IntSuffix) -> bool {
    match suf {
        IntSuffix::I8 => v > i8::MIN as i64 && v <= i8::MAX as i64,
        IntSuffix::I16 => v > i16::MIN as i64 && v <= i16::MAX as i64,
        IntSuffix::I32 => v > i32::MIN as i64 && v <= i32::MAX as i64,
        IntSuffix::None | IntSuffix::I64 => v > i64::MIN,
        _ => false,
    }
}

fn parse_raw_int_lit(raw: &str) -> Option<IntConst> {
    let (body, suf) = if let Some(b) = raw.strip_suffix("_u8") {
        (b, IntSuffix::U8)
    } else if let Some(b) = raw.strip_suffix("_u16") {
        (b, IntSuffix::U16)
    } else if let Some(b) = raw.strip_suffix("_u32") {
        (b, IntSuffix::U32)
    } else if let Some(b) = raw.strip_suffix("_u64") {
        (b, IntSuffix::U64)
    } else if let Some(b) = raw.strip_suffix("_i8") {
        (b, IntSuffix::I8)
    } else if let Some(b) = raw.strip_suffix("_i16") {
        (b, IntSuffix::I16)
    } else if let Some(b) = raw.strip_suffix("_i32") {
        (b, IntSuffix::I32)
    } else if let Some(b) = raw.strip_suffix("_i64") {
        (b, IntSuffix::I64)
    } else {
        (raw, IntSuffix::None)
    };

    let clean: String = body.chars().filter(|&c| c != '_').collect();
    if clean.is_empty() || clean.starts_with('-') {
        return None;
    }

    let parsed_u64 = if let Some(hex) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).ok()?
    } else if let Some(bin) = clean.strip_prefix("0b").or_else(|| clean.strip_prefix("0B")) {
        u64::from_str_radix(bin, 2).ok()?
    } else if let Some(oct) = clean.strip_prefix("0o").or_else(|| clean.strip_prefix("0O")) {
        u64::from_str_radix(oct, 8).ok()?
    } else {
        clean.parse::<u64>().ok()?
    };

    if suf.is_unsigned() {
        if fits_unsigned(parsed_u64, suf) {
            Some(IntConst::Unsigned(parsed_u64, suf))
        } else {
            None
        }
    } else {
        let val = i64::try_from(parsed_u64).ok()?;
        if fits_signed_for_lit(val, suf) {
            Some(IntConst::Signed(val, suf))
        } else {
            None
        }
    }
}

fn extract_int_const(expr: &Expr) -> Option<IntConst> {
    match &expr.kind {
        ExprKind::IntLit(raw) => parse_raw_int_lit(raw),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            expr: inner,
        } => {
            if let ExprKind::IntLit(raw) = &inner.kind {
                match parse_raw_int_lit(raw)? {
                    IntConst::Signed(v, suf) => {
                        let neg = v.checked_neg()?;
                        if fits_signed_for_lit(neg, suf) {
                            Some(IntConst::Signed(neg, suf))
                        } else {
                            None
                        }
                    }
                    IntConst::Unsigned(_, _) => None,
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

fn common_suffix(a: IntSuffix, b: IntSuffix) -> Option<IntSuffix> {
    if a == b {
        Some(a)
    } else if matches!(
        (a, b),
        (IntSuffix::None, IntSuffix::I64) | (IntSuffix::I64, IntSuffix::None)
    ) {
        Some(IntSuffix::None)
    } else {
        None
    }
}

fn eval_int_binop(op: BinOp, left: IntConst, right: IntConst, span: Span) -> Option<Expr> {
    // Allow unsuffixed shift amount on any integer LHS.
    if matches!(op, BinOp::Shl | BinOp::Shr) {
        let shift_amt = match right {
            IntConst::Signed(v, s) if s == IntSuffix::None || s == left.suffix() => {
                if v < 0 {
                    return None;
                }
                v as u64
            }
            IntConst::Unsigned(v, s) if s == left.suffix() => v,
            _ => return None,
        };
        let bits = left.suffix().bit_width() as u64;
        if shift_amt >= bits {
            return None;
        }
        let sh = shift_amt as u32;
        return match left {
            IntConst::Unsigned(l, suf) => {
                let res = match op {
                    BinOp::Shl => {
                        let mask = if bits == 64 {
                            u64::MAX
                        } else {
                            (1u64 << bits) - 1
                        };
                        (l << sh) & mask
                    }
                    BinOp::Shr => l >> sh,
                    _ => unreachable!(),
                };
                IntConst::Unsigned(res, suf).to_expr(span)
            }
            IntConst::Signed(l, suf) => {
                let res = match op {
                    BinOp::Shl => {
                        if suf == IntSuffix::None || suf == IntSuffix::I64 {
                            let shifted = l.wrapping_shl(sh);
                            if shifted == i64::MIN {
                                return None;
                            }
                            shifted
                        } else {
                            return None;
                        }
                    }
                    BinOp::Shr => l >> sh,
                    _ => unreachable!(),
                };
                IntConst::Signed(res, suf).to_expr(span)
            }
        };
    }

    let suf = common_suffix(left.suffix(), right.suffix())?;

    match (left, right) {
        (IntConst::Signed(l, _), IntConst::Signed(r, _)) => match op {
            BinOp::Eq => Some(Expr {
                kind: ExprKind::BoolLit(l == r),
                span,
            }),
            BinOp::Ne => Some(Expr {
                kind: ExprKind::BoolLit(l != r),
                span,
            }),
            BinOp::Lt => Some(Expr {
                kind: ExprKind::BoolLit(l < r),
                span,
            }),
            BinOp::Le => Some(Expr {
                kind: ExprKind::BoolLit(l <= r),
                span,
            }),
            BinOp::Gt => Some(Expr {
                kind: ExprKind::BoolLit(l > r),
                span,
            }),
            BinOp::Ge => Some(Expr {
                kind: ExprKind::BoolLit(l >= r),
                span,
            }),
            BinOp::Add => IntConst::Signed(l.checked_add(r)?, suf).to_expr(span),
            BinOp::Sub => IntConst::Signed(l.checked_sub(r)?, suf).to_expr(span),
            BinOp::Mul => IntConst::Signed(l.checked_mul(r)?, suf).to_expr(span),
            BinOp::Div => {
                if r == 0 || (l == i64::MIN && r == -1) {
                    return None;
                }
                IntConst::Signed(l.checked_div(r)?, suf).to_expr(span)
            }
            BinOp::Rem => {
                if r == 0 || (l == i64::MIN && r == -1) {
                    return None;
                }
                IntConst::Signed(l.checked_rem(r)?, suf).to_expr(span)
            }
            BinOp::BitAnd => IntConst::Signed(l & r, suf).to_expr(span),
            BinOp::BitOr => IntConst::Signed(l | r, suf).to_expr(span),
            BinOp::BitXor => IntConst::Signed(l ^ r, suf).to_expr(span),
            _ => None,
        },
        (IntConst::Unsigned(l, _), IntConst::Unsigned(r, _)) => match op {
            BinOp::Eq => Some(Expr {
                kind: ExprKind::BoolLit(l == r),
                span,
            }),
            BinOp::Ne => Some(Expr {
                kind: ExprKind::BoolLit(l != r),
                span,
            }),
            BinOp::Lt => Some(Expr {
                kind: ExprKind::BoolLit(l < r),
                span,
            }),
            BinOp::Le => Some(Expr {
                kind: ExprKind::BoolLit(l <= r),
                span,
            }),
            BinOp::Gt => Some(Expr {
                kind: ExprKind::BoolLit(l > r),
                span,
            }),
            BinOp::Ge => Some(Expr {
                kind: ExprKind::BoolLit(l >= r),
                span,
            }),
            BinOp::Add => IntConst::Unsigned(l.checked_add(r)?, suf).to_expr(span),
            BinOp::Sub => IntConst::Unsigned(l.checked_sub(r)?, suf).to_expr(span),
            BinOp::Mul => IntConst::Unsigned(l.checked_mul(r)?, suf).to_expr(span),
            BinOp::Div => {
                if r == 0 {
                    return None;
                }
                IntConst::Unsigned(l / r, suf).to_expr(span)
            }
            BinOp::Rem => {
                if r == 0 {
                    return None;
                }
                IntConst::Unsigned(l % r, suf).to_expr(span)
            }
            BinOp::BitAnd => IntConst::Unsigned(l & r, suf).to_expr(span),
            BinOp::BitOr => IntConst::Unsigned(l | r, suf).to_expr(span),
            BinOp::BitXor => IntConst::Unsigned(l ^ r, suf).to_expr(span),
            _ => None,
        },
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ConstValue {
    Int(IntConst),
    Bool(bool),
}

impl ConstValue {
    fn to_expr(&self, span: Span) -> Option<Expr> {
        match self {
            Self::Int(ic) => ic.to_expr(span),
            Self::Bool(b) => Some(Expr {
                kind: ExprKind::BoolLit(*b),
                span,
            }),
        }
    }
}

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

    // 1. Collect top-level ConstDecl values per program with tombstones so local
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

    // 3. Dead Function Elimination (only if `main` exists).
    if has_main_fn(&opt.program.items) {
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

fn resolve_param_ty(ty: &TypeExpr, aliases: &HashMap<String, Ty>) -> Ty {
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

fn simplify_verified_bounds_fn(
    f: &mut FnDecl,
    type_refinements: &HashMap<String, (TypeExpr, Expr)>,
    type_aliases: &HashMap<String, Ty>,
    const_i128s: &HashMap<String, i128>,
    stats: &mut OptStats,
) {
    let mut bounds = extract_fn_param_bounds(f, type_refinements, type_aliases, const_i128s);
    if bounds.is_empty() {
        return;
    }

    // Remove any `mut` parameter or any parameter mutated/reassigned anywhere in the body.
    for p in &f.params {
        if let Param::Regular {
            mode: ParamMode::Mut,
            name,
            ..
        } = p
        {
            bounds.remove(name);
        }
    }
    let mut scan = AssignScan {
        assign_count: HashMap::new(),
        disqualified: HashSet::new(),
    };
    match &f.body {
        Some(FnBody::Block(stmts)) => scan.scan_stmts(stmts, false),
        Some(FnBody::Expr(e)) => scan.scan_expr(e),
        None => return,
    }
    for k in scan.assign_count.keys().chain(scan.disqualified.iter()) {
        bounds.remove(k);
    }
    if bounds.is_empty() {
        return;
    }

    match &mut f.body {
        Some(FnBody::Expr(e)) => simplify_bounds_expr(e, &bounds, const_i128s, stats),
        Some(FnBody::Block(stmts)) => simplify_bounds_stmts(stmts, &bounds, const_i128s, stats),
        None => {}
    }
}

fn flip_bound_cmp(op: BinOp) -> BinOp {
    match op {
        BinOp::Lt => BinOp::Gt,
        BinOp::Le => BinOp::Ge,
        BinOp::Gt => BinOp::Lt,
        BinOp::Ge => BinOp::Le,
        other => other,
    }
}

fn simplify_bounds_stmts(
    stmts: &mut [Stmt],
    bounds: &HashMap<String, IntRangeBound>,
    const_i128s: &HashMap<String, i128>,
    stats: &mut OptStats,
) {
    for s in stmts {
        match &mut s.kind {
            StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
                simplify_bounds_expr(e, bounds, const_i128s, stats);
            }
            StmtKind::Assign { target, value, .. } => {
                simplify_bounds_expr(value, bounds, const_i128s, stats);
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let ExprKind::Index { index, .. } = &mut lhs.kind {
                            simplify_bounds_expr(index, bounds, const_i128s, stats);
                        }
                    }
                    AssignTarget::Multi(ts) => {
                        for t in ts {
                            if let ExprKind::Index { index, .. } = &mut t.kind {
                                simplify_bounds_expr(index, bounds, const_i128s, stats);
                            }
                        }
                    }
                    _ => {}
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    simplify_bounds_expr(v, bounds, const_i128s, stats);
                }
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    simplify_bounds_expr(e, bounds, const_i128s, stats);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    simplify_bounds_expr(e, bounds, const_i128s, stats);
                }
            }
            StmtKind::While { cond, body, .. } => {
                simplify_bounds_expr(cond, bounds, const_i128s, stats);
                simplify_bounds_stmts(body, bounds, const_i128s, stats);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                simplify_bounds_expr(iter, bounds, const_i128s, stats);
                let mut inner = bounds.clone();
                remove_pattern_from_bounds(pattern, &mut inner);
                if !inner.is_empty() {
                    simplify_bounds_stmts(body, &inner, const_i128s, stats);
                }
            }
            StmtKind::Defer(body) => simplify_bounds_stmts(body, bounds, const_i128s, stats),
            StmtKind::Proof(_) => {}
        }
    }
}

fn remove_pattern_from_bounds(pat: &Pattern, bounds: &mut HashMap<String, IntRangeBound>) {
    match pat {
        Pattern::Ident(n) => {
            bounds.remove(n);
        }
        Pattern::Tuple(ps) | Pattern::Or(ps) => {
            for p in ps {
                remove_pattern_from_bounds(p, bounds);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                remove_pattern_from_bounds(a, bounds);
            }
        }
        _ => {}
    }
}

fn simplify_bounds_expr(
    expr: &mut Expr,
    bounds: &HashMap<String, IntRangeBound>,
    const_i128s: &HashMap<String, i128>,
    stats: &mut OptStats,
) {
    let span = expr.span;
    match &mut expr.kind {
        ExprKind::Unary { op, expr: inner } => {
            if !matches!(op, UnaryOp::Mut | UnaryOp::Take) {
                simplify_bounds_expr(inner, bounds, const_i128s, stats);
            }
        }
        ExprKind::Binary { op, left, right } => {
            let op = *op;
            simplify_bounds_expr(left, bounds, const_i128s, stats);
            simplify_bounds_expr(right, bounds, const_i128s, stats);

            if matches!(
                op,
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
            ) {
                let proved = if let ExprKind::Ident(n) = &left.kind {
                    bounds.get(n).and_then(|b| {
                        eval_const_i128(right, const_i128s).and_then(|c| b.eval_cmp_const(op, c))
                    })
                } else if let ExprKind::Ident(n) = &right.kind {
                    bounds.get(n).and_then(|b| {
                        eval_const_i128(left, const_i128s)
                            .and_then(|c| b.eval_cmp_const(flip_bound_cmp(op), c))
                    })
                } else {
                    None
                };
                if let Some(val) = proved {
                    *expr = Expr {
                        kind: ExprKind::BoolLit(val),
                        span,
                    };
                    stats.verified_elided_checks += 1;
                    stats.constants_folded += 1;
                }
            }
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let mut then_bounds = bounds.clone();
            match cond.as_mut() {
                IfCond::Expr(e) => simplify_bounds_expr(e, bounds, const_i128s, stats),
                IfCond::Binding { pattern, value } => {
                    simplify_bounds_expr(value, bounds, const_i128s, stats);
                    remove_pattern_from_bounds(pattern, &mut then_bounds);
                }
            }
            simplify_bounds_stmts(then_branch, &then_bounds, const_i128s, stats);
            for (c, b) in elsifs {
                let mut eb = bounds.clone();
                match c {
                    IfCond::Expr(e) => simplify_bounds_expr(e, bounds, const_i128s, stats),
                    IfCond::Binding { pattern, value } => {
                        simplify_bounds_expr(value, bounds, const_i128s, stats);
                        remove_pattern_from_bounds(pattern, &mut eb);
                    }
                }
                simplify_bounds_stmts(b, &eb, const_i128s, stats);
            }
            if let Some(eb) = else_branch {
                simplify_bounds_stmts(eb, bounds, const_i128s, stats);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            simplify_bounds_expr(scrutinee, bounds, const_i128s, stats);
            for arm in arms {
                let mut ab = bounds.clone();
                remove_pattern_from_bounds(&arm.pattern, &mut ab);
                simplify_bounds_stmts(&mut arm.body, &ab, const_i128s, stats);
            }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            simplify_bounds_expr(callee, bounds, const_i128s, stats);
            for a in args {
                simplify_bounds_expr(&mut a.value, bounds, const_i128s, stats);
            }
            if let Some(blk) = block {
                let mut bb = bounds.clone();
                for p in &blk.params {
                    bb.remove(p);
                }
                simplify_bounds_stmts(&mut blk.body, &bb, const_i128s, stats);
            }
        }
        ExprKind::Index { base, index } => {
            simplify_bounds_expr(base, bounds, const_i128s, stats);
            simplify_bounds_expr(index, bounds, const_i128s, stats);
        }
        ExprKind::FieldAccess { base, .. } => {
            simplify_bounds_expr(base, bounds, const_i128s, stats);
        }
        ExprKind::Tuple(es) | ExprKind::ArrayLit(es) | ExprKind::Yield(es) => {
            for e in es {
                simplify_bounds_expr(e, bounds, const_i128s, stats);
            }
        }
        ExprKind::OrControl { expr: inner, fallback } => {
            simplify_bounds_expr(inner, bounds, const_i128s, stats);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    simplify_bounds_expr(e, bounds, const_i128s, stats);
                }
                OrFallback::Block(stmts) => simplify_bounds_stmts(stmts, bounds, const_i128s, stats),
                _ => {}
            }
        }
        ExprKind::Lambda {
            params,
            body,
            block_body,
            ..
        } => {
            let mut lb = bounds.clone();
            for p in params {
                lb.remove(p);
            }
            simplify_bounds_expr(body, &lb, const_i128s, stats);
            if let Some(stmts) = block_body {
                simplify_bounds_stmts(stmts, &lb, const_i128s, stats);
            }
        }
        ExprKind::StructUpdate { base, updates } => {
            simplify_bounds_expr(base, bounds, const_i128s, stats);
            for (_, v) in updates {
                simplify_bounds_expr(v, bounds, const_i128s, stats);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                simplify_bounds_expr(k, bounds, const_i128s, stats);
                simplify_bounds_expr(v, bounds, const_i128s, stats);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                simplify_bounds_expr(s, bounds, const_i128s, stats);
            }
            if let Some(e) = end {
                simplify_bounds_expr(e, bounds, const_i128s, stats);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    simplify_bounds_expr(e, bounds, const_i128s, stats);
                }
            }
        }
        ExprKind::Spread(inner) => simplify_bounds_expr(inner, bounds, const_i128s, stats),
        // Do NOT simplify inside TrustedBlock!
        _ => {}
    }
}

fn record_local_ty(local_types: &mut HashMap<String, Ty>, name: String, ty: Ty) {
    match local_types.get(&name) {
        None => {
            local_types.insert(name, ty);
        }
        Some(prev) if prev == &ty => {}
        Some(_) => {
            // Re-bound or shadowed with a potentially different type: stay conservative.
            local_types.insert(name, Ty::Unknown);
        }
    }
}

fn collect_local_bindings_stmts(
    stmts: &[Stmt],
    aliases: &HashMap<String, Ty>,
    shadowed: &mut HashSet<String>,
    local_types: &mut HashMap<String, Ty>,
) {
    for s in stmts {
        match &s.kind {
            StmtKind::TypedLet { name, ty, value } => {
                collect_local_bindings_expr(value, aliases, shadowed, local_types);
                shadowed.insert(name.clone());
                record_local_ty(local_types, name.clone(), resolve_param_ty(ty, aliases));
            }
            StmtKind::Assign { target, value, .. } => {
                collect_local_bindings_expr(value, aliases, shadowed, local_types);
                match target {
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(n),
                        ..
                    }) => {
                        shadowed.insert(n.clone());
                        record_local_ty(local_types, n.clone(), infer_simple_expr_ty(value));
                    }
                    AssignTarget::Expr(lhs) => {
                        collect_local_bindings_expr(lhs, aliases, shadowed, local_types);
                    }
                    AssignTarget::Tuple(names) => {
                        for n in names {
                            if n != "_" {
                                shadowed.insert(n.clone());
                                local_types.insert(n.clone(), Ty::Unknown);
                            }
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            if let ExprKind::Ident(n) = &t.kind {
                                if n != "_" {
                                    shadowed.insert(n.clone());
                                    local_types.insert(n.clone(), Ty::Unknown);
                                }
                            } else {
                                collect_local_bindings_expr(t, aliases, shadowed, local_types);
                            }
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        for (_, binding) in fields {
                            if binding != "_" {
                                shadowed.insert(binding.clone());
                                local_types.insert(binding.clone(), Ty::Unknown);
                            }
                        }
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    collect_local_bindings_expr(v, aliases, shadowed, local_types);
                }
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    collect_local_bindings_expr(e, aliases, shadowed, local_types);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(e) | PostfixGuard::Unless(e)) = guard {
                    collect_local_bindings_expr(e, aliases, shadowed, local_types);
                }
            }
            StmtKind::While { cond, body, .. } => {
                collect_local_bindings_expr(cond, aliases, shadowed, local_types);
                collect_local_bindings_stmts(body, aliases, shadowed, local_types);
            }
            StmtKind::Defer(body) => {
                collect_local_bindings_stmts(body, aliases, shadowed, local_types);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                collect_local_bindings_expr(iter, aliases, shadowed, local_types);
                collect_pattern_bindings(pattern, shadowed);
                collect_local_bindings_stmts(body, aliases, shadowed, local_types);
            }
            StmtKind::Expr(e) => {
                collect_local_bindings_expr(e, aliases, shadowed, local_types);
            }
            StmtKind::Proof(_) => {}
        }
    }
}

fn collect_local_bindings_expr(
    expr: &Expr,
    aliases: &HashMap<String, Ty>,
    shadowed: &mut HashSet<String>,
    local_types: &mut HashMap<String, Ty>,
) {
    match &expr.kind {
        ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
            collect_local_bindings_expr(inner, aliases, shadowed, local_types);
        }
        ExprKind::Binary { left, right, .. } => {
            collect_local_bindings_expr(left, aliases, shadowed, local_types);
            collect_local_bindings_expr(right, aliases, shadowed, local_types);
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            collect_local_bindings_expr(base, aliases, shadowed, local_types);
        }
        ExprKind::Index { base, index } => {
            collect_local_bindings_expr(base, aliases, shadowed, local_types);
            collect_local_bindings_expr(index, aliases, shadowed, local_types);
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            collect_local_bindings_expr(callee, aliases, shadowed, local_types);
            for a in args {
                collect_local_bindings_expr(&a.value, aliases, shadowed, local_types);
            }
            if let Some(blk) = block {
                collect_local_bindings_stmts(&blk.body, aliases, shadowed, local_types);
            }
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
            for e in es {
                collect_local_bindings_expr(e, aliases, shadowed, local_types);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    collect_local_bindings_expr(e, aliases, shadowed, local_types);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_local_bindings_expr(s, aliases, shadowed, local_types);
            }
            if let Some(e) = end {
                collect_local_bindings_expr(e, aliases, shadowed, local_types);
            }
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            match cond.as_ref() {
                IfCond::Expr(e) => {
                    collect_local_bindings_expr(e, aliases, shadowed, local_types);
                }
                IfCond::Binding { pattern, value } => {
                    collect_local_bindings_expr(value, aliases, shadowed, local_types);
                    collect_pattern_bindings(pattern, shadowed);
                }
            }
            collect_local_bindings_stmts(then_branch, aliases, shadowed, local_types);
            for (c, b) in elsifs {
                match c {
                    IfCond::Expr(e) => {
                        collect_local_bindings_expr(e, aliases, shadowed, local_types);
                    }
                    IfCond::Binding { pattern, value } => {
                        collect_local_bindings_expr(value, aliases, shadowed, local_types);
                        collect_pattern_bindings(pattern, shadowed);
                    }
                }
                collect_local_bindings_stmts(b, aliases, shadowed, local_types);
            }
            if let Some(eb) = else_branch {
                collect_local_bindings_stmts(eb, aliases, shadowed, local_types);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_local_bindings_expr(scrutinee, aliases, shadowed, local_types);
            for arm in arms {
                collect_pattern_bindings(&arm.pattern, shadowed);
                collect_local_bindings_stmts(&arm.body, aliases, shadowed, local_types);
            }
        }
        ExprKind::OrControl { expr: inner, fallback } => {
            collect_local_bindings_expr(inner, aliases, shadowed, local_types);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    collect_local_bindings_expr(e, aliases, shadowed, local_types);
                }
                OrFallback::Block(stmts) => {
                    collect_local_bindings_stmts(stmts, aliases, shadowed, local_types);
                }
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
            }
        }
        ExprKind::Lambda {
            body, block_body, ..
        } => {
            collect_local_bindings_expr(body, aliases, shadowed, local_types);
            if let Some(stmts) = block_body {
                collect_local_bindings_stmts(stmts, aliases, shadowed, local_types);
            }
        }
        ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
            collect_local_bindings_stmts(body, aliases, shadowed, local_types);
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                collect_local_bindings_stmts(&arm.body, aliases, shadowed, local_types);
            }
            collect_local_bindings_stmts(fallback, aliases, shadowed, local_types);
        }
        ExprKind::Forall { domain, body, .. } => {
            collect_local_bindings_expr(domain, aliases, shadowed, local_types);
            collect_local_bindings_expr(body, aliases, shadowed, local_types);
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_local_bindings_expr(base, aliases, shadowed, local_types);
            for (_, v) in updates {
                collect_local_bindings_expr(v, aliases, shadowed, local_types);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                collect_local_bindings_expr(k, aliases, shadowed, local_types);
                collect_local_bindings_expr(v, aliases, shadowed, local_types);
            }
        }
        _ => {}
    }
}

fn remove_pattern_types(pat: &Pattern, types: &mut HashMap<String, Ty>) {
    match pat {
        Pattern::Ident(n) if n != "_" => {
            types.remove(n);
        }
        Pattern::Tuple(ps) | Pattern::Or(ps) => {
            for p in ps {
                remove_pattern_types(p, types);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                remove_pattern_types(a, types);
            }
        }
        _ => {}
    }
}

fn collect_pattern_bindings(pat: &Pattern, out: &mut HashSet<String>) {
    match pat {
        Pattern::Ident(n) if n != "_" => {
            out.insert(n.clone());
        }
        Pattern::Tuple(ps) | Pattern::Or(ps) => {
            for p in ps {
                collect_pattern_bindings(p, out);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                collect_pattern_bindings(a, out);
            }
        }
        _ => {}
    }
}

fn remove_pattern_bindings(pat: &Pattern, env: &mut HashMap<String, Expr>) {
    match pat {
        Pattern::Ident(n) => {
            env.remove(n);
        }
        Pattern::Tuple(ps) | Pattern::Or(ps) => {
            for p in ps {
                remove_pattern_bindings(p, env);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                remove_pattern_bindings(a, env);
            }
        }
        _ => {}
    }
}

fn infer_simple_expr_ty(expr: &Expr) -> Ty {
    match &expr.kind {
        ExprKind::IntLit(raw) => match parse_raw_int_lit(raw).map(|c| c.suffix()) {
            Some(IntSuffix::U8) => Ty::UInt8,
            Some(IntSuffix::U16) => Ty::UInt16,
            Some(IntSuffix::U32) => Ty::UInt32,
            Some(IntSuffix::U64) => Ty::UInt64,
            Some(IntSuffix::I8) => Ty::Int8,
            Some(IntSuffix::I16) => Ty::Int16,
            Some(IntSuffix::I32) => Ty::Int32,
            _ => Ty::Int64,
        },
        ExprKind::FloatLit(raw) => {
            if raw.ends_with("_f32") {
                Ty::Float32
            } else {
                Ty::Float64
            }
        }
        ExprKind::BoolLit(_) => Ty::Bool,
        ExprKind::StringLit(_) => Ty::Str,
        ExprKind::InterpolatedString(_) => Ty::String,
        _ => Ty::Unknown,
    }
}

fn collect_old_vars(expr: &Expr, out: &mut HashSet<String>) {
    match &expr.kind {
        ExprKind::Call { callee, args, .. } => {
            if matches!(&callee.kind, ExprKind::Ident(n) if n == "old") {
                for a in args {
                    collect_all_idents(&a.value, out);
                }
            } else {
                collect_old_vars(callee, out);
                for a in args {
                    collect_old_vars(&a.value, out);
                }
            }
        }
        ExprKind::Unary { expr, .. } => collect_old_vars(expr, out),
        ExprKind::Binary { left, right, .. } => {
            collect_old_vars(left, out);
            collect_old_vars(right, out);
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            collect_old_vars(base, out);
        }
        ExprKind::Index { base, index } => {
            collect_old_vars(base, out);
            collect_old_vars(index, out);
        }
        ExprKind::Forall { domain, body, .. } => {
            collect_old_vars(domain, out);
            collect_old_vars(body, out);
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
            for e in es {
                collect_old_vars(e, out);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_old_vars(s, out);
            }
            if let Some(e) = end {
                collect_old_vars(e, out);
            }
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_old_vars(base, out);
            for (_, v) in updates {
                collect_old_vars(v, out);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                collect_old_vars(k, out);
                collect_old_vars(v, out);
            }
        }
        ExprKind::Spread(inner) => collect_old_vars(inner, out),
        _ => {}
    }
}

fn collect_all_idents(expr: &Expr, out: &mut HashSet<String>) {
    match &expr.kind {
        ExprKind::Ident(n) => {
            out.insert(n.clone());
        }
        ExprKind::Unary { expr, .. } | ExprKind::Spread(expr) => collect_all_idents(expr, out),
        ExprKind::Binary { left, right, .. } => {
            collect_all_idents(left, out);
            collect_all_idents(right, out);
        }
        ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
            collect_all_idents(base, out);
        }
        ExprKind::Index { base, index } => {
            collect_all_idents(base, out);
            collect_all_idents(index, out);
        }
        ExprKind::Call { callee, args, .. } => {
            collect_all_idents(callee, out);
            for a in args {
                collect_all_idents(&a.value, out);
            }
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
            for e in es {
                collect_all_idents(e, out);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                collect_all_idents(s, out);
            }
            if let Some(e) = end {
                collect_all_idents(e, out);
            }
        }
        ExprKind::StructUpdate { base, updates } => {
            collect_all_idents(base, out);
            for (_, v) in updates {
                collect_all_idents(v, out);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                collect_all_idents(k, out);
                collect_all_idents(v, out);
            }
        }
        _ => {}
    }
}

// ==================== Pass A: Intra-Block Single-Assignment Constant Propagation ====================

struct AssignScan {
    assign_count: HashMap<String, usize>,
    disqualified: HashSet<String>,
}

impl AssignScan {
    fn scan_stmts(&mut self, stmts: &[Stmt], nested: bool) {
        for s in stmts {
            match &s.kind {
                StmtKind::TypedLet { name, value, .. } => {
                    *self.assign_count.entry(name.clone()).or_insert(0) += 1;
                    if nested {
                        self.disqualified.insert(name.clone());
                    }
                    self.scan_expr(value);
                }
                StmtKind::Assign { target, op, value } => {
                    self.scan_expr(value);
                    match target {
                        AssignTarget::Expr(lhs) => match &lhs.kind {
                            ExprKind::Ident(n) => {
                                *self.assign_count.entry(n.clone()).or_insert(0) += 1;
                                if nested || *op != AssignOp::Assign {
                                    self.disqualified.insert(n.clone());
                                }
                            }
                            _ => {
                                if let Some(root) = expr_root_name(lhs) {
                                    self.disqualified.insert(root.to_string());
                                }
                                self.scan_expr(lhs);
                            }
                        },
                        AssignTarget::Tuple(names) => {
                            for n in names {
                                *self.assign_count.entry(n.clone()).or_insert(0) += 1;
                                self.disqualified.insert(n.clone());
                            }
                        }
                        AssignTarget::Multi(targets) => {
                            for t in targets {
                                if let ExprKind::Ident(n) = &t.kind {
                                    *self.assign_count.entry(n.clone()).or_insert(0) += 1;
                                    self.disqualified.insert(n.clone());
                                } else {
                                    if let Some(root) = expr_root_name(t) {
                                        self.disqualified.insert(root.to_string());
                                    }
                                    self.scan_expr(t);
                                }
                            }
                        }
                        AssignTarget::StructFields(fields) => {
                            for (_, binding) in fields {
                                if binding != "_" {
                                    *self.assign_count.entry(binding.clone()).or_insert(0) += 1;
                                    self.disqualified.insert(binding.clone());
                                }
                            }
                        }
                    }
                }
                StmtKind::Expr(e) => self.scan_expr(e),
                StmtKind::Return { value, guard } => {
                    if let Some(g) = guard {
                        self.scan_guard(g);
                    }
                    if let Some(v) = value {
                        self.scan_expr(v);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(g) = guard {
                        self.scan_guard(g);
                    }
                }
                StmtKind::While { cond, body, .. } => {
                    self.scan_expr(cond);
                    self.scan_stmts(body, true);
                }
                StmtKind::For {
                    pattern,
                    iter,
                    body,
                } => {
                    self.scan_pattern(pattern);
                    self.scan_expr(iter);
                    self.scan_stmts(body, true);
                }
                StmtKind::Defer(body) => self.scan_stmts(body, true),
                StmtKind::Proof(_) => {}
            }
        }
    }

    fn scan_guard(&mut self, g: &PostfixGuard) {
        match g {
            PostfixGuard::If(e) | PostfixGuard::Unless(e) => self.scan_expr(e),
        }
    }

    fn scan_pattern(&mut self, pat: &Pattern) {
        match pat {
            Pattern::Ident(n) => {
                self.disqualified.insert(n.clone());
            }
            Pattern::Tuple(ps) => {
                for p in ps {
                    self.scan_pattern(p);
                }
            }
            Pattern::Variant { args, .. } => {
                for p in args {
                    self.scan_pattern(p);
                }
            }
            Pattern::Wildcard => {}
            Pattern::Literal(e) => self.scan_expr(e),
            Pattern::Range { start, end, .. } => {
                self.scan_expr(start);
                self.scan_expr(end);
            }
            Pattern::Or(ps) => {
                for p in ps {
                    self.scan_pattern(p);
                }
            }
        }
    }

    fn scan_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Unary { op, expr } => {
                if matches!(op, UnaryOp::Mut | UnaryOp::Take) {
                    if let Some(root) = expr_root_name(expr) {
                        self.disqualified.insert(root.to_string());
                    }
                }
                self.scan_expr(expr);
            }
            ExprKind::Binary { left, right, .. } => {
                self.scan_expr(left);
                self.scan_expr(right);
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if field.ends_with('!') {
                    if let Some(root) = expr_root_name(base) {
                        self.disqualified.insert(root.to_string());
                    }
                }
                self.scan_expr(base);
            }
            ExprKind::Path { base, .. } => self.scan_expr(base),
            ExprKind::Index { base, index } => {
                self.scan_expr(base);
                self.scan_expr(index);
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                // H8: Taking the address of a variable (`Mem.addr_of(x)`) disqualifies it
                // from single-assign constant propagation so volatile writes aren't dropped!
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if matches!(&base.kind, ExprKind::Ident(b) if b == "Mem")
                        && field == "addr_of"
                    {
                        for a in args {
                            if let Some(root) = expr_root_name(&a.value) {
                                self.disqualified.insert(root.to_string());
                            }
                        }
                    }
                }
                self.scan_expr(callee);
                for a in args {
                    self.scan_expr(&a.value);
                }
                if let Some(blk) = block {
                    for p in &blk.params {
                        self.disqualified.insert(p.clone());
                    }
                    self.scan_stmts(&blk.body, true);
                }
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
                for e in es {
                    self.scan_expr(e);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.scan_expr(e);
                    }
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.scan_expr(s);
                }
                if let Some(e) = end {
                    self.scan_expr(e);
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                match cond.as_ref() {
                    IfCond::Expr(e) => self.scan_expr(e),
                    IfCond::Binding { pattern, value } => {
                        self.scan_pattern(pattern);
                        self.scan_expr(value);
                    }
                }
                self.scan_stmts(then_branch, true);
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) => self.scan_expr(e),
                        IfCond::Binding { pattern, value } => {
                            self.scan_pattern(pattern);
                            self.scan_expr(value);
                        }
                    }
                    self.scan_stmts(b, true);
                }
                if let Some(eb) = else_branch {
                    self.scan_stmts(eb, true);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.scan_expr(scrutinee);
                for arm in arms {
                    self.scan_pattern(&arm.pattern);
                    self.scan_stmts(&arm.body, true);
                }
            }
            ExprKind::OrControl { expr, fallback } => {
                self.scan_expr(expr);
                match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => self.scan_expr(e),
                    OrFallback::Block(stmts) => self.scan_stmts(stmts, true),
                    OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
                }
            }
            ExprKind::Lambda {
                params,
                body,
                block_body,
                ..
            } => {
                for p in params {
                    self.disqualified.insert(p.clone());
                }
                self.scan_expr(body);
                if let Some(stmts) = block_body {
                    self.scan_stmts(stmts, true);
                }
            }
            ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
                self.scan_stmts(body, true)
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    self.scan_stmts(&arm.body, true);
                }
                self.scan_stmts(fallback, true);
            }
            ExprKind::Forall { var, domain, body } => {
                self.disqualified.insert(var.clone());
                self.scan_expr(domain);
                self.scan_expr(body);
            }
            ExprKind::StructUpdate { base, updates } => {
                self.scan_expr(base);
                for (_, v) in updates {
                    self.scan_expr(v);
                }
            }
            ExprKind::MapLit(entries) => {
                for (k, v) in entries {
                    self.scan_expr(k);
                    self.scan_expr(v);
                }
            }
            ExprKind::Yield(args) => {
                for a in args {
                    self.scan_expr(a);
                }
            }
            ExprKind::Spread(inner) => self.scan_expr(inner),
            _ => {}
        }
    }
}

fn expr_root_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Ident(n) => Some(n.as_str()),
        ExprKind::Unary {
            op: UnaryOp::Mut | UnaryOp::Take,
            expr,
        } => expr_root_name(expr),
        ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => expr_root_name(base),
        _ => None,
    }
}

fn is_propagatable_const(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::BoolLit(_)) || extract_int_const(expr).is_some()
}

fn typed_let_matches_const(ty: &TypeExpr, expr: &Expr, aliases: &HashMap<String, Ty>) -> bool {
    let rty = resolve_param_ty(ty, aliases);
    match &expr.kind {
        ExprKind::BoolLit(_) => matches!(rty.base_ty(), Ty::Bool),
        _ => {
            if let (Some(ic), Some(expected_suf)) =
                (extract_int_const(expr), IntSuffix::from_ty(&rty))
            {
                common_suffix(ic.suffix(), expected_suf).is_some()
            } else {
                false
            }
        }
    }
}

fn propagate_single_assign_consts(
    stmts: &mut [Stmt],
    params: &[Param],
    old_vars: &HashSet<String>,
    aliases: &HashMap<String, Ty>,
    stats: &mut OptStats,
) {
    let mut scan = AssignScan {
        assign_count: HashMap::new(),
        disqualified: old_vars.clone(),
    };
    for p in params {
        if let Param::Regular { name, .. } = p {
            scan.disqualified.insert(name.clone());
        }
    }
    scan.scan_stmts(stmts, false);

    let mut env: HashMap<String, Expr> = HashMap::new();
    for stmt in stmts.iter_mut() {
        // First propagate known constants into expressions inside this statement.
        if !env.is_empty() {
            subst_consts_in_stmt(stmt, &env, stats);
        }

        // Then record a new single-assignment constant binding if eligible.
        match &stmt.kind {
            StmtKind::TypedLet { name, ty, value } => {
                if scan.assign_count.get(name) == Some(&1)
                    && !scan.disqualified.contains(name)
                    && is_propagatable_const(value)
                    && typed_let_matches_const(ty, value, aliases)
                {
                    env.insert(name.clone(), value.clone());
                }
            }
            StmtKind::Assign {
                target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(name), .. }),
                op: AssignOp::Assign,
                value,
            } if scan.assign_count.get(name) == Some(&1)
                && !scan.disqualified.contains(name)
                && is_propagatable_const(value) =>
            {
                env.insert(name.clone(), value.clone());
            }
            _ => {}
        }
    }
}

fn subst_consts_in_stmt(stmt: &mut Stmt, env: &HashMap<String, Expr>, stats: &mut OptStats) {
    match &mut stmt.kind {
        StmtKind::Expr(e) => subst_consts_in_expr(e, env, stats),
        StmtKind::TypedLet { value, .. } => subst_consts_in_expr(value, env, stats),
        StmtKind::Assign { target, value, .. } => {
            subst_consts_in_expr(value, env, stats);
            match target {
                AssignTarget::Expr(lhs) => {
                    if let ExprKind::Index { index, .. } = &mut lhs.kind {
                        subst_consts_in_expr(index, env, stats);
                    }
                }
                AssignTarget::Multi(targets) => {
                    for t in targets {
                        if let ExprKind::Index { index, .. } = &mut t.kind {
                            subst_consts_in_expr(index, env, stats);
                        }
                    }
                }
                AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
            }
        }
        StmtKind::Return { value, guard } => {
            if let Some(v) = value {
                subst_consts_in_expr(v, env, stats);
            }
            if let Some(g) = guard {
                match g {
                    PostfixGuard::If(e) | PostfixGuard::Unless(e) => {
                        subst_consts_in_expr(e, env, stats)
                    }
                }
            }
        }
        StmtKind::Break { guard } | StmtKind::Next { guard } => {
            if let Some(g) = guard {
                match g {
                    PostfixGuard::If(e) | PostfixGuard::Unless(e) => {
                        subst_consts_in_expr(e, env, stats)
                    }
                }
            }
        }
        StmtKind::While { cond, body, .. } => {
            subst_consts_in_expr(cond, env, stats);
            for s in body {
                subst_consts_in_stmt(s, env, stats);
            }
        }
        StmtKind::For {
            pattern,
            iter,
            body,
        } => {
            subst_consts_in_expr(iter, env, stats);
            let mut inner_env = env.clone();
            remove_pattern_bindings(pattern, &mut inner_env);
            if !inner_env.is_empty() {
                for s in body {
                    subst_consts_in_stmt(s, &inner_env, stats);
                }
            }
        }
        StmtKind::Defer(body) => {
            for s in body {
                subst_consts_in_stmt(s, env, stats);
            }
        }
        StmtKind::Proof(_) => {}
    }
}

fn subst_consts_in_expr(expr: &mut Expr, env: &HashMap<String, Expr>, stats: &mut OptStats) {
    match &mut expr.kind {
        ExprKind::Ident(n) => {
            if let Some(val) = env.get(n) {
                let sp = expr.span;
                *expr = val.clone();
                expr.span = sp;
                stats.consts_propagated += 1;
            }
        }
        ExprKind::Unary { op, expr: inner } => {
            if !matches!(op, UnaryOp::Mut | UnaryOp::Take) {
                subst_consts_in_expr(inner, env, stats);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            subst_consts_in_expr(left, env, stats);
            subst_consts_in_expr(right, env, stats);
        }
        ExprKind::Index { base, index } => {
            subst_consts_in_expr(base, env, stats);
            subst_consts_in_expr(index, env, stats);
        }
        ExprKind::FieldAccess { base, .. } => {
            subst_consts_in_expr(base, env, stats);
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            if !matches!(callee.kind, ExprKind::Ident(_)) {
                subst_consts_in_expr(callee, env, stats);
            }
            for a in args {
                subst_consts_in_expr(&mut a.value, env, stats);
            }
            if let Some(blk) = block {
                let mut inner_env = env.clone();
                for p in &blk.params {
                    inner_env.remove(p);
                }
                for s in &mut blk.body {
                    subst_consts_in_stmt(s, &inner_env, stats);
                }
            }
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
            for e in es {
                subst_consts_in_expr(e, env, stats);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    subst_consts_in_expr(e, env, stats);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                subst_consts_in_expr(s, env, stats);
            }
            if let Some(e) = end {
                subst_consts_in_expr(e, env, stats);
            }
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let mut then_env = env.clone();
            match cond.as_mut() {
                IfCond::Expr(e) => {
                    subst_consts_in_expr(e, env, stats);
                }
                IfCond::Binding { pattern, value } => {
                    subst_consts_in_expr(value, env, stats);
                    remove_pattern_bindings(pattern, &mut then_env);
                }
            }
            for s in then_branch {
                subst_consts_in_stmt(s, &then_env, stats);
            }
            for (c, b) in elsifs {
                let mut e_env = env.clone();
                match c {
                    IfCond::Expr(e) => {
                        subst_consts_in_expr(e, env, stats);
                    }
                    IfCond::Binding { pattern, value } => {
                        subst_consts_in_expr(value, env, stats);
                        remove_pattern_bindings(pattern, &mut e_env);
                    }
                }
                for s in b {
                    subst_consts_in_stmt(s, &e_env, stats);
                }
            }
            if let Some(eb) = else_branch {
                for s in eb {
                    subst_consts_in_stmt(s, env, stats);
                }
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            subst_consts_in_expr(scrutinee, env, stats);
            for arm in arms {
                subst_consts_in_pattern(&mut arm.pattern, env, stats);
                let mut inner_env = env.clone();
                remove_pattern_bindings(&arm.pattern, &mut inner_env);
                for s in &mut arm.body {
                    subst_consts_in_stmt(s, &inner_env, stats);
                }
            }
        }
        ExprKind::OrControl { expr: inner, fallback } => {
            subst_consts_in_expr(inner, env, stats);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    subst_consts_in_expr(e, env, stats);
                }
                OrFallback::Block(stmts) => {
                    for s in stmts {
                        subst_consts_in_stmt(s, env, stats);
                    }
                }
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
            }
        }
        ExprKind::Lambda {
            params,
            body,
            block_body,
            ..
        } => {
            let mut inner_env = env.clone();
            for p in params {
                inner_env.remove(p);
            }
            subst_consts_in_expr(body, &inner_env, stats);
            if let Some(stmts) = block_body {
                for s in stmts {
                    subst_consts_in_stmt(s, &inner_env, stats);
                }
            }
        }
        ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
            for s in body {
                subst_consts_in_stmt(s, env, stats);
            }
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                for s in &mut arm.body {
                    subst_consts_in_stmt(s, env, stats);
                }
            }
            for s in fallback {
                subst_consts_in_stmt(s, env, stats);
            }
        }
        ExprKind::Forall { var, domain, body } => {
            subst_consts_in_expr(domain, env, stats);
            let mut inner_env = env.clone();
            inner_env.remove(var);
            subst_consts_in_expr(body, &inner_env, stats);
        }
        ExprKind::StructUpdate { base, updates } => {
            subst_consts_in_expr(base, env, stats);
            for (_, v) in updates {
                subst_consts_in_expr(v, env, stats);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                subst_consts_in_expr(k, env, stats);
                subst_consts_in_expr(v, env, stats);
            }
        }
        ExprKind::Yield(args) => {
            for a in args {
                subst_consts_in_expr(a, env, stats);
            }
        }
        ExprKind::Spread(inner) => {
            subst_consts_in_expr(inner, env, stats);
        }
        _ => {}
    }
}

fn subst_consts_in_pattern(pat: &mut Pattern, env: &HashMap<String, Expr>, stats: &mut OptStats) {
    match pat {
        Pattern::Literal(e) => subst_consts_in_expr(e, env, stats),
        Pattern::Range { start, end, .. } => {
            subst_consts_in_expr(start, env, stats);
            subst_consts_in_expr(end, env, stats);
        }
        Pattern::Or(ps) | Pattern::Tuple(ps) => {
            for p in ps {
                subst_consts_in_pattern(p, env, stats);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                subst_consts_in_pattern(a, env, stats);
            }
        }
        Pattern::Wildcard | Pattern::Ident(_) => {}
    }
}

// ==================== Pass B/C/D: Folding, Algebraic Simp, Dead Branch, Unreachable Stmts ====================

fn optimize_stmts(
    stmts: &mut Vec<Stmt>,
    const_env: &HashMap<String, ConstValue>,
    shadowed: &HashSet<String>,
    local_types: &HashMap<String, Ty>,
    block_is_void: bool,
    stats: &mut OptStats,
) {
    let mut new_stmts: Vec<Stmt> = Vec::with_capacity(stmts.len());
    let total = stmts.len();
    let mut idx = 0usize;

    let mut iter = std::mem::take(stmts).into_iter();
    while let Some(mut stmt) = iter.next() {
        let is_last = idx + 1 == total;
        idx += 1;

        match &mut stmt.kind {
            StmtKind::Proof(_) => {
                stats.dead_stmts_removed += 1;
                continue;
            }
            StmtKind::Expr(e) => {
                fold_expr(e, const_env, shadowed, local_types, stats);

                // Dead `if false ... end` with no else branch when it's not needed as a value.
                if let ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                } = &mut e.kind
                {
                    if elsifs.is_empty() && else_branch.is_none() {
                        if let IfCond::Expr(Expr {
                            kind: ExprKind::BoolLit(false),
                            ..
                        }) = cond.as_ref()
                        {
                            if !is_last || block_is_void {
                                stats.dead_branches_removed += 1;
                                continue;
                            }
                        }
                        if let IfCond::Expr(Expr {
                            kind: ExprKind::BoolLit(true),
                            ..
                        }) = cond.as_ref()
                        {
                            // Only splice if taken branch has NO local bindings (preserves RAII drop scopes).
                            if !stmts_introduce_bindings(then_branch) {
                                let taken = std::mem::take(then_branch);
                                stats.dead_branches_removed += 1;
                                for ts in taken {
                                    let is_term = is_unconditional_terminator(&ts);
                                    new_stmts.push(ts);
                                    if is_term {
                                        let remaining = iter.count();
                                        stats.dead_stmts_removed += remaining;
                                        *stmts = new_stmts;
                                        return;
                                    }
                                }
                                continue;
                            }
                        }
                    }
                }
            }
            StmtKind::TypedLet { value, .. } => {
                fold_expr(value, const_env, shadowed, local_types, stats);
            }
            StmtKind::Assign { target, value, .. } => {
                fold_expr(value, const_env, shadowed, local_types, stats);
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let ExprKind::Index { index, .. } = &mut lhs.kind {
                            fold_expr(index, const_env, shadowed, local_types, stats);
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            if let ExprKind::Index { index, .. } = &mut t.kind {
                                fold_expr(index, const_env, shadowed, local_types, stats);
                            }
                        }
                    }
                    AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    fold_expr(v, const_env, shadowed, local_types, stats);
                }
                if simplify_guard(guard, const_env, shadowed, local_types, stats) {
                    // Guard proved false -> remove entire statement.
                    continue;
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if simplify_guard(guard, const_env, shadowed, local_types, stats) {
                    continue;
                }
            }
            StmtKind::While { cond, body, .. } => {
                fold_expr(cond, const_env, shadowed, local_types, stats);
                if matches!(cond.kind, ExprKind::BoolLit(false)) {
                    stats.dead_branches_removed += 1;
                    continue;
                }
                optimize_stmts(body, const_env, shadowed, local_types, true, stats);
            }
            StmtKind::Defer(body) => {
                optimize_stmts(body, const_env, shadowed, local_types, true, stats);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                fold_expr(iter, const_env, shadowed, local_types, stats);
                let mut inner_shadow = shadowed.clone();
                let mut inner_types = local_types.clone();
                collect_pattern_bindings(pattern, &mut inner_shadow);
                remove_pattern_types(pattern, &mut inner_types);
                optimize_stmts(body, const_env, &inner_shadow, &inner_types, true, stats);
            }
        }

        let is_term = is_unconditional_terminator(&stmt);
        new_stmts.push(stmt);
        if is_term {
            let remaining = iter.count();
            stats.dead_stmts_removed += remaining;
            break;
        }
    }

    *stmts = new_stmts;
}

/// Returns `true` if the guarded statement is dead and should be removed.
fn simplify_guard(
    guard: &mut Option<PostfixGuard>,
    const_env: &HashMap<String, ConstValue>,
    shadowed: &HashSet<String>,
    local_types: &HashMap<String, Ty>,
    stats: &mut OptStats,
) -> bool {
    let Some(g) = guard.as_mut() else {
        return false;
    };
    let always_taken = match g {
        PostfixGuard::If(e) => {
            fold_expr(e, const_env, shadowed, local_types, stats);
            match e.kind {
                ExprKind::BoolLit(true) => Some(true),
                ExprKind::BoolLit(false) => Some(false),
                _ => None,
            }
        }
        PostfixGuard::Unless(e) => {
            fold_expr(e, const_env, shadowed, local_types, stats);
            match e.kind {
                ExprKind::BoolLit(false) => Some(true),
                ExprKind::BoolLit(true) => Some(false),
                _ => None,
            }
        }
    };
    match always_taken {
        Some(true) => {
            *guard = None;
            stats.dead_branches_removed += 1;
            false
        }
        Some(false) => {
            stats.dead_branches_removed += 1;
            true
        }
        None => false,
    }
}

fn is_unconditional_terminator(stmt: &Stmt) -> bool {
    matches!(
        stmt.kind,
        StmtKind::Return { guard: None, .. }
            | StmtKind::Break { guard: None }
            | StmtKind::Next { guard: None }
    )
}

fn stmts_introduce_bindings(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| {
        matches!(
            s.kind,
            StmtKind::TypedLet { .. }
                | StmtKind::Assign {
                    op: AssignOp::Assign,
                    ..
                }
                | StmtKind::Defer(_)
        )
    })
}

fn is_proven_bool(expr: &Expr, local_types: &HashMap<String, Ty>) -> bool {
    match &expr.kind {
        ExprKind::BoolLit(_) => true,
        ExprKind::Unary {
            op: UnaryOp::Not, ..
        } => true,
        ExprKind::Binary { op, .. } => matches!(
            op,
            BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::In
                | BinOp::And
                | BinOp::Or
                | BinOp::Implies
        ),
        ExprKind::Ident(n) => local_types
            .get(n)
            .is_some_and(|t| matches!(t.base_ty(), Ty::Bool)),
        _ => false,
    }
}

fn known_int_suffix(expr: &Expr, local_types: &HashMap<String, Ty>) -> Option<IntSuffix> {
    if let Some(ic) = extract_int_const(expr) {
        return Some(ic.suffix());
    }
    match &expr.kind {
        ExprKind::Ident(n) => local_types.get(n).and_then(IntSuffix::from_ty),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            expr,
        } => known_int_suffix(expr, local_types),
        ExprKind::Binary { op, left, right } => {
            if matches!(
                op,
                BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::Div
                    | BinOp::Rem
                    | BinOp::BitAnd
                    | BinOp::BitOr
                    | BinOp::BitXor
                    | BinOp::Shl
                    | BinOp::Shr
            ) {
                let ls = known_int_suffix(left, local_types)?;
                let rs = known_int_suffix(right, local_types)?;
                if matches!(op, BinOp::Shl | BinOp::Shr) {
                    Some(ls)
                } else {
                    common_suffix(ls, rs)
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

fn is_pure_side_effect_free_expr(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::BoolLit(_)
        | ExprKind::Nil
        | ExprKind::Symbol(_)
        | ExprKind::Ident(_)
        | ExprKind::FieldRef(_) => true,
        ExprKind::Unary { op, expr } => {
            matches!(op, UnaryOp::Not | UnaryOp::Neg) && is_pure_side_effect_free_expr(expr)
        }
        ExprKind::Binary { op, left, right } => {
            // Avoid eliminating potential div-by-zero traps or custom `in` calls.
            !matches!(op, BinOp::Div | BinOp::Rem | BinOp::In)
                && is_pure_side_effect_free_expr(left)
                && is_pure_side_effect_free_expr(right)
        }
        _ => false,
    }
}

fn fold_expr(
    expr: &mut Expr,
    const_env: &HashMap<String, ConstValue>,
    shadowed: &HashSet<String>,
    local_types: &HashMap<String, Ty>,
    stats: &mut OptStats,
) {
    let span = expr.span;

    match &mut expr.kind {
        ExprKind::Ident(name) => {
            if !shadowed.contains(name) {
                if let Some(cv) = const_env.get(name) {
                    if let Some(rep) = cv.to_expr(span) {
                        *expr = rep;
                        stats.constants_folded += 1;
                    }
                }
            }
        }
        ExprKind::Unary { op, expr: inner } => {
            if !matches!(op, UnaryOp::Mut | UnaryOp::Take) {
                fold_expr(inner, const_env, shadowed, local_types, stats);
            }
            match *op {
                UnaryOp::Not => {
                    if let ExprKind::BoolLit(b) = inner.kind {
                        *expr = Expr {
                            kind: ExprKind::BoolLit(!b),
                            span,
                        };
                        stats.constants_folded += 1;
                    } else if let ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr: double_inner,
                    } = &mut inner.kind
                    {
                        if is_proven_bool(double_inner, local_types) {
                            let rep = (**double_inner).clone();
                            *expr = rep;
                            stats.algebraic_simplifications += 1;
                        }
                    }
                }
                UnaryOp::Neg => {
                    // `--e -> e` when e is a known signed int (and not `-i64::MIN`).
                    if let ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr: double_inner,
                    } = &inner.kind
                    {
                        if known_int_suffix(double_inner, local_types)
                            .is_some_and(|s| !s.is_unsigned())
                        {
                            let rep = (**double_inner).clone();
                            *expr = rep;
                            stats.algebraic_simplifications += 1;
                        }
                    } else if let Some(IntConst::Signed(0, suf)) = extract_int_const(inner) {
                        if let Some(rep) = IntConst::Signed(0, suf).to_expr(span) {
                            *expr = rep;
                            stats.constants_folded += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        ExprKind::Binary { op, left, right } => {
            let op = *op;
            fold_expr(left, const_env, shadowed, local_types, stats);
            fold_expr(right, const_env, shadowed, local_types, stats);

            // 1. BoolLit constant folding
            if let (ExprKind::BoolLit(a), ExprKind::BoolLit(b)) = (&left.kind, &right.kind) {
                let folded = match op {
                    BinOp::And => Some(*a && *b),
                    BinOp::Or => Some(*a || *b),
                    BinOp::Eq => Some(*a == *b),
                    BinOp::Ne => Some(*a != *b),
                    BinOp::Implies => Some(!*a || *b),
                    _ => None,
                };
                if let Some(res) = folded {
                    *expr = Expr {
                        kind: ExprKind::BoolLit(res),
                        span,
                    };
                    stats.constants_folded += 1;
                    return;
                }
            }

            // 2. IntLit constant folding (preserving suffix, negative -> UnaryOp::Neg!)
            if let (Some(lc), Some(rc)) = (extract_int_const(left), extract_int_const(right)) {
                if let Some(folded) = eval_int_binop(op, lc, rc, span) {
                    *expr = folded;
                    stats.constants_folded += 1;
                    return;
                }
            }

            // 3. StringLit constant folding
            if let (ExprKind::StringLit(a), ExprKind::StringLit(b)) = (&left.kind, &right.kind) {
                match op {
                    BinOp::Add => {
                        *expr = Expr {
                            kind: ExprKind::StringLit(format!("{a}{b}")),
                            span,
                        };
                        stats.constants_folded += 1;
                        return;
                    }
                    BinOp::Eq => {
                        *expr = Expr {
                            kind: ExprKind::BoolLit(a == b),
                            span,
                        };
                        stats.constants_folded += 1;
                        return;
                    }
                    BinOp::Ne => {
                        *expr = Expr {
                            kind: ExprKind::BoolLit(a != b),
                            span,
                        };
                        stats.constants_folded += 1;
                        return;
                    }
                    _ => {}
                }
            }

            // 4. Boolean short-circuit & identity algebraic simplifications
            match op {
                BinOp::And => {
                    if let ExprKind::BoolLit(b) = left.kind {
                        *expr = if b {
                            (**right).clone()
                        } else {
                            Expr {
                                kind: ExprKind::BoolLit(false),
                                span,
                            }
                        };
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                    if matches!(right.kind, ExprKind::BoolLit(true))
                        && is_proven_bool(left, local_types)
                    {
                        *expr = (**left).clone();
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                }
                BinOp::Or => {
                    if let ExprKind::BoolLit(b) = left.kind {
                        *expr = if b {
                            Expr {
                                kind: ExprKind::BoolLit(true),
                                span,
                            }
                        } else {
                            (**right).clone()
                        };
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                    if matches!(right.kind, ExprKind::BoolLit(false))
                        && is_proven_bool(left, local_types)
                    {
                        *expr = (**left).clone();
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                }
                BinOp::Implies => {
                    if let ExprKind::BoolLit(b) = left.kind {
                        *expr = if b {
                            (**right).clone()
                        } else {
                            Expr {
                                kind: ExprKind::BoolLit(true),
                                span,
                            }
                        };
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                }
                BinOp::Eq => {
                    if matches!(right.kind, ExprKind::BoolLit(true))
                        && is_proven_bool(left, local_types)
                    {
                        *expr = (**left).clone();
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                    if matches!(left.kind, ExprKind::BoolLit(true))
                        && is_proven_bool(right, local_types)
                    {
                        *expr = (**right).clone();
                        stats.algebraic_simplifications += 1;
                        return;
                    }
                }
                _ => {}
            }

            // 5. Safe integer algebraic identities (ONLY when operand is known int of matching width!)
            if let Some(rc) = extract_int_const(right) {
                if let Some(lsuf) = known_int_suffix(left, local_types) {
                    let suf_ok = matches!(op, BinOp::Shl | BinOp::Shr)
                        || common_suffix(lsuf, rc.suffix()).is_some();
                    if suf_ok {
                        match op {
                            BinOp::Add | BinOp::Sub | BinOp::BitOr | BinOp::BitXor
                            | BinOp::Shl | BinOp::Shr
                                if rc.is_zero() =>
                            {
                                *expr = (**left).clone();
                                stats.algebraic_simplifications += 1;
                                return;
                            }
                            BinOp::Mul | BinOp::Div if rc.is_one() => {
                                *expr = (**left).clone();
                                stats.algebraic_simplifications += 1;
                                return;
                            }
                            BinOp::Mul | BinOp::BitAnd
                                if rc.is_zero() && is_pure_side_effect_free_expr(left) =>
                            {
                                let zero = if lsuf.is_unsigned() {
                                    IntConst::Unsigned(0, lsuf)
                                } else {
                                    IntConst::Signed(0, lsuf)
                                };
                                if let Some(zexpr) = zero.to_expr(span) {
                                    *expr = zexpr;
                                    stats.algebraic_simplifications += 1;
                                    return;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            if let Some(lc) = extract_int_const(left) {
                if let Some(rsuf) = known_int_suffix(right, local_types) {
                    if common_suffix(lc.suffix(), rsuf).is_some() {
                        match op {
                            BinOp::Add | BinOp::BitOr | BinOp::BitXor if lc.is_zero() => {
                                *expr = (**right).clone();
                                stats.algebraic_simplifications += 1;
                            }
                            BinOp::Mul if lc.is_one() => {
                                *expr = (**right).clone();
                                stats.algebraic_simplifications += 1;
                            }
                            BinOp::Mul | BinOp::BitAnd
                                if lc.is_zero() && is_pure_side_effect_free_expr(right) =>
                            {
                                let zero = if rsuf.is_unsigned() {
                                    IntConst::Unsigned(0, rsuf)
                                } else {
                                    IntConst::Signed(0, rsuf)
                                };
                                if let Some(zexpr) = zero.to_expr(span) {
                                    *expr = zexpr;
                                    stats.algebraic_simplifications += 1;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let mut then_shadow = shadowed.clone();
            let mut then_types = local_types.clone();
            match cond.as_mut() {
                IfCond::Expr(c) => {
                    fold_expr(c, const_env, shadowed, local_types, stats);
                }
                IfCond::Binding { pattern, value: c } => {
                    fold_expr(c, const_env, shadowed, local_types, stats);
                    collect_pattern_bindings(pattern, &mut then_shadow);
                    remove_pattern_types(pattern, &mut then_types);
                }
            }
            optimize_stmts(
                then_branch,
                const_env,
                &then_shadow,
                &then_types,
                false,
                stats,
            );
            for (c, b) in elsifs.iter_mut() {
                let mut e_shadow = shadowed.clone();
                let mut e_types = local_types.clone();
                match c {
                    IfCond::Expr(e) => {
                        fold_expr(e, const_env, shadowed, local_types, stats);
                    }
                    IfCond::Binding { pattern, value: e } => {
                        fold_expr(e, const_env, shadowed, local_types, stats);
                        collect_pattern_bindings(pattern, &mut e_shadow);
                        remove_pattern_types(pattern, &mut e_types);
                    }
                }
                optimize_stmts(b, const_env, &e_shadow, &e_types, false, stats);
            }
            if let Some(eb) = else_branch.as_mut() {
                optimize_stmts(eb, const_env, shadowed, local_types, false, stats);
            }

            // Prune dead `elsif false` branches and promote `elsif true` to `else_branch`.
            let mut pruned_elsifs = Vec::with_capacity(elsifs.len());
            let mut hit_elsif_true = false;
            for (c, b) in std::mem::take(elsifs) {
                if hit_elsif_true {
                    stats.dead_branches_removed += 1;
                    continue;
                }
                match &c {
                    IfCond::Expr(Expr {
                        kind: ExprKind::BoolLit(false),
                        ..
                    }) => {
                        stats.dead_branches_removed += 1;
                    }
                    IfCond::Expr(Expr {
                        kind: ExprKind::BoolLit(true),
                        ..
                    }) => {
                        hit_elsif_true = true;
                        if else_branch.is_some() {
                            stats.dead_branches_removed += 1;
                        }
                        *else_branch = Some(b);
                    }
                    _ => pruned_elsifs.push((c, b)),
                }
            }
            *elsifs = pruned_elsifs;

            // Simplify top-level `if true` / `if false` (ONLY IfCond::Expr(BoolLit(_))).
            loop {
                let cond_bool = match cond.as_ref() {
                    IfCond::Expr(Expr {
                        kind: ExprKind::BoolLit(b),
                        ..
                    }) => Some(*b),
                    _ => None,
                };
                match cond_bool {
                    Some(true) => {
                        let dead = elsifs.len() + usize::from(else_branch.is_some());
                        if dead > 0 {
                            elsifs.clear();
                            *else_branch = None;
                            stats.dead_branches_removed += dead;
                        }
                        if then_branch.len() == 1 {
                            if let StmtKind::Expr(single) = &then_branch[0].kind {
                                let rep = single.clone();
                                *expr = rep;
                                return;
                            }
                        }
                        break;
                    }
                    Some(false) => {
                        stats.dead_branches_removed += 1;
                        if !elsifs.is_empty() {
                            let (next_c, next_b) = elsifs.remove(0);
                            **cond = next_c;
                            *then_branch = next_b;
                            continue;
                        }
                        if let Some(eb) = else_branch.take() {
                            if eb.len() == 1 {
                                if let StmtKind::Expr(single) = &eb[0].kind {
                                    let rep = single.clone();
                                    *expr = rep;
                                    return;
                                }
                            }
                            **cond = IfCond::Expr(Expr {
                                kind: ExprKind::BoolLit(true),
                                span,
                            });
                            *then_branch = eb;
                        } else {
                            then_branch.clear();
                        }
                        break;
                    }
                    None => break,
                }
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            fold_expr(scrutinee, const_env, shadowed, local_types, stats);
            for arm in arms {
                fold_pattern(&mut arm.pattern, const_env, shadowed, local_types, stats);
                let mut inner_shadow = shadowed.clone();
                let mut inner_types = local_types.clone();
                collect_pattern_bindings(&arm.pattern, &mut inner_shadow);
                remove_pattern_types(&arm.pattern, &mut inner_types);
                optimize_stmts(
                    &mut arm.body,
                    const_env,
                    &inner_shadow,
                    &inner_types,
                    false,
                    stats,
                );
            }
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            if !matches!(callee.kind, ExprKind::Ident(_)) {
                fold_expr(callee, const_env, shadowed, local_types, stats);
            }
            for a in args {
                fold_expr(&mut a.value, const_env, shadowed, local_types, stats);
            }
            if let Some(blk) = block {
                let mut inner_shadow = shadowed.clone();
                let mut inner_types = local_types.clone();
                for p in &blk.params {
                    inner_shadow.insert(p.clone());
                    inner_types.remove(p);
                }
                optimize_stmts(
                    &mut blk.body,
                    const_env,
                    &inner_shadow,
                    &inner_types,
                    false,
                    stats,
                );
            }
        }
        ExprKind::Index { base, index } => {
            fold_expr(base, const_env, shadowed, local_types, stats);
            fold_expr(index, const_env, shadowed, local_types, stats);
        }
        ExprKind::FieldAccess { base, .. } => {
            if !matches!(&base.kind, ExprKind::Ident(n) if !const_env.contains_key(n)) {
                fold_expr(base, const_env, shadowed, local_types, stats);
            }
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
            for e in es {
                fold_expr(e, const_env, shadowed, local_types, stats);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    fold_expr(e, const_env, shadowed, local_types, stats);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                fold_expr(s, const_env, shadowed, local_types, stats);
            }
            if let Some(e) = end {
                fold_expr(e, const_env, shadowed, local_types, stats);
            }
        }
        ExprKind::OrControl { expr: inner, fallback } => {
            fold_expr(inner, const_env, shadowed, local_types, stats);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    fold_expr(e, const_env, shadowed, local_types, stats);
                }
                OrFallback::Block(stmts) => {
                    optimize_stmts(stmts, const_env, shadowed, local_types, false, stats);
                }
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
            }
        }
        ExprKind::Lambda {
            params,
            body,
            block_body,
            ..
        } => {
            let mut inner_shadow = shadowed.clone();
            let mut inner_types = local_types.clone();
            for p in params {
                inner_shadow.insert(p.clone());
                inner_types.remove(p);
            }
            fold_expr(body, const_env, &inner_shadow, &inner_types, stats);
            if let Some(stmts) = block_body {
                optimize_stmts(stmts, const_env, &inner_shadow, &inner_types, false, stats);
            }
        }
        ExprKind::TrustedBlock { body, .. } => {
            optimize_stmts(body, const_env, shadowed, local_types, false, stats);
        }
        ExprKind::SaturatingBlock { body } => {
            // Do not wrap-fold arithmetic inside saturating blocks with non-saturating folder.
            let empty = HashMap::new();
            optimize_stmts(body, &empty, shadowed, local_types, false, stats);
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                optimize_stmts(&mut arm.body, const_env, shadowed, local_types, false, stats);
            }
            optimize_stmts(fallback, const_env, shadowed, local_types, false, stats);
        }
        ExprKind::Forall { var, domain, body } => {
            fold_expr(domain, const_env, shadowed, local_types, stats);
            let mut inner_shadow = shadowed.clone();
            let mut inner_types = local_types.clone();
            inner_shadow.insert(var.clone());
            inner_types.remove(var);
            fold_expr(body, const_env, &inner_shadow, &inner_types, stats);
        }
        ExprKind::StructUpdate { base, updates } => {
            fold_expr(base, const_env, shadowed, local_types, stats);
            for (_, v) in updates {
                fold_expr(v, const_env, shadowed, local_types, stats);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                fold_expr(k, const_env, shadowed, local_types, stats);
                fold_expr(v, const_env, shadowed, local_types, stats);
            }
        }
        ExprKind::Yield(args) => {
            for a in args {
                fold_expr(a, const_env, shadowed, local_types, stats);
            }
        }
        ExprKind::Spread(inner) => {
            fold_expr(inner, const_env, shadowed, local_types, stats);
        }
        _ => {}
    }
}

fn fold_pattern(
    pat: &mut Pattern,
    const_env: &HashMap<String, ConstValue>,
    shadowed: &HashSet<String>,
    local_types: &HashMap<String, Ty>,
    stats: &mut OptStats,
) {
    match pat {
        Pattern::Literal(e) => fold_expr(e, const_env, shadowed, local_types, stats),
        Pattern::Range { start, end, .. } => {
            fold_expr(start, const_env, shadowed, local_types, stats);
            fold_expr(end, const_env, shadowed, local_types, stats);
        }
        Pattern::Or(ps) | Pattern::Tuple(ps) => {
            for p in ps {
                fold_pattern(p, const_env, shadowed, local_types, stats);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                fold_pattern(a, const_env, shadowed, local_types, stats);
            }
        }
        Pattern::Wildcard | Pattern::Ident(_) => {}
    }
}

// ==================== Pass E: Dead Function Elimination (Call-Graph Reachability) ====================

fn has_main_fn(items: &[Item]) -> bool {
    for item in items {
        match &item.kind {
            ItemKind::Fn(f) if f.name == "main" => return true,
            ItemKind::Module(m) if has_main_fn(&m.items) => return true,
            _ => {}
        }
    }
    false
}

struct DfeCollector<'a> {
    free_fns: HashMap<String, Vec<&'a FnDecl>>,
    structs: HashMap<String, Vec<&'a StructDecl>>,
    enums: HashMap<String, Vec<&'a EnumDecl>>,
    traits: HashMap<String, Vec<&'a TraitDecl>>,
    impls: Vec<&'a ImplDecl>,
    extends: Vec<&'a ExtendDecl>,
    externs: Vec<&'a ExternSpecDecl>,
    consts: Vec<&'a ConstDecl>,
    aliases: HashMap<String, Vec<&'a TypeAliasDecl>>,
}

impl<'a> DfeCollector<'a> {
    fn new() -> Self {
        Self {
            free_fns: HashMap::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            traits: HashMap::new(),
            impls: Vec::new(),
            extends: Vec::new(),
            externs: Vec::new(),
            consts: Vec::new(),
            aliases: HashMap::new(),
        }
    }

    fn collect(&mut self, items: &'a [Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => self.collect(&m.items),
                ItemKind::Fn(f) => {
                    self.free_fns.entry(f.name.clone()).or_default().push(f);
                }
                ItemKind::Struct(st) => {
                    self.structs.entry(st.name.clone()).or_default().push(st);
                }
                ItemKind::Enum(en) => {
                    self.enums.entry(en.name.clone()).or_default().push(en);
                }
                ItemKind::Trait(tr) => {
                    self.traits.entry(tr.name.clone()).or_default().push(tr);
                }
                ItemKind::Impl(im) => self.impls.push(im),
                ItemKind::Extend(ex) => self.extends.push(ex),
                ItemKind::ExternSpec(es) => self.externs.push(es),
                ItemKind::Const(c) => self.consts.push(c),
                ItemKind::TypeAlias(ta) => {
                    self.aliases.entry(ta.name.clone()).or_default().push(ta);
                }
                ItemKind::Factory(_) => {}
            }
        }
    }
}

struct ReachState {
    reachable_fns: HashSet<String>,
    reachable_methods: HashSet<String>,
    reachable_types: HashSet<String>,
    visited_fns: HashSet<String>,
    visited_types: HashSet<String>,
    visited_impls: HashSet<usize>,
    visited_extends: HashSet<usize>,
    visited_impl_methods: HashSet<(usize, usize)>,
    visited_extend_methods: HashSet<(usize, usize)>,
    include_contracts: bool,
}

impl ReachState {
    fn visit_type_expr(&mut self, ty: &TypeExpr) {
        match &ty.kind {
            TypeKind::Named { path, args } => {
                if let Some(last) = path.last() {
                    self.reachable_types.insert(last.clone());
                }
                for a in args {
                    match a {
                        TypeArg::Type(t) => self.visit_type_expr(t),
                        TypeArg::ConstExpr(e) => self.visit_expr(e),
                    }
                }
            }
            TypeKind::Tuple(ts) | TypeKind::Sum(ts) => {
                for t in ts {
                    self.visit_type_expr(t);
                }
            }
            TypeKind::Optional(inner) | TypeKind::Any(inner) | TypeKind::Mut(inner) => {
                self.visit_type_expr(inner);
            }
            TypeKind::Fn { params, ret } => {
                for p in params {
                    self.visit_type_expr(p);
                }
                self.visit_type_expr(ret);
            }
        }
    }

    fn visit_fn(&mut self, f: &FnDecl) {
        for g in &f.generics {
            match g {
                GenericParam::Type { bounds, .. } => {
                    for b in bounds {
                        self.visit_type_expr(b);
                    }
                }
                GenericParam::Const { ty, .. } => self.visit_type_expr(ty),
            }
        }
        for p in &f.params {
            if let Param::Regular { ty, default, .. } = p {
                self.visit_type_expr(ty);
                if let Some(def_expr) = default {
                    self.visit_expr(def_expr);
                }
            }
        }
        if let Some(r) = &f.ret {
            self.visit_type_expr(&r.ty);
        }
        if self.include_contracts {
            for c in &f.contracts {
                self.visit_expr(&c.expr);
            }
        }
        if let Some(body) = &f.body {
            match body {
                FnBody::Expr(e) => self.visit_expr(e),
                FnBody::Block(stmts) => self.visit_stmts(stmts),
            }
        }
    }

    fn visit_stmts(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            match &s.kind {
                StmtKind::Expr(e) => self.visit_expr(e),
                StmtKind::TypedLet { ty, value, .. } => {
                    self.visit_type_expr(ty);
                    self.visit_expr(value);
                }
                StmtKind::Assign { target, value, .. } => {
                    match target {
                        AssignTarget::Expr(lhs) => self.visit_expr(lhs),
                        AssignTarget::Multi(targets) => {
                            for t in targets {
                                self.visit_expr(t);
                            }
                        }
                        AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                    }
                    self.visit_expr(value);
                }
                StmtKind::Return { value, guard } => {
                    if let Some(v) = value {
                        self.visit_expr(v);
                    }
                    if let Some(g) = guard {
                        match g {
                            PostfixGuard::If(e) | PostfixGuard::Unless(e) => self.visit_expr(e),
                        }
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(g) = guard {
                        match g {
                            PostfixGuard::If(e) | PostfixGuard::Unless(e) => self.visit_expr(e),
                        }
                    }
                }
                StmtKind::While {
                    cond,
                    contracts,
                    body,
                } => {
                    self.visit_expr(cond);
                    if self.include_contracts {
                        for c in contracts {
                            self.visit_expr(&c.expr);
                        }
                    }
                    self.visit_stmts(body);
                }
                StmtKind::Defer(body) => self.visit_stmts(body),
                StmtKind::For {
                    pattern,
                    iter,
                    body,
                } => {
                    self.reachable_methods.insert("next!".to_string());
                    self.reachable_methods.insert("iter".to_string());
                    self.reachable_methods.insert("each".to_string());
                    self.visit_pattern(pattern);
                    self.visit_expr(iter);
                    self.visit_stmts(body);
                }
                StmtKind::Proof(_) => {}
            }
        }
    }

    fn visit_pattern(&mut self, pat: &Pattern) {
        match pat {
            Pattern::Variant { path, args } => {
                for seg in path {
                    self.reachable_types.insert(seg.clone());
                }
                for a in args {
                    self.visit_pattern(a);
                }
            }
            Pattern::Tuple(ps) => {
                for p in ps {
                    self.visit_pattern(p);
                }
            }
            Pattern::Literal(e) => self.visit_expr(e),
            Pattern::Or(ps) => {
                for p in ps {
                    self.visit_pattern(p);
                }
            }
            Pattern::Range { start, end, .. } => {
                self.visit_expr(start);
                self.visit_expr(end);
            }
            Pattern::Wildcard | Pattern::Ident(_) => {}
        }
    }

    fn visit_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Ident(n) => {
                // Conservatively treat any Ident as potential 0-arg fn, method, or type ref!
                self.reachable_fns.insert(n.clone());
                self.reachable_methods.insert(n.clone());
                self.reachable_types.insert(n.clone());
            }
            ExprKind::Symbol(s) => {
                // Symbol-to-proc (`&:method` / `&:fn`) may invoke a method or free function.
                self.reachable_methods.insert(s.clone());
                self.reachable_fns.insert(s.clone());
            }
            ExprKind::FieldAccess { base, field, .. } => {
                self.visit_expr(base);
                self.reachable_methods.insert(field.clone());
                self.reachable_fns.insert(field.clone());
                self.reachable_types.insert(field.clone());
            }
            ExprKind::Path { base, member } => {
                self.visit_expr(base);
                self.reachable_fns.insert(member.clone());
                self.reachable_methods.insert(member.clone());
            }
            ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } => {
                self.visit_expr(callee);
                for ta in type_args {
                    match ta {
                        TypeArg::Type(t) => self.visit_type_expr(t),
                        TypeArg::ConstExpr(e) => self.visit_expr(e),
                    }
                }
                for a in args {
                    self.visit_expr(&a.value);
                }
                if let Some(blk) = block {
                    self.visit_stmts(&blk.body);
                }
            }
            ExprKind::Unary { expr, .. } => self.visit_expr(expr),
            ExprKind::Binary { op, left, right } => {
                if *op == BinOp::In {
                    self.reachable_methods.insert("contains?".to_string());
                    self.reachable_methods.insert("has?".to_string());
                    self.reachable_methods.insert("equals?".to_string());
                }
                self.visit_expr(left);
                self.visit_expr(right);
            }
            ExprKind::Index { base, index } => {
                self.visit_expr(base);
                self.visit_expr(index);
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
                for e in es {
                    self.visit_expr(e);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                self.reachable_methods.insert("to_str".to_string());
                self.reachable_methods.insert("to_string".to_string());
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.visit_expr(e);
                    }
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.visit_expr(s);
                }
                if let Some(e) = end {
                    self.visit_expr(e);
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                match cond.as_ref() {
                    IfCond::Expr(e) => self.visit_expr(e),
                    IfCond::Binding { pattern, value } => {
                        self.visit_pattern(pattern);
                        self.visit_expr(value);
                    }
                }
                self.visit_stmts(then_branch);
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) => self.visit_expr(e),
                        IfCond::Binding { pattern, value } => {
                            self.visit_pattern(pattern);
                            self.visit_expr(value);
                        }
                    }
                    self.visit_stmts(b);
                }
                if let Some(eb) = else_branch {
                    self.visit_stmts(eb);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.visit_expr(scrutinee);
                for arm in arms {
                    self.visit_pattern(&arm.pattern);
                    self.visit_stmts(&arm.body);
                }
            }
            ExprKind::OrControl { expr, fallback } => {
                self.visit_expr(expr);
                match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => self.visit_expr(e),
                    OrFallback::Block(stmts) => self.visit_stmts(stmts),
                    OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
                }
            }
            ExprKind::Lambda {
                param_types,
                ret_ty,
                body,
                block_body,
                ..
            } => {
                for pt in param_types.iter().flatten() {
                    self.visit_type_expr(pt);
                }
                if let Some(r) = ret_ty {
                    self.visit_type_expr(r);
                }
                self.visit_expr(body);
                if let Some(stmts) = block_body {
                    self.visit_stmts(stmts);
                }
            }
            ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
                self.visit_stmts(body)
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    self.visit_stmts(&arm.body);
                }
                self.visit_stmts(fallback);
            }
            ExprKind::Forall { domain, body, .. } => {
                self.visit_expr(domain);
                self.visit_expr(body);
            }
            ExprKind::StructUpdate { base, updates } => {
                self.visit_expr(base);
                for (_, v) in updates {
                    self.visit_expr(v);
                }
            }
            ExprKind::MapLit(entries) => {
                self.reachable_types.insert("Map".to_string());
                self.reachable_methods.insert("with_capacity".to_string());
                self.reachable_methods.insert("set!".to_string());
                self.reachable_methods.insert("hash".to_string());
                self.reachable_methods.insert("equals?".to_string());
                for (k, v) in entries {
                    self.visit_expr(k);
                    self.visit_expr(v);
                }
            }
            ExprKind::Yield(args) => {
                for a in args {
                    self.visit_expr(a);
                }
            }
            ExprKind::Spread(inner) => self.visit_expr(inner),
            _ => {}
        }
    }
}

fn eliminate_dead_functions(opt: &mut CheckedProgram, cfg: &OptConfig, stats: &mut OptStats) {
    let reachable_fns = {
        let mut collector = DfeCollector::new();
        for prog in opt
            .imported_programs
            .iter()
            .chain(std::iter::once(&opt.program))
        {
            collector.collect(&prog.items);
        }

        let mut st = ReachState {
            reachable_fns: HashSet::new(),
            reachable_methods: HashSet::new(),
            reachable_types: HashSet::new(),
            visited_fns: HashSet::new(),
            visited_types: HashSet::new(),
            visited_impls: HashSet::new(),
            visited_extends: HashSet::new(),
            visited_impl_methods: HashSet::new(),
            visited_extend_methods: HashSet::new(),
            include_contracts: cfg.runtime_contracts,
        };

        // Seed from `main`, top-level `ConstDecl`s, and `ExternSpec` contracts.
        st.reachable_fns.insert("main".to_string());
        for c in &collector.consts {
            st.visit_type_expr(&c.ty);
            st.visit_expr(&c.value);
        }
        for es in &collector.externs {
            for m in &es.methods {
                st.visit_fn(m);
            }
        }

        loop {
            let mut progressed = false;

            // 1. Expand newly reachable free functions.
            let pending_fns: Vec<String> = st
                .reachable_fns
                .iter()
                .filter(|n| !st.visited_fns.contains(*n))
                .cloned()
                .collect();
            for fname in pending_fns {
                st.visited_fns.insert(fname.clone());
                if let Some(decls) = collector.free_fns.get(&fname) {
                    progressed = true;
                    for d in decls {
                        st.visit_fn(d);
                    }
                }
            }

            // 2. Expand newly reachable types (structs, enums, traits, type aliases).
            let pending_types: Vec<String> = st
                .reachable_types
                .iter()
                .filter(|n| !st.visited_types.contains(*n))
                .cloned()
                .collect();
            for tname in pending_types {
                st.visited_types.insert(tname.clone());
                if let Some(sts) = collector.structs.get(&tname) {
                    progressed = true;
                    for s in sts {
                        for f in &s.fields {
                            st.visit_type_expr(&f.ty);
                        }
                        if st.include_contracts {
                            for inv in &s.invariants {
                                st.visit_expr(inv);
                            }
                        }
                    }
                }
                if let Some(ens) = collector.enums.get(&tname) {
                    progressed = true;
                    for e in ens {
                        for v in &e.variants {
                            for ft in &v.fields {
                                st.visit_type_expr(ft);
                            }
                        }
                    }
                }
                if let Some(trs) = collector.traits.get(&tname) {
                    progressed = true;
                    for t in trs {
                        for m in &t.methods {
                            st.visit_fn(m);
                        }
                    }
                }
                if let Some(als) = collector.aliases.get(&tname) {
                    progressed = true;
                    for a in als {
                        st.visit_type_expr(&a.target);
                        if st.include_contracts {
                            if let Some(ref_expr) = &a.refinement {
                                st.visit_expr(ref_expr);
                            }
                        }
                    }
                }
            }

            // 3. Expand impl blocks for reachable types / reachable traits (including `Drop`!),
            //    as well as any method matching `reachable_methods`.
            for (idx, im) in collector.impls.iter().enumerate() {
                let target_name = type_expr_name(&im.target_ty);
                let trait_name = im.trait_ty.as_ref().map(type_expr_name);
                let impl_reachable = st.reachable_types.contains(&target_name)
                    || trait_name
                        .as_deref()
                        .is_some_and(|tn| st.reachable_types.contains(tn));

                if impl_reachable && st.visited_impls.insert(idx) {
                    progressed = true;
                    st.visit_type_expr(&im.target_ty);
                    if let Some(tr) = &im.trait_ty {
                        st.visit_type_expr(tr);
                    }
                    for (midx, m) in im.methods.iter().enumerate() {
                        if st.visited_impl_methods.insert((idx, midx)) {
                            st.visit_fn(m);
                        }
                    }
                    for d in &im.delegates {
                        for mname in &d.methods {
                            st.reachable_methods.insert(mname.clone());
                        }
                    }
                } else {
                    for (midx, m) in im.methods.iter().enumerate() {
                        if st.reachable_methods.contains(&m.name)
                            && st.visited_impl_methods.insert((idx, midx))
                        {
                            progressed = true;
                            st.visit_fn(m);
                        }
                    }
                }
            }

            // 4. Expand extend blocks for reachable types or reachable method names.
            for (idx, ex) in collector.extends.iter().enumerate() {
                let target_name = type_expr_name(&ex.target_ty);
                if st.reachable_types.contains(&target_name) && st.visited_extends.insert(idx) {
                    progressed = true;
                    for (midx, m) in ex.methods.iter().enumerate() {
                        if st.visited_extend_methods.insert((idx, midx)) {
                            st.visit_fn(m);
                        }
                    }
                } else {
                    for (midx, m) in ex.methods.iter().enumerate() {
                        if st.reachable_methods.contains(&m.name)
                            && st.visited_extend_methods.insert((idx, midx))
                        {
                            progressed = true;
                            st.visit_fn(m);
                        }
                    }
                }
            }

            if !progressed {
                break;
            }
        }

        st.reachable_fns
    };

    let mut eliminated_names: HashSet<String> = HashSet::new();
    for prog in &mut opt.imported_programs {
        prune_dead_free_fns(&mut prog.items, &reachable_fns, &mut eliminated_names, stats);
    }
    prune_dead_free_fns(
        &mut opt.program.items,
        &reachable_fns,
        &mut eliminated_names,
        stats,
    );

    for name in eliminated_names {
        opt.functions.remove(&name);
    }
}

fn prune_dead_free_fns(
    items: &mut Vec<Item>,
    reachable_fns: &HashSet<String>,
    eliminated_names: &mut HashSet<String>,
    stats: &mut OptStats,
) {
    items.retain_mut(|item| match &mut item.kind {
        ItemKind::Module(m) => {
            prune_dead_free_fns(&mut m.items, reachable_fns, eliminated_names, stats);
            true
        }
        ItemKind::Fn(f) => {
            if f.name == "main" || reachable_fns.contains(&f.name) {
                true
            } else {
                eliminated_names.insert(f.name.clone());
                stats.dead_fns_eliminated += 1;
                false
            }
        }
        _ => true,
    });
}
