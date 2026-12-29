//! Deterministic AST expansion for `#[derive(...)]` on `struct` and `enum` declarations.
//!
//! Supported derivable traits:
//! - `Equatable`  (`pub def equals?(other: Self) -> Bool`)
//! - `Comparable` (`pub def compare(other: Self) -> Int64`)
//! - `Hashable`   (`pub def hash64 -> UInt64`)
//! - `Debug`      (`pub def inspect -> String`)
//! - `Default`    (`pub def default -> Self`)
//! - `Clone`      (`pub def clone -> Self`)

use std::collections::HashSet;

use crate::{
    Arg, BinOp, Diagnostic, EnumDecl, EnumVariant, Expr, ExprKind, FnBody, FnDecl,
    FnModifiers, GenericParam, ImplDecl, Item, ItemKind, MatchArm, Param, ParamMode, Pattern,
    PostfixGuard, Program, ReturnSpec, Span, Stmt, StmtKind, StringPart, StructDecl,
    TypeAliasDecl, TypeArg, TypeExpr, TypeKind,
};

const SUPPORTED_DERIVES: &[&str] = &[
    "Equatable",
    "Comparable",
    "Hashable",
    "Debug",
    "Default",
    "Clone",
    "Serialize",
    "Deserialize",
];

/// Expands all `#[derive(...)]` attributes in `program` (recursively into nested modules)
/// into explicit `impl Trait for Type` items.
///
/// This pass is idempotent: processed `#[derive(...)]` attributes are stripped from the
/// item's attribute list so re-running `expand_derives` is a no-op.
pub fn expand_derives(program: &mut Program) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    expand_items(&mut program.items, &mut errors);
    errors
}

fn expand_items(items: &mut Vec<Item>, errors: &mut Vec<Diagnostic>) {
    // Track types that already define an inherent `try_new` method so
    // refinement `try_new` synthesis never collides with user code and stays idempotent.
    let mut existing_try_new: HashSet<String> = HashSet::new();
    for item in items.iter() {
        if let ItemKind::Impl(imp) = &item.kind {
            if imp.trait_ty.is_none() && imp.methods.iter().any(|m| m.name == "try_new") {
                if let TypeKind::Named { path, .. } = &imp.target_ty.kind {
                    if let Some(name) = path.last() {
                        existing_try_new.insert(name.clone());
                    }
                }
            }
        }
    }

    let mut out = Vec::with_capacity(items.len());
    for mut item in items.drain(..) {
        if let ItemKind::Module(ref mut m) = item.kind {
            expand_items(&mut m.items, errors);
        }

        let mut derive_attrs = Vec::new();
        let mut kept_attrs = Vec::with_capacity(item.attrs.len());
        for attr in item.attrs.drain(..) {
            if attr.name == "derive" {
                derive_attrs.push(attr);
            } else {
                kept_attrs.push(attr);
            }
        }
        item.attrs = kept_attrs;

        // Auto-synthesize `Type.try_new(val: Base) -> Result[Type, String]` for refinement type aliases.
        if let ItemKind::TypeAlias(ta) = &item.kind {
            if let Some(pred) = &ta.refinement {
                if derive_attrs.is_empty() && existing_try_new.insert(ta.name.clone()) {
                    let synth = synthesize_refinement_try_new(ta, pred, item.span);
                    out.push(item);
                    out.push(synth);
                    continue;
                }
            }
        }

        if derive_attrs.is_empty() {
            out.push(item);
            continue;
        }

        let mut generated = Vec::new();
        let mut seen = HashSet::new();

        match &item.kind {
            ItemKind::Struct(st) => {
                for attr in &derive_attrs {
                    if attr.args.is_empty() {
                        errors.push(empty_derive_diag(attr.span));
                        continue;
                    }
                    for trait_name in &attr.args {
                        if !SUPPORTED_DERIVES.contains(&trait_name.as_str()) {
                            errors.push(unknown_derive_diag(trait_name, attr.span));
                            continue;
                        }
                        if !seen.insert(trait_name.clone()) {
                            errors.push(duplicate_derive_diag(trait_name, "struct", &st.name, attr.span));
                            continue;
                        }
                        if let Some(impl_item) = derive_for_struct(st, trait_name, attr.span) {
                            generated.push(impl_item);
                        }
                    }
                }
            }
            ItemKind::Enum(en) => {
                for attr in &derive_attrs {
                    if attr.args.is_empty() {
                        errors.push(empty_derive_diag(attr.span));
                        continue;
                    }
                    for trait_name in &attr.args {
                        if !SUPPORTED_DERIVES.contains(&trait_name.as_str()) {
                            errors.push(unknown_derive_diag(trait_name, attr.span));
                            continue;
                        }
                        if !seen.insert(trait_name.clone()) {
                            errors.push(duplicate_derive_diag(trait_name, "enum", &en.name, attr.span));
                            continue;
                        }
                        match derive_for_enum(en, trait_name, attr.span) {
                            Ok(impl_item) => generated.push(impl_item),
                            Err(diag) => errors.push(diag),
                        }
                    }
                }
            }
            _ => {
                for attr in &derive_attrs {
                    errors.push(
                        Diagnostic::new(
                            "`#[derive(...)]` is only supported on `struct` and `enum` declarations",
                            attr.span,
                        )
                        .with_code("D0004")
                        .with_label("cannot apply `#[derive(...)]` to this item")
                        .with_help("move `#[derive(...)]` directly above a `struct` or `enum` declaration, or write a manual `impl Trait for Type` block"),
                    );
                }
            }
        }

        out.push(item);
        out.extend(generated);
    }
    *items = out;
}

fn empty_derive_diag(span: Span) -> Diagnostic {
    Diagnostic::new("`#[derive(...)]` requires at least one trait name", span)
        .with_code("D0001")
        .with_label("empty derive list")
        .with_help(format!(
            "specify one or more derivable traits, e.g. `#[derive(Eq, Clone)]` (supported: {})",
            SUPPORTED_DERIVES.join(", ")
        ))
}

fn unknown_derive_diag(trait_name: &str, span: Span) -> Diagnostic {
    let hint = match trait_name {
        "PartialEq" => "did you mean `Eq`? ".to_string(),
        "PartialOrd" => "did you mean `Ord`? ".to_string(),
        "Display" | "ToString" => "did you mean `Show`? ".to_string(),
        "Copy" => "Demantoid uses MVS value semantics automatically; use `Clone` for explicit cloning. ".to_string(),
        _ => String::new(),
    };
    Diagnostic::new(
        format!(
            "unknown or non-derivable trait `{trait_name}` in `#[derive(...)]` (supported: {})",
            SUPPORTED_DERIVES.join(", ")
        ),
        span,
    )
    .with_code("D0002")
    .with_label(format!("`{trait_name}` cannot be derived"))
    .with_help(format!(
        "{hint}supported `#[derive(...)]` traits are: {}",
        SUPPORTED_DERIVES.join(", ")
    ))
}

fn duplicate_derive_diag(trait_name: &str, kind: &str, name: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        format!("duplicate trait `{trait_name}` in `#[derive(...)]` on {kind} `{name}`"),
        span,
    )
    .with_code("D0003")
    .with_label(format!("`{trait_name}` is already derived on `{name}`"))
    .with_help(format!("remove the duplicate `{trait_name}` from `#[derive(...)]`"))
}

// ============================================================
// AST Builder Helpers
// ============================================================

fn named_ty(name: &str, span: Span) -> TypeExpr {
    TypeExpr {
        kind: TypeKind::Named {
            path: vec![name.to_string()],
            args: Vec::new(),
        },
        span,
    }
}

fn target_ty_expr(name: &str, generics: &[GenericParam], span: Span) -> TypeExpr {
    let args = generics
        .iter()
        .map(|gp| match gp {
            GenericParam::Type { name: g, .. } => TypeArg::Type(named_ty(g, span)),
            GenericParam::Const { name: g, .. } => TypeArg::ConstExpr(ident(g, span)),
        })
        .collect();
    TypeExpr {
        kind: TypeKind::Named {
            path: vec![name.to_string()],
            args,
        },
        span,
    }
}

