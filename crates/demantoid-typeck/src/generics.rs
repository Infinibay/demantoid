use std::collections::HashMap;

use demantoid_ast::*;

use crate::{Checker, FnSig, Ty};

impl Checker {
    pub(crate) fn unify_type_param(
        &mut self,
        param_ty: &Ty,
        arg_ty: &Ty,
        subst: &mut HashMap<String, Ty>,
        fn_name: &str,
        span: Span,
    ) {
        if matches!(arg_ty, Ty::Unknown) {
            return;
        }
        match param_ty {
            Ty::TypeParam(tp) => {
                if let Some(existing) = subst.get(tp).cloned() {
                    if !matches!(existing, Ty::Unknown | Ty::TypeParam(_))
                        && !matches!(arg_ty, Ty::TypeParam(_))
                        && !arg_ty.can_coerce_to(&existing)
                        && !existing.can_coerce_to(arg_ty)
                    {
                        let exp_s = existing.display_name();
                        let got_s = arg_ty.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "type mismatch for generic parameter `{tp}` in call to `{fn_name}`: inferred `{exp_s}` and `{got_s}`"
                                ),
                                span,
                            )
                            .with_code("T0010")
                            .with_label(format!("conflicting type `{got_s}` for `{tp}` (previously `{exp_s}`)"))
                            .with_help(format!(
                                "ensure all arguments for `{tp}` have compatible types, or convert explicitly"
                            )),
                        );
                    }
                } else if !matches!(arg_ty, Ty::TypeParam(_)) {
                    subst.insert(tp.clone(), arg_ty.clone());
                }
            }
            Ty::Array(p_in) => {
                if let Ty::Array(a_in) = arg_ty.base_ty() {
                    self.unify_type_param(p_in, a_in, subst, fn_name, span);
                }
            }
            Ty::FixedArray(p_in, _) => {
                if let Ty::FixedArray(a_in, _) = arg_ty.base_ty() {
                    self.unify_type_param(p_in, a_in, subst, fn_name, span);
                }
            }
            Ty::Option(p_in) => match arg_ty.base_ty() {
                Ty::Option(a_in) => self.unify_type_param(p_in, a_in, subst, fn_name, span),
                other => self.unify_type_param(p_in, other, subst, fn_name, span),
            },
            Ty::Result(p_ok, p_err) => {
                if let Ty::Result(a_ok, a_err) = arg_ty.base_ty() {
                    self.unify_type_param(p_ok, a_ok, subst, fn_name, span);
                    self.unify_type_param(p_err, a_err, subst, fn_name, span);
                }
            }
            Ty::Map(p_k, p_v) => {
                if let Ty::Map(a_k, a_v) = arg_ty.base_ty() {
                    self.unify_type_param(p_k, a_k, subst, fn_name, span);
                    self.unify_type_param(p_v, a_v, subst, fn_name, span);
                }
            }
            Ty::Pool(p_in) => {
                if let Ty::Pool(a_in) = arg_ty.base_ty() {
                    self.unify_type_param(p_in, a_in, subst, fn_name, span);
                }
            }
            Ty::PoolCursor(p_in) => {
                if let Ty::PoolCursor(a_in) = arg_ty.base_ty() {
                    self.unify_type_param(p_in, a_in, subst, fn_name, span);
                }
            }
            Ty::Shared(p_in) => {
                if let Ty::Shared(a_in) = arg_ty.base_ty() {
                    self.unify_type_param(p_in, a_in, subst, fn_name, span);
                }
            }
            Ty::Box(p_in) => match arg_ty.base_ty() {
                Ty::Box(a_in) => self.unify_type_param(p_in, a_in, subst, fn_name, span),
                other => self.unify_type_param(p_in, other, subst, fn_name, span),
            },
            Ty::Handle(p_in) => {
                if let Ty::Handle(a_in) = arg_ty.base_ty() {
                    self.unify_type_param(p_in, a_in, subst, fn_name, span);
                }
            }
            Ty::Tuple(p_elems) => {
                if let Ty::Tuple(a_elems) = arg_ty.base_ty() {
                    for (pe, ae) in p_elems.iter().zip(a_elems.iter()) {
                        self.unify_type_param(pe, ae, subst, fn_name, span);
                    }
                }
            }
            Ty::Fn {
                params: p_params,
                ret: p_ret,
            } => {
                if let Ty::Fn {
                    params: a_params,
                    ret: a_ret,
                } = arg_ty.base_ty()
                {
                    for (pp, ap) in p_params.iter().zip(a_params.iter()) {
                        self.unify_type_param(pp, ap, subst, fn_name, span);
                    }
                    self.unify_type_param(p_ret, a_ret, subst, fn_name, span);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn infer_generic_subst(
        &mut self,
        sig: &FnSig,
        args: &[Arg],
        arg_tys: &[Ty],
        subst: &mut HashMap<String, Ty>,
        call_span: Span,
    ) {
        let n_params = sig.params.len();
        let mut used = vec![false; n_params];
        let mut pos_idx = 0usize;
        for (arg, arg_ty) in args.iter().zip(arg_tys.iter()) {
            let idx_opt = if let Some(aname) = &arg.name {
                sig.params.iter().position(|(_, p, _)| p == aname)
            } else {
                while pos_idx < n_params && used[pos_idx] {
                    pos_idx += 1;
                }
                if pos_idx < n_params {
                    let i = pos_idx;
                    pos_idx += 1;
                    Some(i)
                } else {
                    None
                }
            };
            if let Some(idx) = idx_opt {
                used[idx] = true;
                let param_ty = &sig.params[idx].2;
                self.unify_type_param(param_ty, arg_ty, subst, &sig.name, arg.span);
            } else {
                let _ = call_span;
            }
        }
    }

    pub(crate) fn concrete_type_name(ty: &Ty) -> Option<&str> {
        match ty.base_ty() {
            Ty::Int128 => Some("Int128"),
            Ty::Int64 => Some("Int64"),
            Ty::Int32 => Some("Int32"),
            Ty::Int16 => Some("Int16"),
            Ty::Int8 => Some("Int8"),
            Ty::UInt128 => Some("UInt128"),
            Ty::UInt64 => Some("UInt64"),
            Ty::UInt32 => Some("UInt32"),
            Ty::UInt16 => Some("UInt16"),
            Ty::UInt8 => Some("UInt8"),
            Ty::Float64 => Some("Float64"),
            Ty::Float32 => Some("Float32"),
            Ty::Float16 => Some("Float16"),
            Ty::BFloat16 => Some("BFloat16"),
            Ty::Bool => Some("Bool"),
            Ty::Char => Some("Char"),
            Ty::String => Some("String"),
            Ty::Str => Some("Str"),
            Ty::Bytes => Some("Bytes"),
            Ty::Struct { name, .. } => Some(name.as_str()),
            Ty::Enum(name) => Some(name.as_str()),
            _ => None,
        }
    }

    pub(crate) fn is_builtin_prelude_trait_satisfied(ty: &Ty, trait_name: &str) -> bool {
        matches!(
            (ty.base_ty(), trait_name),
            (
                Ty::Int128
                    | Ty::Int64
                    | Ty::Int32
                    | Ty::Int16
                    | Ty::Int8
                    | Ty::UInt128
                    | Ty::UInt64
                    | Ty::UInt32
                    | Ty::UInt16
                    | Ty::UInt8
                    | Ty::Float64
                    | Ty::Float32
                    | Ty::Float16
                    | Ty::BFloat16
                    | Ty::Bool
                    | Ty::Char
                    | Ty::String
                    | Ty::Str,
                "Equatable" | "Comparable" | "Hashable" | "Printable" | "Debug" | "Default" | "Clone"
            ) | (
                Ty::Int128
                    | Ty::Int64
                    | Ty::Int32
                    | Ty::Int16
                    | Ty::Int8
                    | Ty::UInt128
                    | Ty::UInt64
                    | Ty::UInt32
                    | Ty::UInt16
                    | Ty::UInt8
                    | Ty::Float64
                    | Ty::Float32
                    | Ty::Float16
                    | Ty::BFloat16,
                "Add" | "Sub" | "Mul" | "Div" | "Rem" | "Neg"
            ) | (
                Ty::Int128
                    | Ty::Int64
                    | Ty::Int32
                    | Ty::Int16
                    | Ty::Int8
                    | Ty::UInt128
                    | Ty::UInt64
                    | Ty::UInt32
                    | Ty::UInt16
                    | Ty::UInt8,
                "BitAnd" | "BitOr" | "BitXor" | "Shl" | "Shr"
            ) | (Ty::String | Ty::Str, "Add")
            | (Ty::Shared(_) | Ty::Box(_), "Clone")
        )
    }

    pub(crate) fn check_generic_bounds(
        &mut self,
        generics: &[GenericParam],
        subst: &HashMap<String, Ty>,
        fn_name: &str,
        span: Span,
    ) {
        for gp in generics {
            if let GenericParam::Type { name, bounds, .. } = gp {
                let Some(concrete_ty) = subst.get(name) else {
                    continue;
                };
                let Some(tname) = Self::concrete_type_name(concrete_ty) else {
                    continue;
                };
                for bound in bounds {
                    let bound_names: Vec<String> = match &bound.kind {
                        TypeKind::Sum(parts) => parts.iter().map(|p| self.type_name(p)).collect(),
                        _ => vec![self.type_name(bound)],
                    };
                    for bname in bound_names {
                        if bname.is_empty() {
                            continue;
                        }
                        if bname != "Clone" && !self.traits.contains_key(&bname) {
                            continue;
                        }
                        let ok = self
                            .trait_impls
                            .get(tname)
                            .is_some_and(|s| s.contains(&bname))
                            || Self::is_builtin_prelude_trait_satisfied(concrete_ty, &bname)
                            || (bname == "Clone"
                                && self
                                    .methods
                                    .contains_key(&(tname.to_string(), "clone".to_string())))
                            || (bname == "Iterator"
                                && self
                                    .methods
                                    .contains_key(&(tname.to_string(), "next!".to_string())));
                        if !ok {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "type `{tname}` does not satisfy trait bound `{bname}` for generic parameter `{name}` in call to `{fn_name}`"
                                    ),
                                    span,
                                )
                                .with_code("T0007")
                                .with_label(format!("`{tname}` does not implement `{bname}`"))
                                .with_help(format!(
                                    "add `impl {bname} for {tname}` (or derive it with `#[derive({bname})]`) before calling `{fn_name}`"
                                )),
                            );
                        }
                    }
                }
            }
        }
    }
}
