//! Human-readable formatting for VIR expressions, SSA/internal variable demangling,
//! integer range simplification, and clean counterexamples.

use std::collections::{HashMap, HashSet};

use crate::bigint::BigInt;
use crate::vir::VirExpr;

/// Demangles an internal VIR/SSA variable name into a human-readable source name.
///
/// Returns `None` for purely synthetic temporaries (`__let_N`, `__tmp_N`, `__div_q_N`, etc.)
/// that should be omitted from user-facing counterexamples.
pub fn demangle_var_name(name: &str) -> Option<String> {
    if name.starts_with('<') {
        return None;
    }
    if name == "__ret" || name == "__res" {
        return Some("result".to_string());
    }
    if let Some(rest) = name.strip_prefix("__old_") {
        let inner = demangle_var_name(rest).unwrap_or_else(|| rest.to_string());
        return Some(format!("old({inner})"));
    }
    if let Some(rest) = name.strip_prefix("__param_") {
        return Some(strip_alpha_suffix(rest).to_string());
    }
    if let Some(rest) = name.strip_prefix("__while_") {
        return Some(strip_numeric_suffix(rest).to_string());
    }
    if let Some(rest) = name.strip_prefix("__for_") {
        return Some(strip_numeric_suffix(rest).to_string());
    }
    if let Some(rest) = name.strip_prefix("__loop_") {
        return Some(strip_numeric_suffix(rest).to_string());
    }
    // Purely synthetic solver/lowering temporaries
    if name.starts_with("__") {
        return None;
    }
    // Handle struct field names like `__while_acc_1.balance` or `acc__a0.balance`
    if let Some((base, field)) = name.split_once('.') {
        if let Some(clean_base) = demangle_var_name(base) {
            return Some(format!("{clean_base}.{field}"));
        }
        return None;
    }
    Some(strip_alpha_suffix(name).to_string())
}

fn strip_numeric_suffix(s: &str) -> &str {
    if let Some((head, tail)) = s.rsplit_once('_') {
        if !head.is_empty() && !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
            return head;
        }
    }
    s
}

fn strip_alpha_suffix(s: &str) -> &str {
    for marker in ["__a", "__q"] {
        if let Some((head, tail)) = s.rsplit_once(marker) {
            if !head.is_empty() && !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
                return head;
            }
        }
    }
    s
}

fn demangle_var_display(name: &str) -> String {
    demangle_var_name(name).unwrap_or_else(|| name.to_string())
}