fn bounded_generics(generics: &[GenericParam], trait_name: &str, span: Span) -> Vec<GenericParam> {
    generics
        .iter()
        .map(|gp| match gp {
            GenericParam::Type {
                name,
                bounds,
                span: gspan,
            } => {
                let mut new_bounds = bounds.clone();
                new_bounds.push(named_ty(trait_name, span));
                GenericParam::Type {
                    name: name.clone(),
                    bounds: new_bounds,
                    span: *gspan,
                }
            }
            GenericParam::Const { .. } => gp.clone(),
        })
        .collect()
}

fn expr(kind: ExprKind, span: Span) -> Expr {
    Expr { kind, span }
}

fn stmt(kind: StmtKind, span: Span) -> Stmt {
    Stmt {
        attrs: Vec::new(),
        kind,
        span,
    }
}

fn ident(name: &str, span: Span) -> Expr {
    expr(ExprKind::Ident(name.to_string()), span)
}

fn field_ref(name: &str, span: Span) -> Expr {
    expr(ExprKind::FieldRef(name.to_string()), span)
}

fn field_access(base: Expr, field: &str, span: Span) -> Expr {
    expr(
        ExprKind::FieldAccess {
            base: Box::new(base),
            field: field.to_string(),
            safe_nav: false,
        },
        span,
    )
}

fn method_call(receiver: Expr, method: &str, args: Vec<Expr>, span: Span) -> Expr {
    let callee = field_access(receiver, method, span);
    expr(
        ExprKind::Call {
            callee: Box::new(callee),
            type_args: Vec::new(),
            args: args
                .into_iter()
                .map(|value| Arg {
                    name: None,
                    value,
                    span,
                })
                .collect(),
            block: None,
        },
        span,
    )
}

fn binop(op: BinOp, left: Expr, right: Expr, span: Span) -> Expr {
    expr(
        ExprKind::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        span,
    )
}

fn int_lit(s: &str, span: Span) -> Expr {
    expr(ExprKind::IntLit(s.to_string()), span)
}

fn bool_lit(b: bool, span: Span) -> Expr {
    expr(ExprKind::BoolLit(b), span)
}

fn str_lit(s: &str, span: Span) -> Expr {
    expr(ExprKind::StringLit(s.to_string()), span)
}

fn return_if(val: Expr, cond: Expr, span: Span) -> Stmt {
    stmt(
        StmtKind::Return {
            value: Some(val),
            guard: Some(PostfixGuard::If(cond)),
        },
        span,
    )
}

fn assign_ident(name: &str, val: Expr, span: Span) -> Stmt {
    stmt(
        StmtKind::Assign {
            target: crate::AssignTarget::Expr(ident(name, span)),
            op: crate::AssignOp::Assign,
            value: val,
        },
        span,
    )
}

fn make_impl_item(
    generics: Vec<GenericParam>,
    trait_name: &str,
    target_ty: TypeExpr,
    method: FnDecl,
    span: Span,
) -> Item {
    Item {
        attrs: Vec::new(),
        kind: ItemKind::Impl(ImplDecl {
            generics,
            trait_ty: Some(named_ty(trait_name, span)),
            target_ty,
            via: None,
            delegates: Vec::new(),
            methods: vec![method],
        }),
        span,
    }
}

fn pub_method(
    name: &str,
    params: Vec<Param>,
    ret_ty: TypeExpr,
    body_stmts: Vec<Stmt>,
    span: Span,
) -> FnDecl {
    FnDecl {
        attrs: Vec::new(),
        modifiers: FnModifiers {
            is_pub: true,
            ..Default::default()
        },
        name: name.to_string(),
        generics: Vec::new(),
        params,
        ret: Some(ReturnSpec {
            binding: None,
            ffi_ownership: None,
            ty: ret_ty,
        }),
        extern_alias: None,
        contracts: Vec::new(),
        body: Some(FnBody::Block(body_stmts)),
        span,
    }
}

fn other_self_param(span: Span) -> Param {
    Param::Regular {
        mode: ParamMode::Borrow,
        ffi_ownership: None,
        name: "other".to_string(),
        ty: named_ty("Self", span),
        default: None,
        span,
    }
}

fn simple_type_name(ty: &TypeExpr) -> Option<&str> {
    match &ty.kind {
        TypeKind::Named { path, args } if args.is_empty() && path.len() == 1 => {
            Some(path[0].as_str())
        }
        _ => None,
    }
}

fn is_copy_primitive_type(ty: &TypeExpr) -> bool {
    matches!(
        simple_type_name(ty),
        Some(
            "Int128"
                | "Int64"
                | "Int32"
                | "Int16"
                | "Int8"
                | "UInt128"
                | "UInt64"
                | "UInt32"
                | "UInt16"
                | "UInt8"
                | "Float64"
                | "Float32"
                | "Float16"
                | "BFloat16"
                | "Bool"
                | "Char"
                | "StrView"
                | "Str"
                | "Bytes"
        )
    )
}

fn is_int_primitive_type(ty: &TypeExpr) -> bool {
    matches!(
        simple_type_name(ty),
        Some(
            "Int128"
                | "Int64"
                | "Int32"
                | "Int16"
                | "Int8"
                | "UInt128"
                | "UInt64"
                | "UInt32"
                | "UInt16"
                | "UInt8"
                | "Char"
        )
    )
}

fn is_direct_interp_primitive(ty: &TypeExpr) -> bool {
    matches!(
        simple_type_name(ty),
        Some(
            "Int128"
                | "Int64"
                | "Int32"
                | "Int16"
                | "Int8"
                | "UInt128"
                | "UInt64"
                | "UInt32"
                | "UInt16"
                | "UInt8"
                | "Float64"
                | "Float32"
                | "Float16"
                | "BFloat16"
                | "Bool"
                | "Char"
        )
    )
}

fn is_string_type(ty: &TypeExpr) -> bool {
    matches!(simple_type_name(ty), Some("String" | "StrView" | "Str"))
}

fn is_scalar_or_string_type(ty: &TypeExpr) -> bool {
    is_direct_interp_primitive(ty) || is_string_type(ty)
}

fn hash_expr_for_val(val: Expr, ty: &TypeExpr, span: Span) -> Expr {
    if matches!(simple_type_name(ty), Some("Int128" | "UInt128")) {
        let lo = method_call(val.clone(), "to_u64", Vec::new(), span);
        let hi = method_call(
            binop(BinOp::Shr, val, int_lit("64", span), span),
            "to_u64",
            Vec::new(),
            span,
        );
        binop(BinOp::BitXor, lo, hi, span)
    } else if is_int_primitive_type(ty) {
        method_call(val, "to_u64", Vec::new(), span)
    } else if matches!(simple_type_name(ty), Some("Bool")) {
        expr(
            ExprKind::If {
                cond: Box::new(crate::IfCond::Expr(val)),
                then_branch: vec![stmt(StmtKind::Expr(int_lit("1_u64", span)), span)],
                elsifs: Vec::new(),
                else_branch: Some(vec![stmt(StmtKind::Expr(int_lit("0_u64", span)), span)]),
            },
            span,
        )
    } else {
        method_call(val, "hash64", Vec::new(), span)
    }
}

fn mix_hash_stmt(h_name: &str, part: Expr, span: Span) -> Stmt {
    let xored = binop(BinOp::BitXor, ident(h_name, span), part, span);
    let mixed = binop(BinOp::Mul, xored, int_lit("0x100000001b3_u64", span), span);
    assign_ident(h_name, mixed, span)
}

fn debug_parts_for_val(parts: &mut Vec<StringPart>, val: Expr, ty: &TypeExpr, span: Span) {
    if is_direct_interp_primitive(ty) {
        parts.push(StringPart::Expr(val));
    } else if is_string_type(ty) {
        parts.push(StringPart::Literal("\"".to_string()));
        parts.push(StringPart::Expr(val));
        parts.push(StringPart::Literal("\"".to_string()));
    } else {
        parts.push(StringPart::Expr(method_call(
            val,
            "inspect",
            Vec::new(),
            span,
        )));
    }
}

