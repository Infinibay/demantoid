use std::collections::HashMap;

use demantoid_ast::*;
use demantoid_typeck::{CheckedProgram, Ty};

use super::types::SharedIndex;

pub(crate) fn type_expr_name(ty: &TypeExpr) -> String {
    match &ty.kind {
        TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
        TypeKind::Any(inner)
        | TypeKind::Mut(inner)
        | TypeKind::Optional(inner)
        | TypeKind::Indirect(inner) => {
            type_expr_name(inner)
        }
        _ => String::new(),
    }
}

pub(super) fn resolve_simple_ty(ty: &TypeExpr, checked: &CheckedProgram) -> Ty {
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
                "StrView" => Ty::Str,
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
                "PoolCursor" => Ty::PoolCursor(Box::new(Ty::Unknown)),
                "Handle" => Ty::Handle(Box::new(Ty::Unknown)),
                "Box" if !checked.structs.contains_key("Box") => {
                    let inner = args
                        .first()
                        .and_then(|a| match a {
                            TypeArg::Type(t) => Some(resolve_simple_ty(t, checked)),
                            _ => None,
                        })
                        .unwrap_or(Ty::Unknown);
                    Ty::Box(Box::new(inner))
                }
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
        TypeKind::Indirect(inner) => Ty::Box(Box::new(resolve_simple_ty(inner, checked))),
        TypeKind::Mut(inner) => resolve_simple_ty(inner, checked),
        TypeKind::Tuple(elems) => {
            Ty::Tuple(elems.iter().map(|t| resolve_simple_ty(t, checked)).collect())
        }
        TypeKind::Fn { params, ret } => Ty::Fn {
            params: params
                .iter()
                .map(|t| resolve_simple_ty(t, checked))
                .collect(),
            ret: Box::new(resolve_simple_ty(ret, checked)),
        },
        _ => Ty::Unknown,
    }
}

pub(super) fn is_scalar_ty(ty: &Ty) -> bool {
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

pub(super) fn is_int_ty(ty: &Ty) -> bool {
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

pub(super) fn is_impure_capability_ty(ty: &Ty) -> bool {
    match ty.base_ty() {
        Ty::Region | Ty::Pool(_) | Ty::Shared(_) | Ty::RawPtr | Ty::CStr | Ty::Fn { .. } => true,
        Ty::Struct { name, .. } => matches!(
            name.as_str(),
            "Clock" | "Env" | "File" | "Ffi" | "Region" | "Arena" | "TaskScope" | "Rng" | "Rand"
                | "Mem" | "Atomic"
        ),
        _ => false,
    }
}

pub(super) fn is_droppable_ty(ty: &Ty, index: &SharedIndex<'_>) -> bool {
    match ty.base_ty() {
        Ty::String
        | Ty::Array(_)
        | Ty::Map(_, _)
        | Ty::Pool(_)
        | Ty::Box(_)
        | Ty::Shared(_)
        | Ty::Region
        | Ty::Path => true,
        Ty::Struct { name, is_view } => !*is_view && index.droppable_types.contains(name),
        Ty::Option(inner) => is_droppable_ty(inner, index),
        Ty::Result(ok, err) => is_droppable_ty(ok, index) || is_droppable_ty(err, index),
        Ty::Tuple(elems) => elems.iter().any(|t| is_droppable_ty(t, index)),
        _ => false,
    }
}

pub(super) fn is_pure_math_method(name: &str) -> bool {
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

pub(super) fn is_readonly_aggregate_method(name: &str) -> bool {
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

pub(super) fn is_impure_builtin_name(name: &str) -> bool {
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

pub(super) fn is_impure_module_or_type(name: &str) -> bool {
    matches!(
        name,
        "Clock"
            | "Shared"
            | "Env"
            | "File"
            | "Ffi"
            | "Mem"
            | "Atomic"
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
    )
}

pub(super) fn type_expr_mentions_trait(
    ty: &TypeExpr,
    traits: &HashMap<String, demantoid_typeck::TraitInfo>,
) -> bool {
    match &ty.kind {
        TypeKind::Named { path, args } => {
            path.last().is_some_and(|n| traits.contains_key(n))
                || args.iter().any(|a| match a {
                    TypeArg::Type(t) => type_expr_mentions_trait(t, traits),
                    TypeArg::ConstExpr(_) => false,
                })
        }
        TypeKind::Optional(inner) | TypeKind::Mut(inner) | TypeKind::Indirect(inner) => {
            type_expr_mentions_trait(inner, traits)
        }
        TypeKind::Tuple(ts) | TypeKind::Sum(ts) => {
            ts.iter().any(|t| type_expr_mentions_trait(t, traits))
        }
        TypeKind::Fn { params, ret } => {
            params.iter().any(|t| type_expr_mentions_trait(t, traits))
                || type_expr_mentions_trait(ret, traits)
        }
        TypeKind::Any(_) => true,
    }
}

pub(super) fn is_builtin_readonly_aggregate_ty(ty: &Ty) -> bool {
    matches!(
        ty.base_ty(),
        Ty::Array(_)
            | Ty::FixedArray(_, _)
            | Ty::Bytes
            | Ty::Str
            | Ty::String
            | Ty::Option(_)
            | Ty::Result(_, _)
    )
}