/// Formats a solver counterexample into a clean, deduplicated human-readable list
/// (e.g. `energia = 10, b = 0`), hiding internal SSA temporaries.
pub fn format_counterexample_human(cex: &[(String, String)]) -> String {
    let mut ordered: Vec<(String, String)> = Vec::new();
    let mut index_by_name: HashMap<String, usize> = HashMap::new();

    for (raw_k, v) in cex {
        let Some(clean_k) = demangle_var_name(raw_k) else {
            continue;
        };
        let is_loop_var = raw_k.starts_with("__while_")
            || raw_k.starts_with("__for_")
            || raw_k.starts_with("__loop_");
        if let Some(&idx) = index_by_name.get(&clean_k) {
            // Prefer the loop-iteration state value over the pre-loop parameter if both exist.
            if is_loop_var {
                ordered[idx].1 = v.clone();
            }
        } else {
            let idx = ordered.len();
            index_by_name.insert(clean_k.clone(), idx);
            ordered.push((clean_k, v.clone()));
        }
    }

    if ordered.is_empty() {
        // Fallback: never drop everything if all names were somehow internal
        return cex
            .iter()
            .map(|(k, v)| format!("{} = {v}", demangle_var_display(k)))
            .collect::<Vec<_>>()
            .join(", ");
    }

    ordered
        .into_iter()
        .map(|(k, v)| format!("{k} = {v}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn expr_size(e: &VirExpr) -> usize {
    match e {
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) | VirExpr::Opaque(_) => {
            1
        }
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => 1 + expr_size(a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b)
        | VirExpr::Select { array: a, index: b } => 1 + expr_size(a) + expr_size(b),
        VirExpr::Ite(c, t, f) => 1 + expr_size(c) + expr_size(t) + expr_size(f),
        VirExpr::Let { val, body, .. } => 1 + expr_size(val) + expr_size(body),
        VirExpr::Store {
            array,
            index,
            value,
        } => 1 + expr_size(array) + expr_size(index) + expr_size(value),
        VirExpr::StructUpdate { base, updates } => {
            1 + expr_size(base) + updates.iter().map(|(_, v)| expr_size(v)).sum::<usize>()
        }
        VirExpr::StructLit { fields, .. } => {
            1 + fields.iter().map(|(_, v)| expr_size(v)).sum::<usize>()
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            1 + args.iter().map(expr_size).sum::<usize>()
        }
        VirExpr::ForallRange { lo, hi, body, .. } => {
            1 + expr_size(lo) + expr_size(hi) + expr_size(body)
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            1 + expr_size(array) + expr_size(len)
        }
    }
}

fn count_var_uses(e: &VirExpr, target: &str) -> usize {
    match e {
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Opaque(_) => 0,
        VirExpr::Var(v) => usize::from(v == target),
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => count_var_uses(a, target),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b)
        | VirExpr::Select { array: a, index: b } => {
            count_var_uses(a, target) + count_var_uses(b, target)
        }
        VirExpr::Ite(c, t, f) => {
            count_var_uses(c, target) + count_var_uses(t, target) + count_var_uses(f, target)
        }
        VirExpr::Let { name, val, body } => {
            let in_val = count_var_uses(val, target);
            let in_body = if name == target {
                0
            } else {
                count_var_uses(body, target)
            };
            in_val + in_body
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            count_var_uses(array, target)
                + count_var_uses(index, target)
                + count_var_uses(value, target)
        }
        VirExpr::StructUpdate { base, updates } => {
            count_var_uses(base, target)
                + updates
                    .iter()
                    .map(|(_, v)| count_var_uses(v, target))
                    .sum::<usize>()
        }
        VirExpr::StructLit { fields, .. } => fields
            .iter()
            .map(|(_, v)| count_var_uses(v, target))
            .sum(),
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().map(|a| count_var_uses(a, target)).sum()
        }
        VirExpr::ForallRange { var, lo, hi, body } => {
            let in_bounds = count_var_uses(lo, target) + count_var_uses(hi, target);
            let in_body = if var == target {
                0
            } else {
                count_var_uses(body, target)
            };
            in_bounds + in_body
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            count_var_uses(array, target) + count_var_uses(len, target)
        }
    }
}

