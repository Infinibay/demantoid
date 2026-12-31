//! Embedded `DMMETA v1` binary metadata builder and LLVM IR section emitter
//! for Demantoid Native Dynamic Libraries (DLLD).

use std::collections::HashSet;
use std::fmt::Write as _;

use demantoid_ast::dm_meta::{
    dm_meta_section_for_os, DmMetaModule, DmMetaParam, DmMetaSymbol, DmMetaType, DM_ABI_VERSION,
    DM_FLAG_FREESTANDING, DM_FLAG_NO_ALLOC, DM_FLAG_VERIFIED_ALL, DM_FN_IS_METHOD, DM_FN_NO_ALLOC,
    DM_FN_TOTAL, DM_FN_VERIFIED, DM_PARAM_BORROW, DM_PARAM_MUT, DM_PARAM_TAKE, DM_PARAM_VIEW,
    DM_TY_HAS_DROP, DM_TY_LINEAR, DM_TY_PACKED, DM_TY_REPR_C, DM_TY_VIEW,
};
use demantoid_ast::*;
use demantoid_opt::TargetOs;
use demantoid_typeck::CheckedProgram;

use crate::{sanitize_sym, LlvmCodegen};

pub(crate) fn canonical_dm_fn_sym(mod_name: &str, fn_name: &str) -> String {
    format!(
        "__dm_abi_{}__{}",
        sanitize_sym(mod_name),
        sanitize_sym(fn_name)
    )
}

pub(crate) fn canonical_dm_method_sym(
    mod_name: &str,
    struct_name: &str,
    method_name: &str,
) -> String {
    format!(
        "__dm_abi_{}__{}__{}",
        sanitize_sym(mod_name),
        sanitize_sym(struct_name),
        sanitize_sym(method_name)
    )
}

pub(crate) fn attr_export_dm_sym(attrs: &[Attribute]) -> Option<Option<String>> {
    attrs.iter().find(|a| a.name == "export_dm").map(|a| {
        a.args
            .iter()
            .find(|arg| !arg.contains(':'))
            .cloned()
    })
}

pub(crate) fn attr_dm_sym(attrs: &[Attribute]) -> Option<String> {
    attrs
        .iter()
        .find(|a| a.name == "dm_sym")
        .and_then(|a| a.args.first().cloned())
}