fn default_expr_for_type(ty: &TypeExpr, span: Span) -> Expr {
    match &ty.kind {
        TypeKind::Optional(_) => ident("None", span),
        TypeKind::Named { path, args } => {
            let last = path.last().map(|s| s.as_str()).unwrap_or("");
            match last {
                "Int64" => int_lit("0", span),
                "Int32" => int_lit("0_i32", span),
                "Int16" => int_lit("0_i16", span),
                "Int8" => int_lit("0_i8", span),
                "Int128" => int_lit("0_i128", span),
                "UInt64" => int_lit("0_u64", span),
                "UInt32" => int_lit("0_u32", span),
                "UInt16" => int_lit("0_u16", span),
                "UInt8" => int_lit("0_u8", span),
                "UInt128" => int_lit("0_u128", span),
                "Float64" => expr(ExprKind::FloatLit("0.0".to_string()), span),
                "Float32" => expr(ExprKind::FloatLit("0.0_f32".to_string()), span),
                "Bool" => bool_lit(false, span),
                "Char" => expr(ExprKind::CharLit('\0'), span),
                "String" => method_call(str_lit("", span), "to_string", Vec::new(), span),
                "StrView" | "Str" => str_lit("", span),
                "Option" => ident("None", span),
                "Array" => expr(ExprKind::ArrayLit(Vec::new()), span),
                _ => {
                    let base = if path.len() == 1 {
                        ident(&path[0], span)
                    } else {
                        let mut acc = ident(&path[0], span);
                        for seg in &path[1..] {
                            acc = expr(
                                ExprKind::Path {
                                    base: Box::new(acc),
                                    member: seg.clone(),
                                },
                                span,
                            );
                        }
                        acc
                    };
                    let _ = args;
                    method_call(base, "default", Vec::new(), span)
                }
            }
        }
        _ => method_call(ident("Self", span), "default", Vec::new(), span),
    }
}

fn clone_expr_for_val(val: Expr, ty: &TypeExpr, span: Span) -> Expr {
    if is_copy_primitive_type(ty) {
        val
    } else {
        method_call(val, "clone", Vec::new(), span)
    }
}

// ============================================================
// Struct Derives
// ============================================================

fn derive_for_struct(st: &StructDecl, trait_name: &str, span: Span) -> Option<Item> {
    let generics = bounded_generics(&st.generics, trait_name, span);
    let target = target_ty_expr(&st.name, &st.generics, span);

    let method = match trait_name {
        "Equatable" => {
            let body_expr = if st.fields.is_empty() {
                bool_lit(true, span)
            } else {
                let mut iter = st.fields.iter();
                let first = iter.next().unwrap();
                let mut acc = binop(
                    BinOp::Eq,
                    field_ref(&first.name, span),
                    field_access(ident("other", span), &first.name, span),
                    span,
                );
                for f in iter {
                    let cmp = binop(
                        BinOp::Eq,
                        field_ref(&f.name, span),
                        field_access(ident("other", span), &f.name, span),
                        span,
                    );
                    acc = binop(BinOp::And, acc, cmp, span);
                }
                acc
            };
            pub_method(
                "equals?",
                vec![other_self_param(span)],
                named_ty("Bool", span),
                vec![stmt(StmtKind::Expr(body_expr), span)],
                span,
            )
        }
        "Comparable" => {
            let mut stmts = Vec::new();
            for f in &st.fields {
                let lhs = field_ref(&f.name, span);
                let rhs = field_access(ident("other", span), &f.name, span);
                if is_scalar_or_string_type(&f.ty) {
                    stmts.push(return_if(
                        expr(
                            ExprKind::Unary {
                                op: crate::UnaryOp::Neg,
                                expr: Box::new(int_lit("1", span)),
                            },
                            span,
                        ),
                        binop(BinOp::Lt, lhs.clone(), rhs.clone(), span),
                        span,
                    ));
                    stmts.push(return_if(
                        int_lit("1", span),
                        binop(BinOp::Gt, lhs, rhs, span),
                        span,
                    ));
                } else {
                    // Single `.compare(other)` call for nested Comparable structs/enums (avoids 2x work & O(2^d) blowup)
                    stmts.push(assign_ident(
                        "__c",
                        method_call(lhs, "compare", vec![rhs], span),
                        span,
                    ));
                    stmts.push(return_if(
                        ident("__c", span),
                        binop(BinOp::Ne, ident("__c", span), int_lit("0", span), span),
                        span,
                    ));
                }
            }
            stmts.push(stmt(StmtKind::Expr(int_lit("0", span)), span));
            pub_method(
                "compare",
                vec![other_self_param(span)],
                named_ty("Int64", span),
                stmts,
                span,
            )
        }
        "Hashable" => {
            let mut stmts = vec![assign_ident(
                "__h",
                int_lit("0xcbf29ce484222325_u64", span),
                span,
            )];
            for f in &st.fields {
                let fh = hash_expr_for_val(field_ref(&f.name, span), &f.ty, span);
                stmts.push(mix_hash_stmt("__h", fh, span));
            }
            stmts.push(stmt(StmtKind::Expr(ident("__h", span)), span));
            pub_method("hash64", Vec::new(), named_ty("UInt64", span), stmts, span)
        }
        "Debug" => {
            let body_expr = if st.fields.is_empty() {
                method_call(
                    str_lit(&format!("{}()", st.name), span),
                    "to_string",
                    Vec::new(),
                    span,
                )
            } else {
                let mut parts = vec![StringPart::Literal(format!("{}(", st.name))];
                for (idx, f) in st.fields.iter().enumerate() {
                    if idx > 0 {
                        parts.push(StringPart::Literal(", ".to_string()));
                    }
                    parts.push(StringPart::Literal(format!("{}: ", f.name)));
                    debug_parts_for_val(&mut parts, field_ref(&f.name, span), &f.ty, span);
                }
                parts.push(StringPart::Literal(")".to_string()));
                expr(ExprKind::InterpolatedString(parts), span)
            };
            pub_method(
                "inspect",
                Vec::new(),
                named_ty("String", span),
                vec![stmt(StmtKind::Expr(body_expr), span)],
                span,
            )
        }
        "Default" => {
            let args = st
                .fields
                .iter()
                .map(|f| Arg {
                    name: Some(f.name.clone()),
                    value: default_expr_for_type(&f.ty, span),
                    span,
                })
                .collect();
            let ctor = expr(
                ExprKind::Call {
                    callee: Box::new(ident(&st.name, span)),
                    type_args: Vec::new(),
                    args,
                    block: None,
                },
                span,
            );
            pub_method(
                "default",
                Vec::new(),
                named_ty("Self", span),
                vec![stmt(StmtKind::Expr(ctor), span)],
                span,
            )
        }
        "Clone" => {
            let args = st
                .fields
                .iter()
                .map(|f| Arg {
                    name: Some(f.name.clone()),
                    value: clone_expr_for_val(field_ref(&f.name, span), &f.ty, span),
                    span,
                })
                .collect();
            let ctor = expr(
                ExprKind::Call {
                    callee: Box::new(ident(&st.name, span)),
                    type_args: Vec::new(),
                    args,
                    block: None,
                },
                span,
            );
            pub_method(
                "clone",
                Vec::new(),
                named_ty("Self", span),
                vec![stmt(StmtKind::Expr(ctor), span)],
                span,
            )
        }
        "Serialize" => {
            return Some(derive_serialize_for_struct(st, generics, target, span));
        }
        "Deserialize" => {
            return Some(derive_deserialize_for_struct(st, generics, target, span));
        }
        _ => return None,
    };

    Some(make_impl_item(generics, trait_name, target, method, span))
}