/// Inlines synthetic `let __let_N = rhs; body` bindings so users see direct expressions
/// like `energia - 10 > 0` instead of `(let __let_2 = (__while_energia_1 - 10); (__let_2 > 0))`.
fn inline_internal_lets(expr: &VirExpr) -> VirExpr {
    match expr {
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) | VirExpr::Opaque(_) => {
            expr.clone()
        }
        VirExpr::Neg(a) => VirExpr::Neg(Box::new(inline_internal_lets(a))),
        VirExpr::Not(a) => VirExpr::Not(Box::new(inline_internal_lets(a))),
        VirExpr::Add(a, b) => VirExpr::add(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::Sub(a, b) => VirExpr::sub(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::Mul(a, b) => VirExpr::mul(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::TDiv(a, b) => VirExpr::tdiv(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::TMod(a, b) => VirExpr::tmod(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::BitAnd(a, b) => VirExpr::BitAnd(
            Box::new(inline_internal_lets(a)),
            Box::new(inline_internal_lets(b)),
        ),
        VirExpr::BitOr(a, b) => VirExpr::BitOr(
            Box::new(inline_internal_lets(a)),
            Box::new(inline_internal_lets(b)),
        ),
        VirExpr::BitXor(a, b) => VirExpr::BitXor(
            Box::new(inline_internal_lets(a)),
            Box::new(inline_internal_lets(b)),
        ),
        VirExpr::Shl(a, b) => VirExpr::Shl(
            Box::new(inline_internal_lets(a)),
            Box::new(inline_internal_lets(b)),
        ),
        VirExpr::Shr(a, b) => VirExpr::Shr(
            Box::new(inline_internal_lets(a)),
            Box::new(inline_internal_lets(b)),
        ),
        VirExpr::Eq(a, b) => VirExpr::eq(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::Ne(a, b) => VirExpr::ne(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::Lt(a, b) => VirExpr::lt(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::Le(a, b) => VirExpr::le(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::Gt(a, b) => VirExpr::gt(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::Ge(a, b) => VirExpr::ge(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::And(a, b) => VirExpr::and(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::Or(a, b) => VirExpr::or(inline_internal_lets(a), inline_internal_lets(b)),
        VirExpr::Implies(a, b) => {
            VirExpr::implies(inline_internal_lets(a), inline_internal_lets(b))
        }
        VirExpr::Ite(c, t, e) => VirExpr::ite(
            inline_internal_lets(c),
            inline_internal_lets(t),
            inline_internal_lets(e),
        ),
        VirExpr::Let { name, val, body } => {
            let inlined_val = inline_internal_lets(val);
            let inlined_body = inline_internal_lets(body);
            let should_inline = name.starts_with("__")
                && (expr_size(&inlined_val) <= 24 || count_var_uses(&inlined_body, name) <= 2);
            if should_inline {
                let mut subst = HashMap::new();
                subst.insert(name.clone(), inlined_val);
                inlined_body.substitute(&subst)
            } else {
                VirExpr::Let {
                    name: name.clone(),
                    val: Box::new(inlined_val),
                    body: Box::new(inlined_body),
                }
            }
        }
        VirExpr::Field { base, field } => VirExpr::Field {
            base: Box::new(inline_internal_lets(base)),
            field: field.clone(),
        },
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(inline_internal_lets(base)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), inline_internal_lets(v)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), inline_internal_lets(v)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args.iter().map(inline_internal_lets).collect(),
        },
        VirExpr::IsVariant { expr, tag } => VirExpr::IsVariant {
            expr: Box::new(inline_internal_lets(expr)),
            tag: tag.clone(),
        },
        VirExpr::CtorArg { expr, tag, index } => VirExpr::CtorArg {
            expr: Box::new(inline_internal_lets(expr)),
            tag: tag.clone(),
            index: *index,
        },
        VirExpr::Select { array, index } => {
            VirExpr::select(inline_internal_lets(array), inline_internal_lets(index))
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::store(
            inline_internal_lets(array),
            inline_internal_lets(index),
            inline_internal_lets(value),
        ),
        VirExpr::ForallRange { var, lo, hi, body } => VirExpr::ForallRange {
            var: var.clone(),
            lo: Box::new(inline_internal_lets(lo)),
            hi: Box::new(inline_internal_lets(hi)),
            body: Box::new(inline_internal_lets(body)),
        },
        VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
            array: Box::new(inline_internal_lets(array)),
            len: Box::new(inline_internal_lets(len)),
            target: *target,
        },
        VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
            array: Box::new(inline_internal_lets(array)),
            len: Box::new(inline_internal_lets(len)),
            field: field.clone(),
        },
        VirExpr::FnCall { name, args } => VirExpr::FnCall {
            name: name.clone(),
            args: args.iter().map(inline_internal_lets).collect(),
        },
    }
}

fn named_int_range(lo: &BigInt, hi: &BigInt) -> Option<&'static str> {
    let lo_s = lo.to_string();
    let hi_s = hi.to_string();
    match (lo_s.as_str(), hi_s.as_str()) {
        ("0", "255") => Some("UInt8 (0..=255)"),
        ("0", "65535") => Some("UInt16 (0..=65535)"),
        ("0", "4294967295") => Some("UInt32 (0..=UInt32::MAX)"),
        ("0", "18446744073709551615") => Some("UInt64 (0..=UInt64::MAX)"),
        ("0", "340282366920938463463374607431768211455") => Some("UInt128 (0..=UInt128::MAX)"),
        ("-128", "127") => Some("Int8 (-128..=127)"),
        ("-32768", "32767") => Some("Int16 (-32768..=32767)"),
        ("-2147483648", "2147483647") => Some("Int32 (Int32::MIN..=Int32::MAX)"),
        ("-9223372036854775808", "9223372036854775807") => Some("Int64 (Int64::MIN..=Int64::MAX)"),
        (
            "-170141183460469231731687303715884105728",
            "170141183460469231731687303715884105727",
        ) => Some("Int128 (Int128::MIN..=Int128::MAX)"),
        _ => None,
    }
}

/// Formats a VIR expression in concise, human-readable Demantoid syntax:
/// - Inlines synthetic `let __let_N` bindings
/// - Demangles `__while_x_1` -> `x`, `__old_x` -> `old(x)`, `__ret` -> `result`
/// - Recognizes integer range bounds (`0 <= x <= UInt64::MAX` -> `x in UInt64 (0..=UInt64::MAX)`)
/// - Uses precedence-aware parenthesization to avoid noisy double parentheses.
pub fn format_vir_human(expr: &VirExpr) -> String {
    let clean = inline_internal_lets(expr);
    fmt_prec(&clean, 0)
}

fn prec_of(e: &VirExpr) -> u8 {
    match e {
        VirExpr::Implies(_, _) => 1,
        VirExpr::Or(_, _) => 2,
        VirExpr::And(_, _) => 3,
        VirExpr::Eq(_, _)
        | VirExpr::Ne(_, _)
        | VirExpr::Lt(_, _)
        | VirExpr::Le(_, _)
        | VirExpr::Gt(_, _)
        | VirExpr::Ge(_, _) => 4,
        VirExpr::BitOr(_, _) => 5,
        VirExpr::BitXor(_, _) => 6,
        VirExpr::BitAnd(_, _) => 7,
        VirExpr::Shl(_, _) | VirExpr::Shr(_, _) => 8,
        VirExpr::Add(_, _) | VirExpr::Sub(_, _) => 9,
        VirExpr::Mul(_, _) | VirExpr::TDiv(_, _) | VirExpr::TMod(_, _) => 10,
        VirExpr::Neg(_) | VirExpr::Not(_) => 11,
        _ => 12,
    }
}

fn fmt_child(e: &VirExpr, min_prec: u8) -> String {
    let s = fmt_prec(e, min_prec);
    if prec_of(e) < min_prec {
        format!("({s})")
    } else {
        s
    }
}

fn fmt_prec(e: &VirExpr, _parent_prec: u8) -> String {
    match e {
        VirExpr::Int(n) => n.to_string(),
        VirExpr::Bool(b) => b.to_string(),
        VirExpr::Unit => "()".to_string(),
        VirExpr::Var(v) => demangle_var_display(v),
        VirExpr::Neg(a) => format!("-{}", fmt_child(a, 11)),
        VirExpr::Not(a) => format!("!{}", fmt_child(a, 11)),
        VirExpr::Add(a, b) => format!("{} + {}", fmt_child(a, 9), fmt_child(b, 9)),
        VirExpr::Sub(a, b) => format!("{} - {}", fmt_child(a, 9), fmt_child(b, 10)),
        VirExpr::Mul(a, b) => format!("{} * {}", fmt_child(a, 10), fmt_child(b, 10)),
        VirExpr::TDiv(a, b) => format!("{} / {}", fmt_child(a, 10), fmt_child(b, 11)),
        VirExpr::TMod(a, b) => format!("{} % {}", fmt_child(a, 10), fmt_child(b, 11)),
        VirExpr::BitAnd(a, b) => format!("{} & {}", fmt_child(a, 7), fmt_child(b, 7)),
        VirExpr::BitOr(a, b) => format!("{} | {}", fmt_child(a, 5), fmt_child(b, 5)),
        VirExpr::BitXor(a, b) => format!("{} ^ {}", fmt_child(a, 6), fmt_child(b, 6)),
        VirExpr::Shl(a, b) => format!("{} << {}", fmt_child(a, 8), fmt_child(b, 9)),
        VirExpr::Shr(a, b) => format!("{} >> {}", fmt_child(a, 8), fmt_child(b, 9)),
        VirExpr::Eq(a, b) => format!("{} == {}", fmt_child(a, 5), fmt_child(b, 5)),
        VirExpr::Ne(a, b) => format!("{} != {}", fmt_child(a, 5), fmt_child(b, 5)),
        VirExpr::Lt(a, b) => format!("{} < {}", fmt_child(a, 5), fmt_child(b, 5)),
        VirExpr::Le(a, b) => format!("{} <= {}", fmt_child(a, 5), fmt_child(b, 5)),
        VirExpr::Gt(a, b) => format!("{} > {}", fmt_child(a, 5), fmt_child(b, 5)),
        VirExpr::Ge(a, b) => format!("{} >= {}", fmt_child(a, 5), fmt_child(b, 5)),
        VirExpr::And(a, b) => {
            // Recognize `(lo <= x) && (x <= hi)` integer bounds / range checks
            if let (VirExpr::Le(lo, x1), VirExpr::Le(x2, hi)) = (a.as_ref(), b.as_ref()) {
                if x1 == x2 {
                    if let (VirExpr::Int(lo_n), VirExpr::Int(hi_n)) = (lo.as_ref(), hi.as_ref()) {
                        if let Some(ty_range) = named_int_range(lo_n, hi_n) {
                            return format!("{} within {ty_range}", fmt_prec(x1, 0));
                        }
                    }
                    return format!(
                        "{} <= {} <= {}",
                        fmt_child(lo, 5),
                        fmt_child(x1, 5),
                        fmt_child(hi, 5)
                    );
                }
            }
            // Recognize `(0 <= x) && (x < hi)` chained range
            if let (VirExpr::Le(lo, x1), VirExpr::Lt(x2, hi)) = (a.as_ref(), b.as_ref()) {
                if x1 == x2 {
                    return format!(
                        "{} <= {} < {}",
                        fmt_child(lo, 5),
                        fmt_child(x1, 5),
                        fmt_child(hi, 5)
                    );
                }
            }
            format!("{} && {}", fmt_child(a, 3), fmt_child(b, 3))
        }
        VirExpr::Or(a, b) => format!("{} || {}", fmt_child(a, 2), fmt_child(b, 2)),
        VirExpr::Implies(a, b) => format!("{} ==> {}", fmt_child(a, 2), fmt_child(b, 1)),
        VirExpr::Ite(c, t, f) => {
            format!(
                "if {} then {} else {}",
                fmt_prec(c, 0),
                fmt_prec(t, 0),
                fmt_prec(f, 0)
            )
        }
        VirExpr::Let { name, val, body } => {
            format!(
                "let {} = {}; {}",
                demangle_var_display(name),
                fmt_prec(val, 0),
                fmt_prec(body, 0)
            )
        }
        VirExpr::Field { base, field } => format!("{}.{field}", fmt_child(base, 12)),
        VirExpr::StructUpdate { base, updates } => {
            let parts: Vec<String> = updates
                .iter()
                .map(|(k, v)| format!("{k}: {}", fmt_prec(v, 0)))
                .collect();
            format!("{} with {{ {} }}", fmt_child(base, 12), parts.join(", "))
        }
        VirExpr::StructLit { name, fields } => {
            let parts: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{k}: {}", fmt_prec(v, 0)))
                .collect();
            format!("{name}({})", parts.join(", "))
        }
        VirExpr::Ctor { tag, args } => {
            if args.is_empty() {
                tag.clone()
            } else {
                let parts: Vec<String> = args.iter().map(|a| fmt_prec(a, 0)).collect();
                format!("{tag}({})", parts.join(", "))
            }
        }
        VirExpr::IsVariant { expr, tag } => format!("{} is {tag}", fmt_child(expr, 12)),
        VirExpr::CtorArg { expr, tag, index } => {
            format!("{tag}.{index}({})", fmt_prec(expr, 0))
        }
        VirExpr::Select { array, index } => {
            format!("{}[{}]", fmt_child(array, 12), fmt_prec(index, 0))
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            format!(
                "store({}, {}, {})",
                fmt_prec(array, 0),
                fmt_prec(index, 0),
                fmt_prec(value, 0)
            )
        }
        VirExpr::ForallRange { var, lo, hi, body } => {
            format!(
                "forall {} in {}..{}: {}",
                demangle_var_display(var),
                fmt_prec(lo, 0),
                fmt_prec(hi, 0),
                fmt_prec(body, 0)
            )
        }
        VirExpr::CountBool { array, len, target } => {
            format!(
                "count_bool({}, {}, {target})",
                fmt_prec(array, 0),
                fmt_prec(len, 0)
            )
        }
        VirExpr::SeqSum { array, len, field } => match field {
            Some(fld) => format!("seq_sum({}, {}, .{fld})", fmt_prec(array, 0), fmt_prec(len, 0)),
            None => format!("seq_sum({}, {})", fmt_prec(array, 0), fmt_prec(len, 0)),
        },
        VirExpr::FnCall { name, args } => {
            let parts: Vec<String> = args.iter().map(|a| fmt_prec(a, 0)).collect();
            format!("{name}({})", parts.join(", "))
        }
        VirExpr::Opaque(tag) => format!("<opaque:{tag}>"),
    }
}

/// Checks if a counterexample list has any user-visible entries after demangling.
pub fn has_visible_counterexample(cex: &[(String, String)]) -> bool {
    let mut seen = HashSet::new();
    for (k, _) in cex {
        if let Some(clean) = demangle_var_name(k) {
            seen.insert(clean);
        }
    }
    !seen.is_empty() || !cex.is_empty()
}

/// Scans `assumptions` and `goal` for any `VirExpr::Opaque(tag)` nodes and returns
/// deduplicated, human-readable explanations of what the verifier treated as opaque/unknown.
pub fn collect_opaque_reasons(assumptions: &[VirExpr], goal: &VirExpr) -> Vec<String> {
    let mut tags = Vec::new();
    let mut seen = HashSet::new();
    for a in assumptions {
        collect_opaque_tags(a, &mut tags);
    }
    collect_opaque_tags(goal, &mut tags);

    let mut reasons = Vec::new();
    for tag in tags {
        let desc = describe_opaque_tag(&tag);
        if seen.insert(desc.clone()) {
            reasons.push(desc);
        }
    }
    reasons
}

fn describe_opaque_tag(tag: &str) -> String {
    let base = tag.strip_prefix("__").unwrap_or(tag);
    if let Some(rest) = base
        .strip_prefix("post_while_")
        .or_else(|| base.strip_prefix("while_"))
        .or_else(|| base.strip_prefix("loop_"))
    {
        let var = strip_numeric_suffix(rest);
        if matches!(var, "ret" | "brk" | "nxt") {
            return "early `return`/`break`/`next` inside a loop".to_string();
        }
        return format!("loop-modified variable `{var}` (unannotated `while` loop)");
    }
    if let Some(rest) = base.strip_prefix("cond_mut_") {
        let var = strip_numeric_suffix(rest);
        return format!("mutation of `{var}` inside a loop condition");
    }
    if base == "in" || base.starts_with("in_") {
        return "membership check (`in`)".to_string();
    }
    if base == "coalesce" || base.starts_with("coalesce_") {
        return "null-coalescing assignment (`??=`)".to_string();
    }
    if base == "if_bind" || base.starts_with("if_bind_") {
        return "pattern-binding condition (`if let`)".to_string();
    }
    if base == "pat_match" || base.starts_with("pat_match_") {
        return "unsupported pattern match arm".to_string();
    }
    if base.starts_with("for_ret") || base.starts_with("expr_ret") || base.starts_with("sub_ret") {
        return "early `return` inside a loop or sub-expression".to_string();
    }
    if base.starts_with("expr_brk")
        || base.starts_with("expr_nxt")
        || base.starts_with("sub_brk")
        || base.starts_with("sub_nxt")
    {
        return "`break`/`next` control flow inside a sub-expression".to_string();
    }
    if base == "or_ok" || base.starts_with("or_ok_") {
        return "`or` fallback expression".to_string();
    }
    if let Some(rest) = base.strip_prefix("merge_") {
        let var = strip_numeric_suffix(rest);
        return format!("merged branch value for `{var}`");
    }
    format!("unmodeled expression (`{base}`)")
}

fn collect_opaque_tags(e: &VirExpr, out: &mut Vec<String>) {
    match e {
        VirExpr::Opaque(tag) => out.push(tag.clone()),
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) => {}
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => collect_opaque_tags(a, out),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b)
        | VirExpr::Select { array: a, index: b } => {
            collect_opaque_tags(a, out);
            collect_opaque_tags(b, out);
        }
        VirExpr::Ite(c, t, f) => {
            collect_opaque_tags(c, out);
            collect_opaque_tags(t, out);
            collect_opaque_tags(f, out);
        }
        VirExpr::Let { val, body, .. } => {
            collect_opaque_tags(val, out);
            collect_opaque_tags(body, out);
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            collect_opaque_tags(array, out);
            collect_opaque_tags(index, out);
            collect_opaque_tags(value, out);
        }
        VirExpr::StructUpdate { base, updates } => {
            collect_opaque_tags(base, out);
            for (_, v) in updates {
                collect_opaque_tags(v, out);
            }
        }
        VirExpr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_opaque_tags(v, out);
            }
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            for a in args {
                collect_opaque_tags(a, out);
            }
        }
        VirExpr::ForallRange { lo, hi, body, .. } => {
            collect_opaque_tags(lo, out);
            collect_opaque_tags(hi, out);
            collect_opaque_tags(body, out);
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            collect_opaque_tags(array, out);
            collect_opaque_tags(len, out);
        }
    }
}