impl LlvmCodegen {
    /// Builds `DmMetaModule` from the root module and emits `@__dm_meta_blob`,
    /// `@llvm.used`, and `@__dm_abi_descriptor(ptr %out_len) -> ptr` into the LLVM IR.
    pub(crate) fn emit_dm_meta_section(&mut self, checked: &CheckedProgram) -> Option<DmMetaModule> {
        if !self.opts.dm_abi && self.dm_exported_syms.is_empty() {
            return None;
        }

        let mod_name = self.root_module.clone();
        let mut linear_structs: HashSet<String> = HashSet::new();
        let mut view_structs: HashSet<String> = HashSet::new();

        // Gather root items (flattening nested module blocks if any)
        let mut root_items: Vec<Item> = Vec::new();
        collect_flat_items(&checked.program.items, &mut root_items);

        // Pass 1: collect public structs
        let mut types: Vec<DmMetaType> = Vec::new();
        for item in &root_items {
            if let ItemKind::Struct(st) = &item.kind {
                if !st.generics.is_empty() {
                    continue;
                }
                if st.is_linear {
                    linear_structs.insert(st.name.clone());
                }
                if st.is_view {
                    view_structs.insert(st.name.clone());
                }
                if !st.is_pub && !self.opts.dm_abi {
                    continue;
                }
                if !st.is_pub {
                    continue;
                }
                let layout = self.structs.get(&st.name);
                let mut tflags = 0u32;
                if st.is_linear {
                    tflags |= DM_TY_LINEAR;
                }
                if st.is_view {
                    tflags |= DM_TY_VIEW;
                }
                let (size, align) = if let Some(l) = layout {
                    if l.repr_c {
                        tflags |= DM_TY_REPR_C;
                    }
                    if l.packed {
                        tflags |= DM_TY_PACKED;
                    }
                    (l.size as u32, l.align as u32)
                } else {
                    (0, 1)
                };
                let drop_sym = if self.drop_impls.contains(&st.name) {
                    tflags |= DM_TY_HAS_DROP;
                    self.method_metas
                        .get(&(st.name.clone(), "drop!".to_string()))
                        .map(|m| m.llvm_name.clone())
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                let fields: Vec<(String, String, u32)> = st
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(idx, f)| {
                        let off = layout
                            .and_then(|l| l.field_offsets.get(idx).copied())
                            .unwrap_or(0) as u32;
                        (f.name.clone(), render_type_expr(&f.ty), off)
                    })
                    .collect();
                let invariants: Vec<String> = st
                    .invariants
                    .iter()
                    .map(|e| render_expr(e, None))
                    .collect();

                types.push(DmMetaType {
                    name: st.name.clone(),
                    flags: tflags,
                    size,
                    align,
                    drop_sym,
                    fields,
                    invariants,
                });
            }
        }

        // Pass 2: collect exported functions & methods
        let mut symbols: Vec<DmMetaSymbol> = Vec::new();
        for item in &root_items {
            match &item.kind {
                ItemKind::Fn(f) => {
                    if f.modifiers.is_spec
                        || f.body.is_none()
                        || !f.generics.is_empty()
                        || Self::fn_has_yield(f)
                        || self.fn_has_trait_param(f)
                        || f.name == "main"
                    {
                        continue;
                    }
                    let combined_attrs: Vec<Attribute> = item
                        .attrs
                        .iter()
                        .chain(f.attrs.iter())
                        .cloned()
                        .collect();
                    let has_export_dm = attr_export_dm_sym(&combined_attrs).is_some();
                    let has_export_c = combined_attrs.iter().any(|a| a.name == "export");
                    let should_include =
                        has_export_dm || has_export_c || (self.opts.dm_abi && f.modifiers.is_pub);
                    if !should_include {
                        continue;
                    }
                    let exported_sym = self
                        .module_fn_metas
                        .get(&(mod_name.clone(), f.name.clone()))
                        .or_else(|| self.fn_metas.get(&f.name))
                        .map(|m| m.llvm_name.clone())
                        .unwrap_or_else(|| canonical_dm_fn_sym(&mod_name, &f.name));

                    symbols.push(build_meta_symbol(
                        f,
                        None,
                        &exported_sym,
                        checked.no_alloc,
                        &linear_structs,
                        &view_structs,
                    ));
                }
                ItemKind::Impl(im) => {
                    if !im.generics.is_empty() || im.trait_ty.is_some() {
                        continue;
                    }
                    let raw_target = self.type_ident(&im.target_ty);
                    let target = Self::canonical_builtin_target(&raw_target).to_string();
                    if self.generic_structs.contains_key(&target) {
                        continue;
                    }
                    for m in &im.methods {
                        if m.modifiers.is_spec
                            || m.body.is_none()
                            || !m.generics.is_empty()
                            || Self::fn_has_yield(m)
                            || self.fn_has_trait_param(m)
                        {
                            continue;
                        }
                        let has_export_dm = attr_export_dm_sym(&m.attrs).is_some();
                        let should_include =
                            has_export_dm || (self.opts.dm_abi && m.modifiers.is_pub);
                        if !should_include {
                            continue;
                        }
                        let exported_sym = self
                            .method_metas
                            .get(&(target.clone(), m.name.clone()))
                            .map(|meta| meta.llvm_name.clone())
                            .unwrap_or_else(|| canonical_dm_method_sym(&mod_name, &target, &m.name));

                        symbols.push(build_meta_symbol(
                            m,
                            Some(&target),
                            &exported_sym,
                            checked.no_alloc,
                            &linear_structs,
                            &view_structs,
                        ));
                    }
                }
                _ => {}
            }
        }

        let mut flags = 0u32;
        if checked.no_alloc {
            flags |= DM_FLAG_NO_ALLOC;
        }
        if self.freestanding {
            flags |= DM_FLAG_FREESTANDING;
        }
        if self.opts.dm_meta_verified_all {
            flags |= DM_FLAG_VERIFIED_ALL;
        }

        let mut meta = DmMetaModule {
            abi_version: DM_ABI_VERSION,
            flags,
            capabilities: self.opts.dm_meta_capabilities,
            abi_hash: String::new(),
            specs_hash: self.opts.dm_meta_specs_hash.clone(),
            compiler_version: env!("CARGO_PKG_VERSION").to_string(),
            target_triple: self.opts.target_spec().triple().to_string(),
            module_name: mod_name.clone(),
            types,
            symbols,
        };
        meta.abi_hash = meta.compute_abi_hash();
        let blob = meta.encode();

        let os_str = match self.opts.target_os {
            TargetOs::Macos => "macos",
            TargetOs::Windows => "windows",
            _ => "linux",
        };
        let section = dm_meta_section_for_os(os_str);

        // Emit @__dm_meta_blob into the OS-specific metadata section
        let mut escaped = String::with_capacity(blob.len() * 3);
        for &b in &blob {
            let _ = write!(escaped, "\\{b:02X}");
        }
        let n = blob.len();
        writeln!(
            self.globals,
            "@__dm_meta_blob = private constant [{n} x i8] c\"{escaped}\", section \"{section}\", align 8"
        )
        .unwrap();
        writeln!(
            self.globals,
            "@llvm.used = appending global [1 x ptr] [ptr @__dm_meta_blob], section \"llvm.metadata\""
        )
        .unwrap();

        // Emit portable C-ABI entry point: ptr @__dm_abi_descriptor(ptr %out_len)
        let export_linkage = if self.opts.shared && self.opts.target_os == TargetOs::Windows {
            "dllexport "
        } else {
            "dso_local "
        };
        writeln!(
            self.body_ir,
            "\ndefine {export_linkage}ptr @__dm_abi_descriptor(ptr %out_len) #0 {{"
        )
        .unwrap();
        writeln!(self.body_ir, "entry:").unwrap();
        writeln!(self.body_ir, "  %has_out = icmp ne ptr %out_len, null").unwrap();
        writeln!(
            self.body_ir,
            "  br i1 %has_out, label %write_len, label %done"
        )
        .unwrap();
        writeln!(self.body_ir, "write_len:").unwrap();
        writeln!(self.body_ir, "  store i64 {n}, ptr %out_len, align 8").unwrap();
        writeln!(self.body_ir, "  br label %done").unwrap();
        writeln!(self.body_ir, "done:").unwrap();
        writeln!(self.body_ir, "  ret ptr @__dm_meta_blob").unwrap();
        writeln!(self.body_ir, "}}").unwrap();

        self.exported_fn_syms
            .insert("__dm_abi_descriptor".to_string());
        self.c_abi_fn_syms.insert("__dm_abi_descriptor".to_string());
        self.root_fn_syms.insert("__dm_abi_descriptor".to_string());
        self.sym_to_module
            .insert("__dm_abi_descriptor".to_string(), mod_name);

        Some(meta)
    }