fn derive_serialize_for_struct(
    st: &StructDecl,
    generics: Vec<GenericParam>,
    target: TypeExpr,
    span: Span,
) -> Item {
    let mut to_val_stmts: Vec<Stmt> = Vec::new();
    // obj = arena.add_object!
    to_val_stmts.push(assign_ident(
        "obj",
        method_call(ident("arena", span), "add_object!", Vec::new(), span),
        span,
    ));
    for f in &st.fields {
        let key_lit = str_lit(&f.name, span);
        let fref = field_ref(&f.name, span);
        let stmt_expr = match simple_type_name(&f.ty) {
            Some("String" | "StrView") => method_call(
                ident("arena", span),
                "obj_set_str!",
                vec![ident("obj", span), key_lit, fref],
                span,
            ),
            Some("Bool") => method_call(
                ident("arena", span),
                "obj_set_bool!",
                vec![ident("obj", span), key_lit, fref],
                span,
            ),
            Some("Int64" | "Int") => method_call(
                ident("arena", span),
                "obj_set_int!",
                vec![ident("obj", span), key_lit, fref],
                span,
            ),
            Some("Int8" | "Int16" | "Int32" | "UInt8" | "UInt16" | "UInt32" | "UInt64" | "Size" | "USize") => {
                let as_i64 = method_call(fref, "to_i64", Vec::new(), span);
                method_call(
                    ident("arena", span),
                    "obj_set_int!",
                    vec![ident("obj", span), key_lit, as_i64],
                    span,
                )
            }
            Some("Float64") => method_call(
                ident("arena", span),
                "obj_set_float!",
                vec![ident("obj", span), key_lit, fref],
                span,
            ),
            Some("Float32") => {
                let as_f64 = method_call(fref, "to_f64", Vec::new(), span);
                method_call(
                    ident("arena", span),
                    "obj_set_float!",
                    vec![ident("obj", span), key_lit, as_f64],
                    span,
                )
            }
            _ => {
                let child_id = method_call(
                    fref,
                    "to_value",
                    vec![expr(
                        ExprKind::Unary {
                            op: crate::UnaryOp::Mut,
                            expr: Box::new(ident("arena", span)),
                        },
                        span,
                    )],
                    span,
                );
                method_call(
                    ident("arena", span),
                    "object_set!",
                    vec![ident("obj", span), key_lit, child_id],
                    span,
                )
            }
        };
        to_val_stmts.push(stmt(StmtKind::Expr(stmt_expr), span));
    }
    to_val_stmts.push(stmt(StmtKind::Expr(ident("obj", span)), span));

    let to_value_fn = pub_method(
        "to_value",
        vec![Param::Regular {
            mode: ParamMode::Mut,
            ffi_ownership: None,
            name: "arena".to_string(),
            ty: named_ty("ValueArena", span),
            default: None,
            span,
        }],
        named_ty("Int64", span),
        to_val_stmts,
        span,
    );

    // pub def to_json -> String
    let to_json_stmts = vec![
        assign_ident(
            "arena",
            method_call(ident("ValueArena", span), "new", Vec::new(), span),
            span,
        ),
        assign_ident(
            "root",
            expr(
                ExprKind::Call {
                    callee: Box::new(ident("to_value", span)),
                    type_args: Vec::new(),
                    args: vec![Arg {
                        name: None,
                        value: expr(
                            ExprKind::Unary {
                                op: crate::UnaryOp::Mut,
                                expr: Box::new(ident("arena", span)),
                            },
                            span,
                        ),
                        span,
                    }],
                    block: None,
                },
                span,
            ),
            span,
        ),
        stmt(
            StmtKind::Expr(method_call(
                ident("arena", span),
                "set_root!",
                vec![ident("root", span)],
                span,
            )),
            span,
        ),
        stmt(
            StmtKind::Expr(method_call(
                ident("json", span),
                "stringify",
                vec![ident("arena", span)],
                span,
            )),
            span,
        ),
    ];
    let to_json_fn = pub_method(
        "to_json",
        Vec::new(),
        named_ty("String", span),
        to_json_stmts,
        span,
    );

    Item {
        attrs: Vec::new(),
        kind: ItemKind::Impl(ImplDecl {
            generics,
            trait_ty: None,
            target_ty: target,
            via: None,
            delegates: Vec::new(),
            methods: vec![to_value_fn, to_json_fn],
        }),
        span,
    }
}

fn derive_deserialize_for_struct(
    st: &StructDecl,
    generics: Vec<GenericParam>,
    target: TypeExpr,
    span: Span,
) -> Item {
    let mut from_val_stmts: Vec<Stmt> = Vec::new();
    let mut ctor_args: Vec<Arg> = Vec::new();

    for f in &st.fields {
        let local_name = format!("__f_{}", f.name);
        let key_lit = str_lit(&f.name, span);
        let err_expr = expr(
            ExprKind::Call {
                callee: Box::new(ident("Err", span)),
                type_args: Vec::new(),
                args: vec![Arg {
                    name: None,
                    value: str_lit(&format!("missing or invalid field `{}`", f.name), span),
                    span,
                }],
                block: None,
            },
            span,
        );
        let ret_err = Stmt {
            attrs: Vec::new(),
            kind: StmtKind::Return {
                value: Some(err_expr),
                guard: None,
            },
            span,
        };
        let unwrap_opt = |opt_call: Expr| -> Expr {
            expr(
                ExprKind::Match {
                    scrutinee: Box::new(opt_call),
                    arms: vec![
                        MatchArm {
                            attrs: Vec::new(),
                            pattern: Pattern::Variant {
                                path: vec!["Some".to_string()],
                                args: vec![Pattern::Ident("__v".to_string())],
                            },
                            body: vec![stmt(StmtKind::Expr(ident("__v", span)), span)],
                            span,
                        },
                        MatchArm {
                            attrs: Vec::new(),
                            pattern: Pattern::Wildcard,
                            body: vec![ret_err.clone()],
                            span,
                        },
                    ],
                },
                span,
            )
        };

        let val_expr = match simple_type_name(&f.ty) {
            Some("String") => unwrap_opt(method_call(
                ident("arena", span),
                "obj_get_str",
                vec![ident("id", span), key_lit],
                span,
            )),
            Some("Bool") => unwrap_opt(method_call(
                ident("arena", span),
                "obj_get_bool",
                vec![ident("id", span), key_lit],
                span,
            )),
            Some("Int64" | "Int") => unwrap_opt(method_call(
                ident("arena", span),
                "obj_get_int",
                vec![ident("id", span), key_lit],
                span,
            )),
            Some(
                int_name @ ("Int8" | "Int16" | "Int32" | "UInt8" | "UInt16" | "UInt32" | "UInt64"
                | "Size" | "USize"),
            ) => {
                let raw_i64 = unwrap_opt(method_call(
                    ident("arena", span),
                    "obj_get_int",
                    vec![ident("id", span), key_lit],
                    span,
                ));
                let cast_m = match int_name {
                    "Int8" => "to_i8",
                    "Int16" => "to_i16",
                    "Int32" => "to_i32",
                    "UInt8" => "to_u8",
                    "UInt16" => "to_u16",
                    "UInt32" => "to_u32",
                    _ => "to_u64",
                };
                method_call(raw_i64, cast_m, Vec::new(), span)
            }
            Some("Float64") => unwrap_opt(method_call(
                ident("arena", span),
                "obj_get_float",
                vec![ident("id", span), key_lit],
                span,
            )),
            Some("Float32") => {
                let raw_f64 = unwrap_opt(method_call(
                    ident("arena", span),
                    "obj_get_float",
                    vec![ident("id", span), key_lit],
                    span,
                ));
                method_call(raw_f64, "to_f32", Vec::new(), span)
            }
            Some(nested_ty) => {
                let cid = unwrap_opt(method_call(
                    ident("arena", span),
                    "object_get",
                    vec![ident("id", span), key_lit],
                    span,
                ));
                expr(
                    ExprKind::Unary {
                        op: crate::UnaryOp::Try,
                        expr: Box::new(method_call(
                            ident(nested_ty, span),
                            "from_value",
                            vec![ident("arena", span), cid],
                            span,
                        )),
                    },
                    span,
                )
            }
            None => unwrap_opt(method_call(
                ident("arena", span),
                "obj_get_str",
                vec![ident("id", span), key_lit],
                span,
            )),
        };

        from_val_stmts.push(assign_ident(&local_name, val_expr, span));
        ctor_args.push(Arg {
            name: Some(f.name.clone()),
            value: ident(&local_name, span),
            span,
        });
    }

    let ctor = expr(
        ExprKind::Call {
            callee: Box::new(expr(
                ExprKind::FieldAccess {
                    base: Box::new(ident(&st.name, span)),
                    field: "new".to_string(),
                    safe_nav: false,
                },
                span,
            )),
            type_args: Vec::new(),
            args: ctor_args,
            block: None,
        },
        span,
    );
    let ok_ret = expr(
        ExprKind::Call {
            callee: Box::new(ident("Ok", span)),
            type_args: Vec::new(),
            args: vec![Arg {
                name: None,
                value: ctor,
                span,
            }],
            block: None,
        },
        span,
    );
    from_val_stmts.push(stmt(StmtKind::Expr(ok_ret), span));

    let res_ty = TypeExpr {
        kind: TypeKind::Named {
            path: vec!["Result".to_string()],
            args: vec![
                TypeArg::Type(named_ty(&st.name, span)),
                TypeArg::Type(named_ty("String", span)),
            ],
        },
        span,
    };

    let from_value_fn = pub_method(
        "from_value",
        vec![
            Param::Regular {
                mode: ParamMode::Borrow,
                ffi_ownership: None,
                name: "arena".to_string(),
                ty: named_ty("ValueArena", span),
                default: None,
                span,
            },
            Param::Regular {
                mode: ParamMode::Borrow,
                ffi_ownership: None,
                name: "id".to_string(),
                ty: named_ty("Int64", span),
                default: None,
                span,
            },
        ],
        res_ty.clone(),
        from_val_stmts,
        span,
    );

    // pub def from_json(raw: StrView) -> Result[S, String]
    let from_json_match = expr(
        ExprKind::Match {
            scrutinee: Box::new(method_call(
                ident("json", span),
                "parse",
                vec![ident("raw", span)],
                span,
            )),
            arms: vec![
                MatchArm {
                    attrs: Vec::new(),
                    pattern: Pattern::Variant {
                        path: vec!["Ok".to_string()],
                        args: vec![Pattern::Ident("__arena".to_string())],
                    },
                    body: vec![stmt(
                        StmtKind::Expr(method_call(
                            ident(&st.name, span),
                            "from_value",
                            vec![
                                ident("__arena", span),
                                expr(
                                    ExprKind::FieldAccess {
                                        base: Box::new(ident("__arena", span)),
                                        field: "root".to_string(),
                                        safe_nav: false,
                                    },
                                    span,
                                ),
                            ],
                            span,
                        )),
                        span,
                    )],
                    span,
                },
                MatchArm {
                    attrs: Vec::new(),
                    pattern: Pattern::Variant {
                        path: vec!["Err".to_string()],
                        args: vec![Pattern::Ident("__e".to_string())],
                    },
                    body: vec![stmt(
                        StmtKind::Expr(expr(
                            ExprKind::Call {
                                callee: Box::new(ident("Err", span)),
                                type_args: Vec::new(),
                                args: vec![Arg {
                                    name: None,
                                    value: expr(
                                        ExprKind::FieldAccess {
                                            base: Box::new(ident("__e", span)),
                                            field: "message".to_string(),
                                            safe_nav: false,
                                        },
                                        span,
                                    ),
                                    span,
                                }],
                                block: None,
                            },
                            span,
                        )),
                        span,
                    )],
                    span,
                },
            ],
        },
        span,
    );

    let from_json_fn = pub_method(
        "from_json",
        vec![Param::Regular {
            mode: ParamMode::Borrow,
            ffi_ownership: None,
            name: "raw".to_string(),
            ty: named_ty("StrView", span),
            default: None,
            span,
        }],
        res_ty,
        vec![stmt(StmtKind::Expr(from_json_match), span)],
        span,
    );

    Item {
        attrs: Vec::new(),
        kind: ItemKind::Impl(ImplDecl {
            generics,
            trait_ty: None,
            target_ty: target,
            via: None,
            delegates: Vec::new(),
            methods: vec![from_value_fn, from_json_fn],
        }),
        span,
    }
}

