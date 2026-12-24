use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::{CheckedProgram, Ty};

use super::ast_helpers::expr_narrow_int_bounds;
use super::classify::{resolve_simple_ty, type_expr_name};
use super::types::{AssumeBaseTy, CalleeEnsuresFact, IntRangeBound};

/// Splits top-level logical conjunctions (`a && b && c`) into individual conjuncts.
pub fn split_conjunctions(expr: &Expr) -> Vec<&Expr> {
    let mut out = Vec::new();
    fn rec<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
        if let ExprKind::Binary {
            op: BinOp::And,
            left,
            right,
        } = &e.kind
        {
            rec(left, out);
            rec(right, out);
        } else {
            out.push(e);
        }
    }
    rec(expr, &mut out);
    out
}

/// Evaluates constant integer expressions (including `Int64::MAX`, `Int64::MIN`, `UInt64::MAX`,
/// negated literals, and `const` identifiers) to `i128` for range bound extraction.
pub fn eval_const_i128(expr: &Expr, const_vals: &HashMap<String, i128>) -> Option<i128> {
    match &expr.kind {
        ExprKind::IntLit(raw) => parse_int_lit_i128(raw),
        ExprKind::Ident(n) => const_vals.get(n).copied(),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            expr: inner,
        } => eval_const_i128(inner, const_vals)?.checked_neg(),
        ExprKind::Path { base, member } => {
            if let ExprKind::Ident(tname) = &base.kind {
                match (tname.as_str(), member.as_str()) {
                    ("Int8" | "I8", "MIN") => Some(i8::MIN as i128),
                    ("Int8" | "I8", "MAX") => Some(i8::MAX as i128),
                    ("Int16" | "I16", "MIN") => Some(i16::MIN as i128),
                    ("Int16" | "I16", "MAX") => Some(i16::MAX as i128),
                    ("Int32" | "I32", "MIN") => Some(i32::MIN as i128),
                    ("Int32" | "I32", "MAX") => Some(i32::MAX as i128),
                    ("Int" | "Int64" | "I64" | "ISize", "MIN") => Some(i64::MIN as i128),
                    ("Int" | "Int64" | "I64" | "ISize", "MAX") => Some(i64::MAX as i128),
                    ("Int128" | "I128", "MIN") => Some(i128::MIN),
                    ("Int128" | "I128", "MAX") => Some(i128::MAX),
                    ("UInt8" | "U8" | "Byte", "MIN") => Some(0),
                    ("UInt8" | "U8" | "Byte", "MAX") => Some(u8::MAX as i128),
                    ("UInt16" | "U16", "MIN") => Some(0),
                    ("UInt16" | "U16", "MAX") => Some(u16::MAX as i128),
                    ("UInt32" | "U32", "MIN") => Some(0),
                    ("UInt32" | "U32", "MAX") => Some(u32::MAX as i128),
                    ("UInt" | "UInt64" | "U64" | "Size" | "USize", "MIN") => Some(0),
                    ("UInt" | "UInt64" | "U64" | "Size" | "USize", "MAX") => Some(u64::MAX as i128),
                    ("UInt128" | "U128", "MIN") => Some(0),
                    _ => None,
                }
            } else {
                None
            }
        }
        ExprKind::Binary { op, left, right } => {
            // H11: Reject constant-folding binary ops involving explicit narrow integer
            // suffixes (`_u8`, `_i8`, `_u16`, `_i16`, `_u32`, `_i32`) where runtime wraps
            // at the narrow bit-width (e.g. `255_u8 << 4` is `240`, not `4080`).
            let narrow_bounds = expr_narrow_int_bounds(left).or_else(|| expr_narrow_int_bounds(right));
            let l = eval_const_i128(left, const_vals)?;
            let r = eval_const_i128(right, const_vals)?;
            let res = match op {
                BinOp::Add => l.checked_add(r)?,
                BinOp::Sub => l.checked_sub(r)?,
                BinOp::Mul => l.checked_mul(r)?,
                BinOp::Div if r != 0 => l.checked_div(r)?,
                BinOp::Rem if r != 0 => l.checked_rem(r)?,
                BinOp::Shl if (0..127).contains(&r) => {
                    if let Some((bits, _, _)) = narrow_bounds {
                        if r >= bits as i128 {
                            return None;
                        }
                    }
                    l.checked_shl(r as u32)?
                }
                BinOp::Shr if (0..127).contains(&r) => {
                    if let Some((bits, _, _)) = narrow_bounds {
                        if r >= bits as i128 {
                            return None;
                        }
                    }
                    l.checked_shr(r as u32)?
                }
                _ => return None,
            };
            if let Some((_, min_v, max_v)) = narrow_bounds {
                if res < min_v || res > max_v {
                    return None;
                }
            }
            Some(res)
        }
        _ => None,
    }
}