    /// Emits an external LLVM `declare` for a bodyless `#[dm_sym("...")]` function or method
    /// imported from a `.dmh` interface header.
    pub(crate) fn emit_dm_sym_declare(&mut self, meta: &crate::FnMeta) {
        let is_win_c_abi = self.opts.target_os == TargetOs::Windows;
        let ret_int_abi_ty = if is_win_c_abi {
            self.win_c_abi_small_struct_int_ty(&meta.ret)
        } else {
            None
        };
        let ret_is_agg = meta.ret.is_aggregate();
        let ret_uses_sret = ret_is_agg && ret_int_abi_ty.is_none();
        let ret_ll = if ret_uses_sret || matches!(meta.ret, crate::CgTy::Void) {
            "void".to_string()
        } else if let Some(int_ty) = ret_int_abi_ty {
            int_ty.to_string()
        } else {
            meta.ret.llvm_name(self.opts.target)
        };

        let mut sig_parts: Vec<String> = Vec::new();
        if ret_uses_sret {
            if is_win_c_abi && matches!(meta.ret, crate::CgTy::Struct(_)) {
                sig_parts.push(format!("ptr sret({})", meta.ret.llvm_name(self.opts.target)));
            } else {
                sig_parts.push("ptr".to_string());
            }
        }
        if meta.is_method_of.is_some() {
            sig_parts.push("ptr".to_string());
        }
        for (mode, _, pty) in &meta.params {
            if pty.is_aggregate() || *mode == ParamMode::Mut {
                if is_win_c_abi && *mode != ParamMode::Mut {
                    if let Some(int_ty) = self.win_c_abi_small_struct_int_ty(pty) {
                        sig_parts.push(int_ty.to_string());
                        continue;
                    }
                }
                sig_parts.push("ptr".to_string());
            } else {
                sig_parts.push(pty.llvm_name(self.opts.target));
            }
        }

        self.extra_decls.insert(format!(
            "declare {ret_ll} @{}({})",
            meta.llvm_name,
            sig_parts.join(", ")
        ));
    }
}