// ============================================================
// Enum Derives
// ============================================================

fn variant_pattern(enum_name: &str, v: &EnumVariant, prefix: &str) -> Pattern {
    Pattern::Variant {
        path: vec![enum_name.to_string(), v.name.clone()],
        args: (0..v.fields.len())
            .map(|i| Pattern::Ident(format!("{prefix}{i}")))
            .collect(),
    }
}

fn variant_wildcard_pattern(enum_name: &str, v: &EnumVariant) -> Pattern {
    Pattern::Variant {
        path: vec![enum_name.to_string(), v.name.clone()],
        args: (0..v.fields.len()).map(|_| Pattern::Wildcard).collect(),
    }
}

fn variant_ctor_expr(enum_name: &str, v: &EnumVariant, args: Vec<Expr>, span: Span) -> Expr {
    let path = expr(
        ExprKind::Path {
            base: Box::new(ident(enum_name, span)),
            member: v.name.clone(),
        },
        span,
    );
    if args.is_empty() {
        path
    } else {
        expr(
            ExprKind::Call {
                callee: Box::new(path),
                type_args: Vec::new(),
                args: args
                    .into_iter()
                    .map(|value| Arg {
                        name: None,
                        value,
                        span,
                    })
                    .collect(),
                block: None,
            },
            span,
        )
    }
}