pub(super) fn parse_int_lit_i128(raw: &str) -> Option<i128> {
    let body = raw
        .strip_suffix("_u8")
        .or_else(|| raw.strip_suffix("_u16"))
        .or_else(|| raw.strip_suffix("_u32"))
        .or_else(|| raw.strip_suffix("_u64"))
        .or_else(|| raw.strip_suffix("_u128"))
        .or_else(|| raw.strip_suffix("_i8"))
        .or_else(|| raw.strip_suffix("_i16"))
        .or_else(|| raw.strip_suffix("_i32"))
        .or_else(|| raw.strip_suffix("_i64"))
        .or_else(|| raw.strip_suffix("_i128"))
        .unwrap_or(raw);
    let clean: String = body.chars().filter(|&c| c != '_').collect();
    if clean.is_empty() {
        return None;
    }
    if let Some(hex) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X")) {
        i128::from_str_radix(hex, 16).ok()
    } else if let Some(bin) = clean.strip_prefix("0b").or_else(|| clean.strip_prefix("0B")) {
        i128::from_str_radix(bin, 2).ok()
    } else if let Some(oct) = clean.strip_prefix("0o").or_else(|| clean.strip_prefix("0O")) {
        i128::from_str_radix(oct, 8).ok()
    } else {
        clean.parse::<i128>().ok()
    }
}

pub(super) fn flip_cmp(op: BinOp) -> BinOp {
    match op {
        BinOp::Lt => BinOp::Gt,
        BinOp::Le => BinOp::Ge,
        BinOp::Gt => BinOp::Lt,
        BinOp::Ge => BinOp::Le,
        other => other,
    }
}

pub(super) fn negate_cmp(op: BinOp) -> Option<BinOp> {
    match op {
        BinOp::Eq => Some(BinOp::Ne),
        BinOp::Ne => Some(BinOp::Eq),
        BinOp::Lt => Some(BinOp::Ge),
        BinOp::Le => Some(BinOp::Gt),
        BinOp::Gt => Some(BinOp::Le),
        BinOp::Ge => Some(BinOp::Lt),
        _ => None,
    }
}