fn collect_flat_items(items: &[Item], out: &mut Vec<Item>) {
    for item in items {
        if let ItemKind::Module(m) = &item.kind {
            collect_flat_items(&m.items, out);
        } else {
            out.push(item.clone());
        }
    }
}

fn build_meta_symbol(
    f: &FnDecl,
    owner: Option<&str>,
    exported_sym: &str,
    mod_no_alloc: bool,
    linear_structs: &HashSet<String>,
    view_structs: &HashSet<String>,
) -> DmMetaSymbol {
    let mut fn_flags = 0u32;
    if f.modifiers.is_verified {
        fn_flags |= DM_FN_VERIFIED;
    }
    if f.modifiers.is_total {
        fn_flags |= DM_FN_TOTAL;
    }
    if mod_no_alloc {
        fn_flags |= DM_FN_NO_ALLOC;
    }
    if owner.is_some() {
        fn_flags |= DM_FN_IS_METHOD;
    }

    let mut params = Vec::new();
    for p in &f.params {
        let Param::Regular { mode, name, ty, .. } = p else {
            continue;
        };
        let ty_str = render_type_expr(ty);
        let base_name = type_base_name(ty);
        let is_linear = linear_structs.contains(base_name.as_str());
        let is_view = view_structs.contains(base_name.as_str()) || base_name == "StrView";
        let dm_mode = match mode {
            ParamMode::Mut => DM_PARAM_MUT,
            ParamMode::Take => DM_PARAM_TAKE,
            ParamMode::Borrow | ParamMode::Using => {
                if is_view {
                    DM_PARAM_VIEW
                } else {
                    DM_PARAM_BORROW
                }
            }
        };
        params.push(DmMetaParam {
            name: name.clone(),
            type_str: ty_str,
            mode: dm_mode,
            is_linear,
            is_view,
        });
    }

    let (ret_type, ret_is_linear, ret_binding) = if let Some(ref ret) = f.ret {
        let ty_str = render_type_expr(&ret.ty);
        let base = type_base_name(&ret.ty);
        (
            ty_str,
            linear_structs.contains(base.as_str()),
            ret.binding.as_deref(),
        )
    } else {
        ("Unit".to_string(), false, None)
    };

    let mut requires = Vec::new();
    let mut ensures = Vec::new();
    for c in &f.contracts {
        match c.kind {
            ContractKind::Requires => requires.push(render_expr(&c.expr, None)),
            ContractKind::Ensures => {
                let rewrite_ret = ret_binding.filter(|b| *b != "res");
                ensures.push(render_expr(&c.expr, rewrite_ret));
            }
            _ => {}
        }
    }

    let qualified_name = match owner {
        Some(o) => format!("{o}::{}", f.name),
        None => f.name.clone(),
    };

    DmMetaSymbol {
        exported_sym: exported_sym.to_string(),
        qualified_name,
        fn_flags,
        params,
        ret_type,
        ret_is_linear,
        requires,
        ensures,
    }
}

fn type_base_name(ty: &TypeExpr) -> String {
    match &ty.kind {
        TypeKind::Named { path, .. } => path.last().cloned().unwrap_or_default(),
        TypeKind::Mut(inner) | TypeKind::Optional(inner) | TypeKind::Indirect(inner) => {
            type_base_name(inner)
        }
        _ => String::new(),
    }
}