#[allow(clippy::result_large_err)]
fn derive_for_enum(en: &EnumDecl, trait_name: &str, span: Span) -> Result<Item, Diagnostic> {
    let generics = bounded_generics(&en.generics, trait_name, span);
    let target = target_ty_expr(&en.name, &en.generics, span);

    let method = match trait_name {
        "Equatable" => {
            let arms: Vec<MatchArm> = en
                .variants
                .iter()
                .map(|v| {
                    let inner_body = if v.fields.is_empty() {
                        bool_lit(true, span)
                    } else {
                        let mut acc = binop(
                            BinOp::Eq,
                            ident("__a0", span),
                            ident("__b0", span),
                            span,
                        );
                        for i in 1..v.fields.len() {
                            let c = binop(
                                BinOp::Eq,
                                ident(&format!("__a{i}"), span),
                                ident(&format!("__b{i}"), span),
                                span,
                            );
                            acc = binop(BinOp::And, acc, c, span);
                        }
                        acc
                    };
                    let inner_match = expr(
                        ExprKind::Match {
                            scrutinee: Box::new(ident("other", span)),
                            arms: vec![
                                MatchArm {
                                    attrs: Vec::new(),
                                    pattern: variant_pattern(&en.name, v, "__b"),
                                    body: vec![stmt(StmtKind::Expr(inner_body), span)],
                                    span,
                                },
                                MatchArm {
                                    attrs: Vec::new(),
                                    pattern: Pattern::Wildcard,
                                    body: vec![stmt(StmtKind::Expr(bool_lit(false, span)), span)],
                                    span,
                                },
                            ],
                        },
                        span,
                    );
                    MatchArm {
                        attrs: Vec::new(),
                        pattern: variant_pattern(&en.name, v, "__a"),
                        body: vec![stmt(StmtKind::Expr(inner_match), span)],
                        span,
                    }
                })
                .collect();
            let outer_match = expr(
                ExprKind::Match {
                    scrutinee: Box::new(ident("self", span)),
                    arms,
                },
                span,
            );
            pub_method(
                "equals?",
                vec![other_self_param(span)],
                named_ty("Bool", span),
                vec![stmt(StmtKind::Expr(outer_match), span)],
                span,
            )
        }
        "Comparable" => {
            let tag_match = |scrut: &str| {
                let arms = en
                    .variants
                    .iter()
                    .enumerate()
                    .map(|(i, v)| MatchArm {
                        attrs: Vec::new(),
                        pattern: variant_wildcard_pattern(&en.name, v),
                        body: vec![stmt(StmtKind::Expr(int_lit(&i.to_string(), span)), span)],
                        span,
                    })
                    .collect();
                expr(
                    ExprKind::Match {
                        scrutinee: Box::new(ident(scrut, span)),
                        arms,
                    },
                    span,
                )
            };
            let mut stmts = vec![
                assign_ident("__st", tag_match("self"), span),
                assign_ident("__ot", tag_match("other"), span),
                return_if(
                    expr(
                        ExprKind::Unary {
                            op: crate::UnaryOp::Neg,
                            expr: Box::new(int_lit("1", span)),
                        },
                        span,
                    ),
                    binop(BinOp::Lt, ident("__st", span), ident("__ot", span), span),
                    span,
                ),
                return_if(
                    int_lit("1", span),
                    binop(BinOp::Gt, ident("__st", span), ident("__ot", span), span),
                    span,
                ),
            ];
            let has_payload = en.variants.iter().any(|v| !v.fields.is_empty());
            if has_payload {
                let arms = en
                    .variants
                    .iter()
                    .map(|v| {
                        if v.fields.is_empty() {
                            MatchArm {
                                attrs: Vec::new(),
                                pattern: variant_wildcard_pattern(&en.name, v),
                                body: vec![stmt(StmtKind::Expr(int_lit("0", span)), span)],
                                span,
                            }
                        } else {
                            let mut inner_stmts = Vec::new();
                            for (i, fty) in v.fields.iter().enumerate() {
                                let a = ident(&format!("__a{i}"), span);
                                let b = ident(&format!("__b{i}"), span);
                                if is_scalar_or_string_type(fty) {
                                    inner_stmts.push(return_if(
                                        expr(
                                            ExprKind::Unary {
                                                op: crate::UnaryOp::Neg,
                                                expr: Box::new(int_lit("1", span)),
                                            },
                                            span,
                                        ),
                                        binop(BinOp::Lt, a.clone(), b.clone(), span),
                                        span,
                                    ));
                                    inner_stmts.push(return_if(
                                        int_lit("1", span),
                                        binop(BinOp::Gt, a, b, span),
                                        span,
                                    ));
                                } else {
                                    inner_stmts.push(assign_ident(
                                        "__c",
                                        method_call(a, "compare", vec![b], span),
                                        span,
                                    ));
                                    inner_stmts.push(return_if(
                                        ident("__c", span),
                                        binop(
                                            BinOp::Ne,
                                            ident("__c", span),
                                            int_lit("0", span),
                                            span,
                                        ),
                                        span,
                                    ));
                                }
                            }
                            inner_stmts.push(stmt(StmtKind::Expr(int_lit("0", span)), span));
                            let inner_match = expr(
                                ExprKind::Match {
                                    scrutinee: Box::new(ident("other", span)),
                                    arms: vec![
                                        MatchArm {
                                            attrs: Vec::new(),
                                            pattern: variant_pattern(&en.name, v, "__b"),
                                            body: inner_stmts,
                                            span,
                                        },
                                        MatchArm {
                                            attrs: Vec::new(),
                                            pattern: Pattern::Wildcard,
                                            body: vec![stmt(
                                                StmtKind::Expr(int_lit("0", span)),
                                                span,
                                            )],
                                            span,
                                        },
                                    ],
                                },
                                span,
                            );
                            MatchArm {
                                attrs: Vec::new(),
                                pattern: variant_pattern(&en.name, v, "__a"),
                                body: vec![stmt(StmtKind::Expr(inner_match), span)],
                                span,
                            }
                        }
                    })
                    .collect();
                stmts.push(stmt(
                    StmtKind::Expr(expr(
                        ExprKind::Match {
                            scrutinee: Box::new(ident("self", span)),
                            arms,
                        },
                        span,
                    )),
                    span,
                ));
            } else {
                stmts.push(stmt(StmtKind::Expr(int_lit("0", span)), span));
            }
            pub_method(
                "compare",
                vec![other_self_param(span)],
                named_ty("Int64", span),
                stmts,
                span,
            )
        }
        "Hashable" => {
            let arms = en
                .variants
                .iter()
                .enumerate()
                .map(|(idx, v)| {
                    let mut arm_stmts = vec![
                        assign_ident("__h", int_lit("0xcbf29ce484222325_u64", span), span),
                        mix_hash_stmt("__h", int_lit(&format!("{idx}_u64"), span), span),
                    ];
                    for (fi, fty) in v.fields.iter().enumerate() {
                        let fh = hash_expr_for_val(ident(&format!("__p{fi}"), span), fty, span);
                        arm_stmts.push(mix_hash_stmt("__h", fh, span));
                    }
                    arm_stmts.push(stmt(StmtKind::Expr(ident("__h", span)), span));
                    MatchArm {
                        attrs: Vec::new(),
                        pattern: variant_pattern(&en.name, v, "__p"),
                        body: arm_stmts,
                        span,
                    }
                })
                .collect();
            let m = expr(
                ExprKind::Match {
                    scrutinee: Box::new(ident("self", span)),
                    arms,
                },
                span,
            );
            pub_method(
                "hash64",
                Vec::new(),
                named_ty("UInt64", span),
                vec![stmt(StmtKind::Expr(m), span)],
                span,
            )
        }
        "Debug" => {
            let arms = en
                .variants
                .iter()
                .map(|v| {
                    let body_expr = if v.fields.is_empty() {
                        method_call(
                            str_lit(&format!("{}::{}", en.name, v.name), span),
                            "to_string",
                            Vec::new(),
                            span,
                        )
                    } else {
                        let mut parts =
                            vec![StringPart::Literal(format!("{}::{}(", en.name, v.name))];
                        for (fi, fty) in v.fields.iter().enumerate() {
                            if fi > 0 {
                                parts.push(StringPart::Literal(", ".to_string()));
                            }
                            debug_parts_for_val(
                                &mut parts,
                                ident(&format!("__p{fi}"), span),
                                fty,
                                span,
                            );
                        }
                        parts.push(StringPart::Literal(")".to_string()));
                        expr(ExprKind::InterpolatedString(parts), span)
                    };
                    MatchArm {
                        attrs: Vec::new(),
                        pattern: variant_pattern(&en.name, v, "__p"),
                        body: vec![stmt(StmtKind::Expr(body_expr), span)],
                        span,
                    }
                })
                .collect();
            let m = expr(
                ExprKind::Match {
                    scrutinee: Box::new(ident("self", span)),
                    arms,
                },
                span,
            );
            pub_method(
                "inspect",
                Vec::new(),
                named_ty("String", span),
                vec![stmt(StmtKind::Expr(m), span)],
                span,
            )
        }
        "Default" => {
            let default_variants: Vec<&EnumVariant> = en
                .variants
                .iter()
                .filter(|v| v.attrs.iter().any(|a| a.name == "default"))
                .collect();
            if default_variants.len() != 1 {
                let label = if default_variants.is_empty() {
                    "no variant is marked with `#[default]`"
                } else {
                    "multiple variants are marked with `#[default]`"
                };
                return Err(Diagnostic::new(
                    format!(
                        "cannot derive `Default` for enum `{}`: mark exactly one unit variant with `#[default]` (found {})",
                        en.name,
                        default_variants.len()
                    ),
                    span,
                )
                .with_code("D0005")
                .with_label(label)
                .with_help(format!(
                    "add `#[default]` above exactly one unit variant (a variant with no fields), or write `impl Default for {}` manually",
                    en.name
                )));
            }
            let dv = default_variants[0];
            if !dv.fields.is_empty() {
                return Err(Diagnostic::new(
                    format!(
                        "cannot derive `Default` for enum `{}`: `#[default]` variant `{}` must be a unit variant",
                        en.name, dv.name
                    ),
                    dv.span,
                )
                .with_code("D0006")
                .with_label(format!("variant `{}` has fields and cannot be the `#[default]` variant", dv.name))
                .with_help(format!(
                    "move `#[default]` to a variant with no fields, or write `impl Default for {}` manually",
                    en.name
                )));
            }
            let ctor = variant_ctor_expr(&en.name, dv, Vec::new(), span);
            pub_method(
                "default",
                Vec::new(),
                named_ty("Self", span),
                vec![stmt(StmtKind::Expr(ctor), span)],
                span,
            )
        }
        "Clone" => {
            let arms = en
                .variants
                .iter()
                .map(|v| {
                    let args = v
                        .fields
                        .iter()
                        .enumerate()
                        .map(|(fi, fty)| {
                            clone_expr_for_val(ident(&format!("__p{fi}"), span), fty, span)
                        })
                        .collect();
                    let ctor = variant_ctor_expr(&en.name, v, args, span);
                    MatchArm {
                        attrs: Vec::new(),
                        pattern: variant_pattern(&en.name, v, "__p"),
                        body: vec![stmt(StmtKind::Expr(ctor), span)],
                        span,
                    }
                })
                .collect();
            let m = expr(
                ExprKind::Match {
                    scrutinee: Box::new(ident("self", span)),
                    arms,
                },
                span,
            );
            pub_method(
                "clone",
                Vec::new(),
                named_ty("Self", span),
                vec![stmt(StmtKind::Expr(m), span)],
                span,
            )
        }
        "Serialize" | "Deserialize" => {
            return Err(Diagnostic::new(
                format!(
                    "`#[derive({trait_name})]` is currently supported only on `struct` declarations, not `enum {}`",
                    en.name
                ),
                span,
            )
            .with_code("D0006")
            .with_label(format!("`{trait_name}` cannot be derived for enums yet"))
            .with_help(format!(
                "implement `to_value` / `from_value` manually for `enum {}`",
                en.name
            )));
        }
        _ => {
            return Err(unknown_derive_diag(trait_name, span));
        }
    };

    Ok(make_impl_item(generics, trait_name, target, method, span))
}