/// Extracts constant integer bounds on `target_var` from a verified predicate expression
/// (handling conjunctions `&&`, chained comparisons desugared to `&&`, `var op C`, `C op var`,
/// and negated comparisons `!(var op C)`).
pub fn extract_bounds_from_expr(
    expr: &Expr,
    target_var: &str,
    const_vals: &HashMap<String, i128>,
    bound: &mut IntRangeBound,
) {
    for part in split_conjunctions(expr) {
        match &part.kind {
            ExprKind::Binary { op, left, right }
                if matches!(
                    op,
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
                ) =>
            {
                if matches!(&left.kind, ExprKind::Ident(n) if n == target_var) {
                    if let Some(c) = eval_const_i128(right, const_vals) {
                        bound.apply_cmp(*op, c);
                    }
                } else if matches!(&right.kind, ExprKind::Ident(n) if n == target_var) {
                    if let Some(c) = eval_const_i128(left, const_vals) {
                        bound.apply_cmp(flip_cmp(*op), c);
                    }
                }
            }
            ExprKind::Unary {
                op: UnaryOp::Not,
                expr: inner,
            } => {
                if let ExprKind::Binary { op, left, right } = &inner.kind {
                    if let Some(neg_op) = negate_cmp(*op) {
                        if matches!(&left.kind, ExprKind::Ident(n) if n == target_var) {
                            if let Some(c) = eval_const_i128(right, const_vals) {
                                bound.apply_cmp(neg_op, c);
                            }
                        } else if matches!(&right.kind, ExprKind::Ident(n) if n == target_var) {
                            if let Some(c) = eval_const_i128(left, const_vals) {
                                bound.apply_cmp(flip_cmp(neg_op), c);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Substitutes identifier `from` with `to` in a pure refinement/contract expression.
pub fn subst_ident_in_expr(expr: &Expr, from: &str, to: &str) -> Expr {
    let kind = match &expr.kind {
        ExprKind::Ident(n) if n == from => ExprKind::Ident(to.to_string()),
        ExprKind::Unary { op, expr: inner } => ExprKind::Unary {
            op: *op,
            expr: Box::new(subst_ident_in_expr(inner, from, to)),
        },
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op: *op,
            left: Box::new(subst_ident_in_expr(left, from, to)),
            right: Box::new(subst_ident_in_expr(right, from, to)),
        },
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav,
        } => ExprKind::FieldAccess {
            base: Box::new(subst_ident_in_expr(base, from, to)),
            field: field.clone(),
            safe_nav: *safe_nav,
        },
        ExprKind::Path { base, member } => ExprKind::Path {
            base: Box::new(subst_ident_in_expr(base, from, to)),
            member: member.clone(),
        },
        ExprKind::Call {
            callee,
            type_args,
            args,
            block,
        } => ExprKind::Call {
            callee: Box::new(subst_ident_in_expr(callee, from, to)),
            type_args: type_args.clone(),
            args: args
                .iter()
                .map(|a| Arg {
                    name: a.name.clone(),
                    value: subst_ident_in_expr(&a.value, from, to),
                    span: a.span,
                })
                .collect(),
            block: block.clone(),
        },
        _ => expr.kind.clone(),
    };
    Expr {
        kind,
        span: expr.span,
    }
}

/// Rewrites struct invariant expressions (`@field` and `self`) to reference struct parameter `target`.
pub fn rewrite_self_to_ident(expr: &Expr, target: &str) -> Expr {
    let kind = match &expr.kind {
        ExprKind::FieldRef(field) => ExprKind::FieldAccess {
            base: Box::new(Expr {
                kind: ExprKind::Ident(target.to_string()),
                span: expr.span,
            }),
            field: field.clone(),
            safe_nav: false,
        },
        ExprKind::Ident(n) if n == "self" => ExprKind::Ident(target.to_string()),
        ExprKind::Unary { op, expr: inner } => ExprKind::Unary {
            op: *op,
            expr: Box::new(rewrite_self_to_ident(inner, target)),
        },
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op: *op,
            left: Box::new(rewrite_self_to_ident(left, target)),
            right: Box::new(rewrite_self_to_ident(right, target)),
        },
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav,
        } => ExprKind::FieldAccess {
            base: Box::new(rewrite_self_to_ident(base, target)),
            field: field.clone(),
            safe_nav: *safe_nav,
        },
        ExprKind::Path { base, member } => ExprKind::Path {
            base: Box::new(rewrite_self_to_ident(base, target)),
            member: member.clone(),
        },
        _ => expr.kind.clone(),
    };
    Expr {
        kind,
        span: expr.span,
    }
}

pub(super) fn is_ghost_or_spec_field(name: &str) -> bool {
    matches!(
        name,
        "view"
            | "to_int"
            | "trunc_div"
            | "to_u128"
            | "to_i128"
            | "to_u64_exact"
            | "to_i64_exact"
            | "count"
            | "sum"
    )
}

pub(super) fn is_safe_assume_field_method(name: &str) -> bool {
    matches!(
        name,
        "len" | "length" | "size" | "empty?" | "is_empty?" | "capacity"
    )
}

pub(super) fn is_int_type_name(name: &str) -> bool {
    matches!(
        name,
        "Int128"
            | "I128"
            | "Int"
            | "Int64"
            | "I64"
            | "ISize"
            | "Int32"
            | "I32"
            | "Int16"
            | "I16"
            | "Int8"
            | "I8"
            | "UInt128"
            | "U128"
            | "UInt"
            | "UInt64"
            | "U64"
            | "Size"
            | "USize"
            | "UInt32"
            | "U32"
            | "UInt16"
            | "U16"
            | "UInt8"
            | "U8"
            | "Byte"
    )
}

pub(super) fn infer_assume_base_ty(
    expr: &Expr,
    allowed_types: &HashMap<String, AssumeBaseTy>,
    struct_fields: &HashMap<String, HashMap<String, AssumeBaseTy>>,
) -> AssumeBaseTy {
    match &expr.kind {
        ExprKind::Ident(n) => allowed_types
            .get(n)
            .cloned()
            .unwrap_or(AssumeBaseTy::Other),
        ExprKind::FieldRef(field) => match allowed_types.get("self") {
            Some(AssumeBaseTy::Struct(sname)) => struct_fields
                .get(sname)
                .and_then(|fm| fm.get(field))
                .cloned()
                .unwrap_or(AssumeBaseTy::Other),
            _ => AssumeBaseTy::Other,
        },
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav: false,
        } => match infer_assume_base_ty(base, allowed_types, struct_fields) {
            AssumeBaseTy::Struct(sname) => struct_fields
                .get(&sname)
                .and_then(|fm| fm.get(field))
                .cloned()
                .unwrap_or(AssumeBaseTy::Other),
            _ => AssumeBaseTy::Other,
        },
        _ => AssumeBaseTy::Other,
    }
}

/// Strictly validates that an expression is 100% pure, side-effect-free, non-trapping,
/// non-allocating, free of `forall`/`old(...)`/`spec` calls/ghost methods/paren-free 0-arg
/// method calls, and only references bound identifiers in `allowed_types` or constants.
pub fn is_safe_assume_expr(
    expr: &Expr,
    allowed_types: &HashMap<String, AssumeBaseTy>,
    struct_fields: &HashMap<String, HashMap<String, AssumeBaseTy>>,
    const_names: &HashSet<String>,
    spec_fns: &HashSet<String>,
) -> bool {
    match &expr.kind {
        ExprKind::IntLit(_)
        | ExprKind::FloatLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::BoolLit(_) => true,
        ExprKind::Ident(n) => {
            !spec_fns.contains(n)
                && (allowed_types.contains_key(n) || const_names.contains(n))
        }
        ExprKind::FieldRef(field) => match allowed_types.get("self") {
            Some(AssumeBaseTy::Struct(sname)) => struct_fields
                .get(sname)
                .is_some_and(|fm| fm.contains_key(field)),
            _ => false,
        },
        ExprKind::Path { base, member } => {
            if let ExprKind::Ident(tname) = &base.kind {
                is_int_type_name(tname) && matches!(member.as_str(), "MIN" | "MAX")
            } else {
                false
            }
        }
        ExprKind::Unary { op, expr: inner } => {
            matches!(op, UnaryOp::Not | UnaryOp::Neg)
                && is_safe_assume_expr(inner, allowed_types, struct_fields, const_names, spec_fns)
        }
        ExprKind::Binary { op, left, right } => {
            if matches!(op, BinOp::Coalesce | BinOp::In) {
                return false;
            }
            // M15: Never allow `String + String` (heap allocation) inside `@llvm.assume`!
            if matches!(op, BinOp::Add) {
                let is_non_numeric = |e: &Expr| -> bool {
                    match &e.kind {
                        ExprKind::StringLit(_) | ExprKind::InterpolatedString(_) => true,
                        ExprKind::Ident(n) => {
                            matches!(allowed_types.get(n), Some(AssumeBaseTy::Other))
                        }
                        ExprKind::FieldRef(f) => match allowed_types.get("self") {
                            Some(AssumeBaseTy::Struct(sname)) => matches!(
                                struct_fields.get(sname).and_then(|fm| fm.get(f)),
                                Some(AssumeBaseTy::Other)
                            ),
                            _ => false,
                        },
                        _ => false,
                    }
                };
                if is_non_numeric(left) || is_non_numeric(right) {
                    return false;
                }
            }
            if matches!(op, BinOp::Div | BinOp::Rem) {
                let rhs_safe = match &right.kind {
                    ExprKind::IntLit(raw) => parse_int_lit_i128(raw).is_some_and(|v| v > 0),
                    _ => false,
                };
                if !rhs_safe {
                    return false;
                }
            }
            if matches!(op, BinOp::Shl | BinOp::Shr) {
                let shift_safe = match &right.kind {
                    ExprKind::IntLit(raw) => {
                        parse_int_lit_i128(raw).is_some_and(|v| (0..8).contains(&v))
                    }
                    _ => false,
                };
                if !shift_safe {
                    return false;
                }
            }
            is_safe_assume_expr(left, allowed_types, struct_fields, const_names, spec_fns)
                && is_safe_assume_expr(right, allowed_types, struct_fields, const_names, spec_fns)
        }
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav: false,
        } => {
            if field.ends_with('!') || is_ghost_or_spec_field(field) || spec_fns.contains(field) {
                return false;
            }
            if !is_safe_assume_expr(base, allowed_types, struct_fields, const_names, spec_fns) {
                return false;
            }
            // Strictly allow ONLY actual struct data fields OR safe built-in aggregate length/empty getters!
            // Paren-free 0-arg method calls (e.g. `opt.unwrap`, `s.panic_now`) are ALWAYS rejected!
            match infer_assume_base_ty(base, allowed_types, struct_fields) {
                AssumeBaseTy::Struct(sname) => struct_fields
                    .get(&sname)
                    .is_some_and(|fm| fm.contains_key(field)),
                AssumeBaseTy::AggregateWithLen => is_safe_assume_field_method(field),
                AssumeBaseTy::Other => false,
            }
        }
        ExprKind::Call {
            callee,
            args,
            block: None,
            ..
        } => {
            if !args.is_empty() {
                return false;
            }
            match &callee.kind {
                ExprKind::FieldAccess {
                    base,
                    field,
                    safe_nav: false,
                } => {
                    is_safe_assume_field_method(field)
                        && matches!(
                            infer_assume_base_ty(base, allowed_types, struct_fields),
                            AssumeBaseTy::AggregateWithLen
                        )
                        && is_safe_assume_expr(
                            base,
                            allowed_types,
                            struct_fields,
                            const_names,
                            spec_fns,
                        )
                }
                _ => false,
            }
        }
        _ => false,
    }
}

pub fn collect_type_refinements(items: &[Item], out: &mut HashMap<String, (TypeExpr, Expr)>) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => collect_type_refinements(&m.items, out),
            ItemKind::TypeAlias(ta) => {
                if let Some(ref pred) = ta.refinement {
                    out.insert(ta.name.clone(), (ta.target.clone(), pred.clone()));
                }
            }
            _ => {}
        }
    }
}