fn render_type_expr(ty: &TypeExpr) -> String {
    match &ty.kind {
        TypeKind::Named { path, args } => {
            let base = path.join(".");
            if args.is_empty() {
                base
            } else {
                let rendered: Vec<String> = args
                    .iter()
                    .map(|a| match a {
                        TypeArg::Type(t) => render_type_expr(t),
                        TypeArg::ConstExpr(e) => render_expr(e, None),
                    })
                    .collect();
                format!("{base}[{}]", rendered.join(", "))
            }
        }
        TypeKind::Tuple(elems) => {
            let rendered: Vec<String> = elems.iter().map(render_type_expr).collect();
            format!("({})", rendered.join(", "))
        }
        TypeKind::Optional(inner) => format!("{}?", render_type_expr(inner)),
        TypeKind::Indirect(inner) => format!("indirect {}", render_type_expr(inner)),
        TypeKind::Any(inner) => format!("any {}", render_type_expr(inner)),
        TypeKind::Mut(inner) => format!("mut {}", render_type_expr(inner)),
        TypeKind::Sum(elems) => {
            let rendered: Vec<String> = elems.iter().map(render_type_expr).collect();
            rendered.join(" | ")
        }
        TypeKind::Fn { params, ret } => {
            let ps: Vec<String> = params.iter().map(render_type_expr).collect();
            format!("fn({}) -> {}", ps.join(", "), render_type_expr(ret))
        }
    }
}

fn render_expr(expr: &Expr, rename_ret: Option<&str>) -> String {
    match &expr.kind {
        ExprKind::IntLit(s) | ExprKind::FloatLit(s) => s.clone(),
        ExprKind::BoolLit(b) => if *b { "true" } else { "false" }.to_string(),
        ExprKind::CharLit(c) => format!("'{c}'"),
        ExprKind::Nil => "nil".to_string(),
        ExprKind::StringLit(s) => format!("{s:?}"),
        ExprKind::Symbol(s) => format!(":{s}"),
        ExprKind::Ident(s) => {
            if let Some(old_b) = rename_ret {
                if s == old_b {
                    return "res".to_string();
                }
            }
            s.clone()
        }
        ExprKind::FieldRef(s) => format!("@{s}"),
        ExprKind::Unary { op, expr } => {
            let inner = render_expr(expr, rename_ret);
            match op {
                UnaryOp::Not => format!("!({inner})"),
                UnaryOp::Neg => format!("-({inner})"),
                UnaryOp::Try => format!("try {inner}"),
                UnaryOp::Take => format!("take {inner}"),
                UnaryOp::Mut => format!("mut {inner}"),
            }
        }
        ExprKind::Binary { op, left, right } => {
            let l = render_expr(left, rename_ret);
            let r = render_expr(right, rename_ret);
            let op_s = match op {
                BinOp::Implies => "==>",
                BinOp::Coalesce => "??",
                BinOp::Or => "||",
                BinOp::And => "&&",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::In => "in",
                BinOp::BitOr => "|",
                BinOp::BitXor => "^",
                BinOp::BitAnd => "&",
                BinOp::Shl => "<<",
                BinOp::Shr => ">>",
                BinOp::Add => "+",
                BinOp::Sub => "-",
                BinOp::Mul => "*",
                BinOp::Div => "/",
                BinOp::Rem => "%",
            };
            format!("({l} {op_s} {r})")
        }
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => {
            let s = start
                .as_ref()
                .map(|e| render_expr(e, rename_ret))
                .unwrap_or_default();
            let e = end
                .as_ref()
                .map(|e| render_expr(e, rename_ret))
                .unwrap_or_default();
            let dots = if *inclusive { ".." } else { "..." };
            format!("{s}{dots}{e}")
        }
        ExprKind::Path { base, member } => {
            format!("{}.{member}", render_expr(base, rename_ret))
        }
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav,
        } => {
            let sep = if *safe_nav { "?." } else { "." };
            format!("{}{sep}{field}", render_expr(base, rename_ret))
        }
        ExprKind::Call { callee, args, .. } => {
            let c = render_expr(callee, rename_ret);
            let a: Vec<String> = args
                .iter()
                .map(|arg| {
                    let v = render_expr(&arg.value, rename_ret);
                    if let Some(ref n) = arg.name {
                        format!("{n}: {v}")
                    } else {
                        v
                    }
                })
                .collect();
            format!("{c}({})", a.join(", "))
        }
        ExprKind::Index { base, index } => {
            format!(
                "{}[{}]",
                render_expr(base, rename_ret),
                render_expr(index, rename_ret)
            )
        }
        ExprKind::Forall { var, domain, body } => {
            format!(
                "forall {var} in {}: {}",
                render_expr(domain, rename_ret),
                render_expr(body, rename_ret)
            )
        }
        ExprKind::Tuple(elems) => {
            let ps: Vec<String> = elems.iter().map(|e| render_expr(e, rename_ret)).collect();
            format!("({})", ps.join(", "))
        }
        _ => "true".to_string(),
    }
}