fn subst_self_in_expr(e: &Expr, var_name: &str) -> Expr {
    let kind = match &e.kind {
        ExprKind::Ident(n) if n == "self" => ExprKind::Ident(var_name.to_string()),
        ExprKind::Unary { op, expr: inner } => ExprKind::Unary {
            op: *op,
            expr: Box::new(subst_self_in_expr(inner, var_name)),
        },
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op: *op,
            left: Box::new(subst_self_in_expr(left, var_name)),
            right: Box::new(subst_self_in_expr(right, var_name)),
        },
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav,
        } => ExprKind::FieldAccess {
            base: Box::new(subst_self_in_expr(base, var_name)),
            field: field.clone(),
            safe_nav: *safe_nav,
        },
        ExprKind::Call {
            callee,
            type_args,
            args,
            block,
        } => ExprKind::Call {
            callee: Box::new(subst_self_in_expr(callee, var_name)),
            type_args: type_args.clone(),
            args: args
                .iter()
                .map(|a| Arg {
                    name: a.name.clone(),
                    value: subst_self_in_expr(&a.value, var_name),
                    span: a.span,
                })
                .collect(),
            block: block.clone(),
        },
        ExprKind::Index { base, index } => ExprKind::Index {
            base: Box::new(subst_self_in_expr(base, var_name)),
            index: Box::new(subst_self_in_expr(index, var_name)),
        },
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => ExprKind::Range {
            start: start.as_ref().map(|s| Box::new(subst_self_in_expr(s, var_name))),
            end: end.as_ref().map(|s| Box::new(subst_self_in_expr(s, var_name))),
            inclusive: *inclusive,
        },
        ExprKind::Tuple(elems) => ExprKind::Tuple(
            elems
                .iter()
                .map(|el| subst_self_in_expr(el, var_name))
                .collect(),
        ),
        ExprKind::ArrayLit(elems) => ExprKind::ArrayLit(
            elems
                .iter()
                .map(|el| subst_self_in_expr(el, var_name))
                .collect(),
        ),
        other => other.clone(),
    };
    Expr { kind, span: e.span }
}