pub fn collect_const_i128s(items: &[Item], out: &mut HashMap<String, i128>) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => collect_const_i128s(&m.items, out),
            ItemKind::Const(c) => {
                if let Some(v) = eval_const_i128(&c.value, out) {
                    out.insert(c.name.clone(), v);
                }
            }
            _ => {}
        }
    }
}

/// Extracts integer range bounds for all parameters of a verified function from both
/// named refined type aliases (`type PositiveU64 = UInt64 where self > 0`) and `requires` clauses
/// (including desugared inline `x: T where ...`).
pub fn extract_fn_param_bounds(
    f: &FnDecl,
    type_refinements: &HashMap<String, (TypeExpr, Expr)>,
    checked_aliases: &HashMap<String, Ty>,
    const_vals: &HashMap<String, i128>,
) -> HashMap<String, IntRangeBound> {
    let mut out = HashMap::new();
    for p in &f.params {
        if let Param::Regular { name, ty, .. } = p {
            let rty = resolve_ty_with_aliases(ty, checked_aliases);
            let Some(mut bound) = IntRangeBound::from_ty(&rty) else {
                continue;
            };
            let alias_name = type_expr_name(ty);
            if let Some((_, ref_expr)) = type_refinements.get(&alias_name) {
                extract_bounds_from_expr(ref_expr, "self", const_vals, &mut bound);
            }
            for c in &f.contracts {
                if matches!(c.kind, ContractKind::Requires) {
                    extract_bounds_from_expr(&c.expr, name, const_vals, &mut bound);
                }
            }
            if bound.is_tighter_than_full() {
                out.insert(name.clone(), bound);
            }
        }
    }
    out
}

pub(super) fn resolve_ty_with_aliases(ty: &TypeExpr, aliases: &HashMap<String, Ty>) -> Ty {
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
                _ => aliases.get(name).cloned().unwrap_or(Ty::Unknown),
            }
        }
        TypeKind::Mut(inner) => resolve_ty_with_aliases(inner, aliases),
        _ => Ty::Unknown,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn extract_callee_ensures_fact(
    f: &FnDecl,
    is_extern_spec: bool,
    checked: &CheckedProgram,
    type_refinements: &HashMap<String, (TypeExpr, Expr)>,
    struct_field_types: &HashMap<String, HashMap<String, AssumeBaseTy>>,
    const_names: &HashSet<String>,
    const_vals: &HashMap<String, i128>,
    spec_fns: &HashSet<String>,
) -> Option<CalleeEnsuresFact> {
    if !is_extern_spec && (!f.modifiers.is_verified || f.modifiers.trusted_reason.is_some()) {
        return None;
    }
    let ret_binding = f
        .ret
        .as_ref()
        .and_then(|r| r.binding.clone())
        .unwrap_or_else(|| "result".to_string());

    let ret_assume_ty = f
        .ret
        .as_ref()
        .map(|r| AssumeBaseTy::from_ty(&resolve_simple_ty(&r.ty, checked)))
        .unwrap_or(AssumeBaseTy::Other);

    let mut allowed_types = HashMap::new();
    allowed_types.insert(ret_binding.clone(), ret_assume_ty.clone());
    allowed_types.insert("result".to_string(), ret_assume_ty);
    let mut param_names = Vec::new();
    for p in &f.params {
        if let Param::Regular { mode, name, ty, .. } = p {
            param_names.push((*mode, name.clone()));
            if *mode != ParamMode::Mut {
                let pty = resolve_simple_ty(ty, checked);
                allowed_types.insert(name.clone(), AssumeBaseTy::from_ty(&pty));
            }
        }
    }

    let mut ensures_exprs = Vec::new();
    let mut ret_bound = f.ret.as_ref().and_then(|r| {
        let rty = resolve_simple_ty(&r.ty, checked);
        let mut b = IntRangeBound::from_ty(&rty)?;
        let alias_name = type_expr_name(&r.ty);
        if let Some((_, ref_expr)) = type_refinements.get(&alias_name) {
            extract_bounds_from_expr(ref_expr, "self", const_vals, &mut b);
            let rewritten = subst_ident_in_expr(ref_expr, "self", &ret_binding);
            for part in split_conjunctions(&rewritten) {
                if is_safe_assume_expr(
                    part,
                    &allowed_types,
                    struct_field_types,
                    const_names,
                    spec_fns,
                ) {
                    ensures_exprs.push(part.clone());
                }
            }
        }
        Some(b)
    });

    for c in &f.contracts {
        if matches!(c.kind, ContractKind::Ensures) {
            for part in split_conjunctions(&c.expr) {
                if let Some(ref mut b) = ret_bound {
                    extract_bounds_from_expr(part, &ret_binding, const_vals, b);
                    if ret_binding != "result" {
                        extract_bounds_from_expr(part, "result", const_vals, b);
                    }
                }
                if is_safe_assume_expr(
                    part,
                    &allowed_types,
                    struct_field_types,
                    const_names,
                    spec_fns,
                ) {
                    ensures_exprs.push(part.clone());
                }
            }
        }
    }

    let ret_bound = ret_bound.filter(|b| b.is_tighter_than_full());
    if ensures_exprs.is_empty() && ret_bound.is_none() {
        return None;
    }
    Some(CalleeEnsuresFact {
        ret_binding,
        param_names,
        ensures_exprs,
        ret_bound,
        is_extern_spec,
    })
}