fn synthesize_refinement_try_new(ta: &TypeAliasDecl, pred: &Expr, span: Span) -> Item {
    let target_ty = target_ty_expr(&ta.name, &ta.generics, span);
    let cond_expr = subst_self_in_expr(pred, "val");

    let ok_expr = expr(
        ExprKind::Call {
            callee: Box::new(ident("Ok", span)),
            type_args: Vec::new(),
            args: vec![Arg {
                name: None,
                value: ident("val", span),
                span,
            }],
            block: None,
        },
        span,
    );
    let err_expr = expr(
        ExprKind::Call {
            callee: Box::new(ident("Err", span)),
            type_args: Vec::new(),
            args: vec![Arg {
                name: None,
                value: str_lit(&format!("{} constraint failed", ta.name), span),
                span,
            }],
            block: None,
        },
        span,
    );

    let if_expr = expr(
        ExprKind::If {
            cond: Box::new(crate::IfCond::Expr(cond_expr)),
            then_branch: vec![stmt(StmtKind::Expr(ok_expr), span)],
            elsifs: Vec::new(),
            else_branch: Some(vec![stmt(StmtKind::Expr(err_expr), span)]),
        },
        span,
    );

    let ret_ty = TypeExpr {
        kind: TypeKind::Named {
            path: vec!["Result".to_string()],
            args: vec![
                TypeArg::Type(target_ty.clone()),
                TypeArg::Type(named_ty("String", span)),
            ],
        },
        span,
    };

    let try_new_fn = pub_method(
        "try_new",
        vec![Param::Regular {
            mode: ParamMode::Borrow,
            ffi_ownership: None,
            name: "val".to_string(),
            ty: ta.target.clone(),
            default: None,
            span,
        }],
        ret_ty,
        vec![stmt(StmtKind::Expr(if_expr), span)],
        span,
    );

    Item {
        attrs: Vec::new(),
        kind: ItemKind::Impl(ImplDecl {
            generics: ta.generics.clone(),
            trait_ty: None,
            target_ty,
            via: None,
            delegates: Vec::new(),
            methods: vec![try_new_fn],
        }),
        span,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Attribute, FieldDecl};

    fn sample_struct(derive_args: Vec<&str>) -> Program {
        let sp = Span::new(0, 10);
        Program {
            module: Some("Test".to_string()),
            directives: Vec::new(),
            items: vec![Item {
                attrs: vec![Attribute {
                    name: "derive".to_string(),
                    args: derive_args.into_iter().map(String::from).collect(),
                    cfg: None,
                    span: sp,
                }],
                kind: ItemKind::Struct(StructDecl {
                    is_pub: true,
                    is_view: false,
                    is_linear: false,
                    name: "Point".to_string(),
                    generics: Vec::new(),
                    fields: vec![
                        FieldDecl {
                            attrs: Vec::new(),
                            name: "x".to_string(),
                            ty: named_ty("Int64", sp),
                            span: sp,
                        },
                        FieldDecl {
                            attrs: Vec::new(),
                            name: "y".to_string(),
                            ty: named_ty("Int64", sp),
                            span: sp,
                        },
                    ],
                    invariants: Vec::new(),
                }),
                span: sp,
            }],
        }
    }

    #[test]
    fn expands_all_six_derives_and_is_idempotent() {
        let mut prog = sample_struct(vec![
            "Equatable",
            "Comparable",
            "Hashable",
            "Debug",
            "Default",
            "Clone",
        ]);
        let errs = expand_derives(&mut prog);
        assert!(errs.is_empty(), "unexpected errors: {errs:?}");
        // 1 struct + 6 impls
        assert_eq!(prog.items.len(), 7);
        assert!(prog.items[0].attrs.is_empty());

        // Second pass must be a no-op
        let errs2 = expand_derives(&mut prog);
        assert!(errs2.is_empty());
        assert_eq!(prog.items.len(), 7);
    }

    #[test]
    fn rejects_unknown_and_duplicate_derives() {
        let mut prog = sample_struct(vec!["Equatable", "Equatable", "BogusTrait"]);
        let errs = expand_derives(&mut prog);
        assert_eq!(errs.len(), 2);
        assert!(errs.iter().any(|e| e.message.contains("duplicate")));
        assert!(errs.iter().any(|e| e.message.contains("BogusTrait")));
    }

    #[test]
    fn expands_empty_struct_generic_struct_nested_module_and_preserves_other_attrs() {
        let sp = Span::new(0, 10);
        let mut prog = Program {
            module: Some("Mod".to_string()),
            directives: Vec::new(),
            items: vec![
                // Empty struct with #[repr(C)] + #[derive(...)]
                Item {
                    attrs: vec![
                        Attribute {
                            name: "repr".to_string(),
                            args: vec!["C".to_string()],
                            cfg: None,
                            span: sp,
                        },
                        Attribute {
                            name: "derive".to_string(),
                            args: vec![
                                "Equatable".to_string(),
                                "Comparable".to_string(),
                                "Hashable".to_string(),
                                "Debug".to_string(),
                                "Default".to_string(),
                                "Clone".to_string(),
                            ],
                            cfg: None,
                            span: sp,
                        },
                    ],
                    kind: ItemKind::Struct(StructDecl {
                        is_pub: true,
                        is_view: false,
                        is_linear: false,
                        name: "Empty".to_string(),
                        generics: Vec::new(),
                        fields: Vec::new(),
                        invariants: Vec::new(),
                    }),
                    span: sp,
                },
                // Generic struct in nested module
                Item {
                    attrs: Vec::new(),
                    kind: ItemKind::Module(crate::ModuleBlock {
                        name: "Inner".to_string(),
                        directives: Vec::new(),
                        items: vec![Item {
                            attrs: vec![Attribute {
                                name: "derive".to_string(),
                                args: vec!["Equatable".to_string(), "Comparable".to_string()],
                                cfg: None,
                                span: sp,
                            }],
                            kind: ItemKind::Struct(StructDecl {
                                is_pub: true,
                                is_view: false,
                                is_linear: false,
                                name: "Pair".to_string(),
                                generics: vec![
                                    GenericParam::Type {
                                        name: "A".to_string(),
                                        bounds: Vec::new(),
                                        span: sp,
                                    },
                                    GenericParam::Type {
                                        name: "B".to_string(),
                                        bounds: Vec::new(),
                                        span: sp,
                                    },
                                ],
                                fields: vec![
                                    FieldDecl {
                                        attrs: Vec::new(),
                                        name: "a".to_string(),
                                        ty: named_ty("A", sp),
                                        span: sp,
                                    },
                                    FieldDecl {
                                        attrs: Vec::new(),
                                        name: "b".to_string(),
                                        ty: named_ty("B", sp),
                                        span: sp,
                                    },
                                ],
                                invariants: Vec::new(),
                            }),
                            span: sp,
                        }],
                    }),
                    span: sp,
                },
            ],
        };

        let errs = expand_derives(&mut prog);
        assert!(errs.is_empty(), "unexpected errors: {errs:?}");
        // Empty + 6 impls + Inner module
        assert_eq!(prog.items.len(), 8);
        // #[repr(C)] preserved, #[derive(...)] stripped
        assert_eq!(prog.items[0].attrs.len(), 1);
        assert_eq!(prog.items[0].attrs[0].name, "repr");

        // Nested module expanded Pair + 2 impls with generic trait bounds
        let ItemKind::Module(ref inner) = prog.items[7].kind else {
            panic!("expected nested module");
        };
        assert_eq!(inner.items.len(), 3);
        let ItemKind::Impl(ref eq_impl) = inner.items[1].kind else {
            panic!("expected Equatable impl");
        };
        assert_eq!(eq_impl.generics.len(), 2);
        for gp in &eq_impl.generics {
            let GenericParam::Type { bounds, .. } = gp else {
                panic!("expected type param");
            };
            assert_eq!(bounds.len(), 1);
        }
    }

    #[test]
    fn rejects_invalid_derive_targets_empty_args_and_bad_enum_defaults() {
        let sp = Span::new(0, 10);
        // 1. Empty derive() and derive on Fn
        let mut prog = Program {
            module: Some("Bad".to_string()),
            directives: Vec::new(),
            items: vec![
                Item {
                    attrs: vec![Attribute {
                        name: "derive".to_string(),
                        args: vec!["Equatable".to_string()],
                        cfg: None,
                        span: sp,
                    }],
                    kind: ItemKind::Fn(pub_method(
                        "not_a_struct",
                        Vec::new(),
                        named_ty("Int64", sp),
                        Vec::new(),
                        sp,
                    )),
                    span: sp,
                },
                Item {
                    attrs: vec![Attribute {
                        name: "derive".to_string(),
                        args: Vec::new(),
                        cfg: None,
                        span: sp,
                    }],
                    kind: ItemKind::Struct(StructDecl {
                        is_pub: false,
                        is_view: false,
                        is_linear: false,
                        name: "EmptyDerive".to_string(),
                        generics: Vec::new(),
                        fields: Vec::new(),
                        invariants: Vec::new(),
                    }),
                    span: sp,
                },
                // Enum with #[default] on a payload variant (invalid)
                Item {
                    attrs: vec![Attribute {
                        name: "derive".to_string(),
                        args: vec!["Default".to_string()],
                        cfg: None,
                        span: sp,
                    }],
                    kind: ItemKind::Enum(EnumDecl {
                        is_pub: false,
                        name: "BadPayDef".to_string(),
                        generics: Vec::new(),
                        variants: vec![EnumVariant {
                            attrs: vec![Attribute {
                                name: "default".to_string(),
                                args: Vec::new(),
                                cfg: None,
                                span: sp,
                            }],
                            name: "WithVal".to_string(),
                            fields: vec![named_ty("Int64", sp)],
                            span: sp,
                        }],
                    }),
                    span: sp,
                },
                // Enum with two #[default] variants (invalid)
                Item {
                    attrs: vec![Attribute {
                        name: "derive".to_string(),
                        args: vec!["Default".to_string()],
                        cfg: None,
                        span: sp,
                    }],
                    kind: ItemKind::Enum(EnumDecl {
                        is_pub: false,
                        name: "TwoDefaults".to_string(),
                        generics: Vec::new(),
                        variants: vec![
                            EnumVariant {
                                attrs: vec![Attribute {
                                    name: "default".to_string(),
                                    args: Vec::new(),
                                    cfg: None,
                                    span: sp,
                                }],
                                name: "A".to_string(),
                                fields: Vec::new(),
                                span: sp,
                            },
                            EnumVariant {
                                attrs: vec![Attribute {
                                    name: "default".to_string(),
                                    args: Vec::new(),
                                    cfg: None,
                                    span: sp,
                                }],
                                name: "B".to_string(),
                                fields: Vec::new(),
                                span: sp,
                            },
                        ],
                    }),
                    span: sp,
                },
            ],
        };
        let errs = expand_derives(&mut prog);
        assert_eq!(errs.len(), 4, "expected 4 errors, got: {errs:?}");
    }

    #[test]
    fn expands_serialize_and_deserialize_derives_on_struct_and_rejects_enum() {
        let mut prog = sample_struct(vec!["Serialize", "Deserialize"]);
        let errs = expand_derives(&mut prog);
        assert!(errs.is_empty(), "expected no errors, got: {errs:?}");

        let mut method_names: Vec<String> = Vec::new();
        for item in &prog.items {
            if let ItemKind::Impl(imp) = &item.kind {
                for m in &imp.methods {
                    method_names.push(m.name.clone());
                }
            }
        }
        for expected in ["to_value", "to_json", "from_value", "from_json"] {
            assert!(
                method_names.iter().any(|n| n == expected),
                "expected derived method `{expected}`, found: {method_names:?}"
            );
        }

        // Deriving Serialize on an enum must produce a clear D0006 diagnostic
        let sp = Span::new(0, 10);
        let mut enum_prog = Program {
            module: Some("Test".to_string()),
            directives: Vec::new(),
            items: vec![Item {
                attrs: vec![Attribute {
                    name: "derive".to_string(),
                    args: vec!["Serialize".to_string()],
                    cfg: None,
                    span: sp,
                }],
                kind: ItemKind::Enum(EnumDecl {
                    is_pub: true,
                    name: "Color".to_string(),
                    generics: Vec::new(),
                    variants: vec![EnumVariant {
                        attrs: Vec::new(),
                        name: "Red".to_string(),
                        fields: Vec::new(),
                        span: sp,
                    }],
                }),
                span: sp,
            }],
        };
        let enum_errs = expand_derives(&mut enum_prog);
        assert_eq!(enum_errs.len(), 1);
        assert_eq!(enum_errs[0].code.as_deref(), Some("D0006"));
    }

    #[test]
    fn synthesizes_refinement_try_new_idempotently() {
        let sp = Span::new(0, 10);
        let mut prog = Program {
            module: Some("RefinedTest".to_string()),
            directives: Vec::new(),
            items: vec![Item {
                attrs: Vec::new(),
                kind: ItemKind::TypeAlias(TypeAliasDecl {
                    is_pub: true,
                    name: "PositiveU64".to_string(),
                    generics: Vec::new(),
                    target: named_ty("UInt64", sp),
                    refinement: Some(binop(BinOp::Gt, ident("self", sp), int_lit("0", sp), sp)),
                }),
                span: sp,
            }],
        };

        let errs = expand_derives(&mut prog);
        assert!(errs.is_empty(), "expected no errors, got: {errs:?}");
        assert_eq!(prog.items.len(), 2, "expected synthesized impl for PositiveU64");
        let ItemKind::Impl(imp) = &prog.items[1].kind else {
            panic!("expected synthesized impl item");
        };
        assert_eq!(imp.methods.len(), 1);
        assert_eq!(imp.methods[0].name, "try_new");

        // Re-running expand_derives must be idempotent
        let errs2 = expand_derives(&mut prog);
        assert!(errs2.is_empty());
        assert_eq!(prog.items.len(), 2, "expand_derives must stay idempotent");
    }
}
