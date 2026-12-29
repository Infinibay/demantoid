use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use demantoid_ast::*;

fn sanitize_mod_prefix(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "mod".to_string()
    } else {
        out
    }
}

fn extract_dotted_ident(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Ident(s) => Some(s.clone()),
        ExprKind::FieldAccess {
            base,
            field,
            safe_nav: false,
        } => Some(format!("{}.{field}", extract_dotted_ident(base)?)),
        _ => None,
    }
}

fn extract_root_ident(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Ident(s) => Some(s.as_str()),
        ExprKind::FieldAccess { base, .. } => extract_root_ident(base),
        _ => None,
    }
}

fn collect_type_defs_in_items(
    items: &[Item],
    cur_mod: &str,
    type_defs: &mut HashMap<String, Vec<String>>,
    all_type_names: &mut HashSet<String>,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(mb) => {
                collect_type_defs_in_items(&mb.items, &mb.name, type_defs, all_type_names);
            }
            ItemKind::Struct(st) => {
                all_type_names.insert(st.name.clone());
                let entry = type_defs.entry(st.name.clone()).or_default();
                if !entry.iter().any(|m| m == cur_mod) {
                    entry.push(cur_mod.to_string());
                }
            }
            ItemKind::Enum(en) => {
                all_type_names.insert(en.name.clone());
                let entry = type_defs.entry(en.name.clone()).or_default();
                if !entry.iter().any(|m| m == cur_mod) {
                    entry.push(cur_mod.to_string());
                }
            }
            _ => {}
        }
    }
}

fn collect_local_fn_const_names(items: &[Item], out: &mut HashSet<String>) {
    for item in items {
        match &item.kind {
            ItemKind::Fn(f) => {
                out.insert(f.name.clone());
            }
            ItemKind::Const(c) => {
                out.insert(c.name.clone());
            }
            ItemKind::Static(s) => {
                out.insert(s.name.clone());
            }
            _ => {}
        }
    }
}

fn collect_pattern_idents(pat: &Pattern, out: &mut HashSet<String>) {
    match pat {
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
        Pattern::Ident(n) => {
            if n != "_" {
                out.insert(n.clone());
            }
        }
        Pattern::Tuple(ps) | Pattern::Or(ps) => {
            for p in ps {
                collect_pattern_idents(p, out);
            }
        }
        Pattern::Variant { args, .. } => {
            for p in args {
                collect_pattern_idents(p, out);
            }
        }
    }
}

/// Disambiguates struct/enum declarations and references when two or more distinct modules
/// define a struct or enum with the same unqualified name.
///
/// - When no type name collides across modules, this pass is a zero-allocation no-op.
/// - When a collision exists, each defining module's colliding type gets a unique canonical
///   name `<Mod>__<Type>` so `mod_a.PacketHeader` and `mod_b.PacketHeader` (and all of their
///   methods, layouts, patterns, and generic instantiations) remain completely isolated.
/// - An unqualified reference to a colliding type inside a module that does not define it
///   and imports multiple defining modules produces a hard compile-time ambiguity error.
pub(crate) fn disambiguate_colliding_types(
    program: &mut Program,
    imported_programs: &mut [Program],
    imported_paths: &[Option<PathBuf>],
    per_program_imports: Option<&[HashMap<String, String>]>,
    global_import_aliases: &HashMap<String, String>,
) -> Result<(), Vec<Diagnostic>> {
    let mut type_defs: HashMap<String, Vec<String>> = HashMap::new();
    let mut all_type_names: HashSet<String> = HashSet::new();
    let mut known_mod_names: HashSet<String> = HashSet::new();

    for (idx, imp) in imported_programs.iter().enumerate() {
        let mname = imp
            .module
            .clone()
            .unwrap_or_else(|| format!("__imp_{idx}"));
        known_mod_names.insert(mname.clone());
        collect_type_defs_in_items(&imp.items, &mname, &mut type_defs, &mut all_type_names);
    }
    let root_mod = program
        .module
        .clone()
        .unwrap_or_else(|| "__main".to_string());
    known_mod_names.insert(root_mod.clone());
    collect_type_defs_in_items(&program.items, &root_mod, &mut type_defs, &mut all_type_names);

    let colliding_names: HashSet<String> = type_defs
        .iter()
        .filter(|(_, mods)| mods.len() > 1)
        .map(|(name, _)| name.clone())
        .collect();

    if colliding_names.is_empty() {
        return Ok(());
    }

    // Build canonical mangled names `(mod_name, orig_type_name) -> mangled_name`
    let mut mangled_map: HashMap<(String, String), String> = HashMap::new();
    let mut used_names = all_type_names;
    let mut sorted_colliding: Vec<String> = colliding_names.iter().cloned().collect();
    sorted_colliding.sort();
    for tname in &sorted_colliding {
        if let Some(mods) = type_defs.get(tname) {
            for m in mods {
                let base = format!("{}__{}", sanitize_mod_prefix(m), tname);
                let mut cand = base.clone();
                let mut suffix = 2usize;
                while !used_names.insert(cand.clone()) {
                    cand = format!("{base}_{suffix}");
                    suffix += 1;
                }
                mangled_map.insert((m.clone(), tname.clone()), cand);
            }
        }
    }

    let mut errors: Vec<Diagnostic> = Vec::new();

    for (idx, imp) in imported_programs.iter_mut().enumerate() {
        let mname = imp
            .module
            .clone()
            .unwrap_or_else(|| format!("__imp_{idx}"));
        let local_imports = per_program_imports
            .and_then(|v| v.get(idx))
            .cloned()
            .unwrap_or_else(|| {
                derive_local_imports_from_directives(
                    &imp.directives,
                    global_import_aliases,
                    &known_mod_names,
                    false,
                )
            });
        let err_start = errors.len();
        let mut rewriter = DisambigRewriter {
            cur_mod: mname,
            local_imports,
            global_import_aliases,
            known_mod_names: &known_mod_names,
            colliding_names: &colliding_names,
            type_defs: &type_defs,
            mangled_map: &mangled_map,
            local_fn_consts: HashSet::new(),
            local_type_params: HashSet::new(),
            local_vars: Vec::new(),
            errors: &mut errors,
        };
        collect_local_fn_const_names(&imp.items, &mut rewriter.local_fn_consts);
        rewriter.rewrite_items(&mut imp.items);
        if let Some(Some(path)) = imported_paths.get(idx) {
            for d in &mut errors[err_start..] {
                if d.file.is_none() {
                    d.file = Some(path.clone());
                }
            }
        }
    }

    let root_idx = imported_programs.len();
    let root_local_imports = per_program_imports
        .and_then(|v| v.get(root_idx))
        .cloned()
        .unwrap_or_else(|| {
            derive_local_imports_from_directives(
                &program.directives,
                global_import_aliases,
                &known_mod_names,
                true,
            )
        });
    let mut rewriter = DisambigRewriter {
        cur_mod: root_mod,
        local_imports: root_local_imports,
        global_import_aliases,
        known_mod_names: &known_mod_names,
        colliding_names: &colliding_names,
        type_defs: &type_defs,
        mangled_map: &mangled_map,
        local_fn_consts: HashSet::new(),
        local_type_params: HashSet::new(),
        local_vars: Vec::new(),
        errors: &mut errors,
    };
    collect_local_fn_const_names(&program.items, &mut rewriter.local_fn_consts);
    rewriter.rewrite_items(&mut program.items);

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn derive_local_imports_from_directives(
    directives: &[Directive],
    global_import_aliases: &HashMap<String, String>,
    known_mod_names: &HashSet<String>,
    is_root: bool,
) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for dir in directives {
        if let Directive::Import { path, alias, .. } = dir {
            let joined = path.join(".");
            let default_alias = path.last().cloned().unwrap_or_default();
            let eff_alias = alias.clone().unwrap_or_else(|| default_alias.clone());
            let target = global_import_aliases
                .get(&eff_alias)
                .or_else(|| global_import_aliases.get(&joined))
                .or_else(|| global_import_aliases.get(&default_alias))
                .cloned()
                .or_else(|| {
                    if known_mod_names.contains(&default_alias) {
                        Some(default_alias.clone())
                    } else if known_mod_names.contains(&joined) {
                        Some(joined.clone())
                    } else {
                        None
                    }
                });
            if let Some(t) = target {
                map.insert(eff_alias, t.clone());
                map.insert(joined, t);
            }
        }
    }
    // In-memory unit tests (`check_with_imports_and_aliases`) may pass aliases without
    // writing `import` directives in the root program.
    if is_root && map.is_empty() {
        for (k, v) in global_import_aliases {
            map.insert(k.clone(), v.clone());
        }
    }
    map
}

struct DisambigRewriter<'a> {
    cur_mod: String,
    local_imports: HashMap<String, String>,
    global_import_aliases: &'a HashMap<String, String>,
    known_mod_names: &'a HashSet<String>,
    colliding_names: &'a HashSet<String>,
    type_defs: &'a HashMap<String, Vec<String>>,
    mangled_map: &'a HashMap<(String, String), String>,
    local_fn_consts: HashSet<String>,
    local_type_params: HashSet<String>,
    local_vars: Vec<HashSet<String>>,
    errors: &'a mut Vec<Diagnostic>,
}

impl<'a> DisambigRewriter<'a> {
    fn is_var_shadowed(&self, name: &str) -> bool {
        self.local_vars.iter().rev().any(|s| s.contains(name))
    }

    fn define_var(&mut self, name: &str) {
        if name != "_" {
            if let Some(top) = self.local_vars.last_mut() {
                top.insert(name.to_string());
            }
        }
    }

    fn resolve_module_alias(&self, prefix: &str) -> Option<String> {
        if let Some(m) = self.local_imports.get(prefix) {
            return Some(m.clone());
        }
        if let Some(m) = self.global_import_aliases.get(prefix) {
            return Some(m.clone());
        }
        if self.known_mod_names.contains(prefix) {
            return Some(prefix.to_string());
        }
        None
    }

    fn resolve_qualified_type(&self, prefix: &str, name: &str) -> Option<String> {
        if !self.colliding_names.contains(name) {
            return None;
        }
        let target_mod = self.resolve_module_alias(prefix)?;
        self.mangled_map.get(&(target_mod, name.to_string())).cloned()
    }

    fn resolve_unqualified_type(&mut self, name: &str, span: Span) -> Option<String> {
        if !self.colliding_names.contains(name) || self.local_type_params.contains(name) {
            return None;
        }
        // 1. Defined in the current module -> local definition wins.
        if let Some(mangled) = self.mangled_map.get(&(self.cur_mod.clone(), name.to_string())) {
            return Some(mangled.clone());
        }
        // 2. Check directly imported modules of the current module.
        let mut direct_matches: Vec<(String, String)> = Vec::new(); // (mod_name, alias_hint)
        let mut seen_mods: HashSet<String> = HashSet::new();
        let mut sorted_imports: Vec<(&String, &String)> = self.local_imports.iter().collect();
        sorted_imports.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(b.0)));
        for (alias, target_mod) in sorted_imports {
            if self.mangled_map.contains_key(&(target_mod.clone(), name.to_string()))
                && seen_mods.insert(target_mod.clone())
            {
                direct_matches.push((target_mod.clone(), alias.clone()));
            }
        }
        if direct_matches.len() == 1 {
            let target_mod = &direct_matches[0].0;
            return self
                .mangled_map
                .get(&(target_mod.clone(), name.to_string()))
                .cloned();
        }
        if direct_matches.len() > 1 {
            let mods_desc: Vec<String> = direct_matches
                .iter()
                .map(|(m, _)| format!("`{m}`"))
                .collect();
            let qual_hints: Vec<String> = direct_matches
                .iter()
                .map(|(_, a)| format!("`{a}.{name}`"))
                .collect();
            self.errors.push(
                Diagnostic::new(
                    format!(
                        "ambiguous type `{name}` is defined in multiple imported modules ({})",
                        mods_desc.join(", ")
                    ),
                    span,
                )
                .with_code("T0013")
                .with_label(format!("`{name}` is ambiguous without a module qualifier"))
                .with_help(format!(
                    "qualify the type with its module alias, e.g. {}",
                    qual_hints.join(" or ")
                )),
            );
            return None;
        }
        // 3. Not in current module and not in any direct import -> multiple transitive defs.
        if let Some(mods) = self.type_defs.get(name) {
            let mods_desc: Vec<String> = mods.iter().map(|m| format!("`{m}`")).collect();
            self.errors.push(
                Diagnostic::new(
                    format!(
                        "ambiguous type `{name}` is defined in multiple modules ({})",
                        mods_desc.join(", ")
                    ),
                    span,
                )
                .with_code("T0013")
                .with_label(format!("`{name}` is ambiguous without a module qualifier"))
                .with_help(format!(
                    "import the desired module and qualify the type as `<alias>.{name}`"
                )),
            );
        }
        None
    }

    fn push_generic_params(&mut self, generics: &[GenericParam]) -> HashSet<String> {
        let prev = self.local_type_params.clone();
        for g in generics {
            match g {
                GenericParam::Type { name, .. } | GenericParam::Const { name, .. } => {
                    self.local_type_params.insert(name.clone());
                }
            }
        }
        prev
    }

    fn rewrite_generic_params(&mut self, generics: &mut [GenericParam]) {
        for g in generics {
            match g {
                GenericParam::Type { bounds, .. } => {
                    for b in bounds {
                        self.rewrite_type_expr(b);
                    }
                }
                GenericParam::Const { ty, .. } => {
                    self.rewrite_type_expr(ty);
                }
            }
        }
    }

    fn rewrite_items(&mut self, items: &mut [Item]) {
        for item in items {
            self.rewrite_item(item);
        }
    }

    fn rewrite_item(&mut self, item: &mut Item) {
        let item_span = item.span;
        match &mut item.kind {
            ItemKind::Module(mb) => {
                let prev_mod = std::mem::replace(&mut self.cur_mod, mb.name.clone());
                let prev_imports = self.local_imports.clone();
                let prev_fn_consts = self.local_fn_consts.clone();
                let nested_imports = derive_local_imports_from_directives(
                    &mb.directives,
                    self.global_import_aliases,
                    self.known_mod_names,
                    false,
                );
                for (k, v) in nested_imports {
                    self.local_imports.insert(k, v);
                }
                self.local_fn_consts.clear();
                collect_local_fn_const_names(&mb.items, &mut self.local_fn_consts);
                self.rewrite_items(&mut mb.items);
                self.cur_mod = prev_mod;
                self.local_imports = prev_imports;
                self.local_fn_consts = prev_fn_consts;
            }
            ItemKind::Struct(st) => {
                if let Some(mangled) = self
                    .mangled_map
                    .get(&(self.cur_mod.clone(), st.name.clone()))
                    .cloned()
                {
                    st.name = mangled;
                }
                let prev_tp = self.push_generic_params(&st.generics);
                self.rewrite_generic_params(&mut st.generics);
                for f in &mut st.fields {
                    self.rewrite_type_expr(&mut f.ty);
                }
                for inv in &mut st.invariants {
                    self.rewrite_expr(inv);
                }
                self.local_type_params = prev_tp;
            }
            ItemKind::Enum(en) => {
                if let Some(mangled) = self
                    .mangled_map
                    .get(&(self.cur_mod.clone(), en.name.clone()))
                    .cloned()
                {
                    en.name = mangled;
                }
                let prev_tp = self.push_generic_params(&en.generics);
                self.rewrite_generic_params(&mut en.generics);
                for v in &mut en.variants {
                    for ft in &mut v.fields {
                        self.rewrite_type_expr(ft);
                    }
                }
                self.local_type_params = prev_tp;
            }
            ItemKind::TypeAlias(ta) => {
                let prev_tp = self.push_generic_params(&ta.generics);
                self.rewrite_generic_params(&mut ta.generics);
                self.rewrite_type_expr(&mut ta.target);
                if let Some(ref mut r) = ta.refinement {
                    self.rewrite_expr(r);
                }
                self.local_type_params = prev_tp;
            }
            ItemKind::Trait(tr) => {
                let prev_tp = self.push_generic_params(&tr.generics);
                self.rewrite_generic_params(&mut tr.generics);
                if let Some(ref mut at) = tr.alias_target {
                    self.rewrite_type_expr(at);
                }
                for m in &mut tr.methods {
                    self.rewrite_fn(m);
                }
                self.local_type_params = prev_tp;
            }
            ItemKind::Impl(im) => {
                let prev_tp = self.push_generic_params(&im.generics);
                self.rewrite_generic_params(&mut im.generics);
                if let Some(ref mut tr_ty) = im.trait_ty {
                    self.rewrite_type_expr(tr_ty);
                }
                self.rewrite_type_expr(&mut im.target_ty);
                for m in &mut im.methods {
                    self.rewrite_fn(m);
                }
                self.local_type_params = prev_tp;
            }
            ItemKind::Extend(ex) => {
                self.rewrite_type_expr(&mut ex.target_ty);
                for m in &mut ex.methods {
                    self.rewrite_fn(m);
                }
            }
            ItemKind::Const(c) => {
                self.rewrite_type_expr(&mut c.ty);
                self.rewrite_expr(&mut c.value);
            }
            ItemKind::Static(s) => {
                self.rewrite_type_expr(&mut s.ty);
                if let Some(ref mut v) = s.value {
                    self.rewrite_expr(v);
                }
            }
            ItemKind::GlobalAsm(_) => {}
            ItemKind::Fn(f) => {
                self.rewrite_fn(f);
            }
            ItemKind::ExternSpec(es) => {
                for m in &mut es.methods {
                    self.rewrite_fn(m);
                }
            }
            ItemKind::Factory(fac) => {
                if let Some((prefix, tname)) = fac.target_struct.rsplit_once('.') {
                    if let Some(mangled) = self.resolve_qualified_type(prefix, tname) {
                        fac.target_struct = mangled;
                    }
                } else if let Some(mangled) =
                    self.resolve_unqualified_type(&fac.target_struct, fac.span)
                {
                    fac.target_struct = mangled;
                }
                for f in &mut fac.fields {
                    match &mut f.kind {
                        FactoryFieldKind::Expr(e) => self.rewrite_expr(e),
                        FactoryFieldKind::LazyBlock(b) | FactoryFieldKind::Sequence(b) => {
                            self.rewrite_block(b);
                        }
                    }
                }
                for t in &mut fac.transients {
                    self.rewrite_expr(&mut t.default);
                }
                for tr in &mut fac.traits {
                    for f in &mut tr.fields {
                        match &mut f.kind {
                            FactoryFieldKind::Expr(e) => self.rewrite_expr(e),
                            FactoryFieldKind::LazyBlock(b) | FactoryFieldKind::Sequence(b) => {
                                self.rewrite_block(b);
                            }
                        }
                    }
                    for t in &mut tr.transients {
                        self.rewrite_expr(&mut t.default);
                    }
                    for ab in &mut tr.after_build {
                        self.rewrite_block(ab);
                    }
                }
                for ab in &mut fac.after_build {
                    self.rewrite_block(ab);
                }
                let _ = item_span;
            }
        }
    }

    fn rewrite_fn(&mut self, f: &mut FnDecl) {
        let prev_tp = self.push_generic_params(&f.generics);
        self.rewrite_generic_params(&mut f.generics);
        let mut scope = HashSet::new();
        for p in &mut f.params {
            if let Param::Regular {
                name, ty, default, ..
            } = p
            {
                self.rewrite_type_expr(ty);
                if let Some(def_e) = default {
                    self.rewrite_expr(def_e);
                }
                scope.insert(name.clone());
            }
        }
        if let Some(ref mut ret) = f.ret {
            self.rewrite_type_expr(&mut ret.ty);
            if let Some(ref b) = ret.binding {
                scope.insert(b.clone());
            }
        }
        self.local_vars.push(scope);
        for c in &mut f.contracts {
            self.rewrite_expr(&mut c.expr);
        }
        if let Some(ref mut body) = f.body {
            match body {
                FnBody::Expr(e) => self.rewrite_expr(e),
                FnBody::Block(stmts) => self.rewrite_stmts(stmts),
            }
        }
        self.local_vars.pop();
        self.local_type_params = prev_tp;
    }

    fn rewrite_type_expr(&mut self, ty: &mut TypeExpr) {
        let span = ty.span;
        match &mut ty.kind {
            TypeKind::Named { path, args } => {
                for a in args {
                    match a {
                        TypeArg::Type(t) => self.rewrite_type_expr(t),
                        TypeArg::ConstExpr(e) => self.rewrite_expr(e),
                    }
                }
                if path.len() == 1 {
                    if let Some(mangled) = self.resolve_unqualified_type(&path[0], span) {
                        path[0] = mangled;
                    }
                } else if path.len() >= 2 {
                    let prefix = path[..path.len() - 1].join(".");
                    let tname = path.last().unwrap().clone();
                    if let Some(mangled) = self.resolve_qualified_type(&prefix, &tname) {
                        *path = vec![mangled];
                    }
                }
            }
            TypeKind::Tuple(elems) | TypeKind::Sum(elems) => {
                for e in elems {
                    self.rewrite_type_expr(e);
                }
            }
            TypeKind::Optional(inner)
            | TypeKind::Indirect(inner)
            | TypeKind::Any(inner)
            | TypeKind::Mut(inner) => {
                self.rewrite_type_expr(inner);
            }
            TypeKind::Fn { params, ret } => {
                for p in params {
                    self.rewrite_type_expr(p);
                }
                self.rewrite_type_expr(ret);
            }
        }
    }

    fn rewrite_block(&mut self, blk: &mut Block) {
        let mut scope = HashSet::new();
        for p in &blk.params {
            if p != "_" {
                scope.insert(p.clone());
            }
        }
        self.local_vars.push(scope);
        self.rewrite_stmts(&mut blk.body);
        self.local_vars.pop();
    }

    fn rewrite_stmts(&mut self, stmts: &mut [Stmt]) {
        for s in stmts {
            self.rewrite_stmt(s);
        }
    }

    fn rewrite_stmt(&mut self, stmt: &mut Stmt) {
        match &mut stmt.kind {
            StmtKind::Expr(e) => self.rewrite_expr(e),
            StmtKind::TypedLet { name, ty, value } => {
                self.rewrite_type_expr(ty);
                self.rewrite_expr(value);
                self.define_var(name);
            }
            StmtKind::Assign { target, value, .. } => {
                self.rewrite_expr(value);
                match target {
                    AssignTarget::Expr(lhs) => {
                        if let ExprKind::Ident(n) = &lhs.kind {
                            self.define_var(n);
                        } else {
                            self.rewrite_expr(lhs);
                        }
                    }
                    AssignTarget::Tuple(names) => {
                        for n in names {
                            self.define_var(n);
                        }
                    }
                    AssignTarget::Multi(exprs) => {
                        for e in exprs {
                            if let ExprKind::Ident(n) = &e.kind {
                                self.define_var(n);
                            } else {
                                self.rewrite_expr(e);
                            }
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        for (_, binding) in fields {
                            self.define_var(binding);
                        }
                    }
                }
            }
            StmtKind::Return { value, guard } => {
                if let Some(v) = value {
                    self.rewrite_expr(v);
                }
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    self.rewrite_expr(c);
                }
            }
            StmtKind::Break { guard } | StmtKind::Next { guard } => {
                if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                    self.rewrite_expr(c);
                }
            }
            StmtKind::While {
                cond,
                contracts,
                body,
            } => {
                self.rewrite_expr(cond);
                for c in contracts {
                    self.rewrite_expr(&mut c.expr);
                }
                self.local_vars.push(HashSet::new());
                self.rewrite_stmts(body);
                self.local_vars.pop();
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                self.rewrite_expr(iter);
                self.rewrite_pattern(pattern, stmt.span);
                let mut scope = HashSet::new();
                collect_pattern_idents(pattern, &mut scope);
                self.local_vars.push(scope);
                self.rewrite_stmts(body);
                self.local_vars.pop();
            }
            StmtKind::Defer(body) | StmtKind::Proof(body) => {
                self.local_vars.push(HashSet::new());
                self.rewrite_stmts(body);
                self.local_vars.pop();
            }
        }
    }

    fn rewrite_pattern(&mut self, pat: &mut Pattern, span: Span) {
        match pat {
            Pattern::Wildcard | Pattern::Ident(_) => {}
            Pattern::Tuple(ps) | Pattern::Or(ps) => {
                for p in ps {
                    self.rewrite_pattern(p, span);
                }
            }
            Pattern::Variant { path, args } => {
                for a in args {
                    self.rewrite_pattern(a, span);
                }
                if path.len() == 2 {
                    if let Some(mangled) = self.resolve_unqualified_type(&path[0], span) {
                        path[0] = mangled;
                    }
                } else if path.len() >= 3 {
                    let prefix = path[..path.len() - 2].join(".");
                    let ename = path[path.len() - 2].clone();
                    let vname = path.last().unwrap().clone();
                    if let Some(mangled) = self.resolve_qualified_type(&prefix, &ename) {
                        *path = vec![mangled, vname];
                    }
                }
            }
            Pattern::Literal(e) => self.rewrite_expr(e),
            Pattern::Range { start, end, .. } => {
                self.rewrite_expr(start);
                self.rewrite_expr(end);
            }
        }
    }

    fn rewrite_expr(&mut self, expr: &mut Expr) {
        let span = expr.span;
        match &mut expr.kind {
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::Nil
            | ExprKind::StringLit(_)
            | ExprKind::Symbol(_)
            | ExprKind::FieldRef(_) => {}
            ExprKind::Ident(name) => {
                if !self.is_var_shadowed(name)
                    && !self.local_fn_consts.contains(name)
                    && self.colliding_names.contains(name)
                {
                    if let Some(mangled) = self.resolve_unqualified_type(name, span) {
                        *name = mangled;
                    }
                }
            }
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav,
            } => {
                if !*safe_nav && self.colliding_names.contains(field) {
                    let root_shadowed = extract_root_ident(base)
                        .is_some_and(|r| self.is_var_shadowed(r));
                    if !root_shadowed {
                        if let Some(prefix) = extract_dotted_ident(base) {
                            if let Some(mangled) = self.resolve_qualified_type(&prefix, field) {
                                expr.kind = ExprKind::Ident(mangled);
                                return;
                            }
                        }
                    }
                }
                self.rewrite_expr(base);
            }
            ExprKind::Path { base, .. } => {
                self.rewrite_expr(base);
            }
            ExprKind::MethodRef { receiver, .. } => {
                self.rewrite_expr(receiver);
            }
            ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } => {
                self.rewrite_expr(callee);
                for ta in type_args {
                    match ta {
                        TypeArg::Type(t) => self.rewrite_type_expr(t),
                        TypeArg::ConstExpr(e) => self.rewrite_expr(e),
                    }
                }
                for a in args {
                    self.rewrite_expr(&mut a.value);
                }
                if let Some(blk) = block {
                    self.rewrite_block(blk);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.rewrite_expr(e);
                    }
                }
            }
            ExprKind::InlineAsm(asm) => {
                for op in &mut asm.operands {
                    match op {
                        AsmOperand::In { expr: e, .. } => self.rewrite_expr(e),
                        AsmOperand::Out { ty, .. } => self.rewrite_type_expr(ty),
                    }
                }
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                for e in es {
                    self.rewrite_expr(e);
                }
            }
            ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
                self.rewrite_expr(inner);
            }
            ExprKind::Binary { left, right, .. } => {
                self.rewrite_expr(left);
                self.rewrite_expr(right);
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.rewrite_expr(s);
                }
                if let Some(e) = end {
                    self.rewrite_expr(e);
                }
            }
            ExprKind::Index { base, index } => {
                self.rewrite_expr(base);
                self.rewrite_expr(index);
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let mut then_scope = HashSet::new();
                match cond.as_mut() {
                    IfCond::Expr(e) => self.rewrite_expr(e),
                    IfCond::Binding { pattern, value } => {
                        self.rewrite_expr(value);
                        self.rewrite_pattern(pattern, value.span);
                        collect_pattern_idents(pattern, &mut then_scope);
                    }
                }
                self.local_vars.push(then_scope);
                self.rewrite_stmts(then_branch);
                self.local_vars.pop();
                for (c, b) in elsifs {
                    let mut e_scope = HashSet::new();
                    match c {
                        IfCond::Expr(e) => self.rewrite_expr(e),
                        IfCond::Binding { pattern, value } => {
                            self.rewrite_expr(value);
                            self.rewrite_pattern(pattern, value.span);
                            collect_pattern_idents(pattern, &mut e_scope);
                        }
                    }
                    self.local_vars.push(e_scope);
                    self.rewrite_stmts(b);
                    self.local_vars.pop();
                }
                if let Some(eb) = else_branch {
                    self.local_vars.push(HashSet::new());
                    self.rewrite_stmts(eb);
                    self.local_vars.pop();
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.rewrite_expr(scrutinee);
                for arm in arms {
                    self.rewrite_pattern(&mut arm.pattern, arm.span);
                    let mut scope = HashSet::new();
                    collect_pattern_idents(&arm.pattern, &mut scope);
                    self.local_vars.push(scope);
                    self.rewrite_stmts(&mut arm.body);
                    self.local_vars.pop();
                }
            }
            ExprKind::OrControl { expr: inner, fallback } => {
                self.rewrite_expr(inner);
                match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => self.rewrite_expr(e),
                    OrFallback::Block(stmts) => {
                        self.local_vars.push(HashSet::new());
                        self.rewrite_stmts(stmts);
                        self.local_vars.pop();
                    }
                    OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
                }
            }
            ExprKind::Lambda {
                params,
                param_types,
                ret_ty,
                body,
                block_body,
            } => {
                for pt in param_types.iter_mut().flatten() {
                    self.rewrite_type_expr(pt);
                }
                if let Some(rt) = ret_ty {
                    self.rewrite_type_expr(rt);
                }
                let mut scope = HashSet::new();
                for p in params {
                    if p != "_" {
                        scope.insert(p.clone());
                    }
                }
                self.local_vars.push(scope);
                self.rewrite_expr(body);
                if let Some(stmts) = block_body {
                    self.rewrite_stmts(stmts);
                }
                self.local_vars.pop();
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                self.local_vars.push(HashSet::new());
                self.rewrite_stmts(body);
                self.local_vars.pop();
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    self.local_vars.push(HashSet::new());
                    self.rewrite_stmts(&mut arm.body);
                    self.local_vars.pop();
                }
                self.local_vars.push(HashSet::new());
                self.rewrite_stmts(fallback);
                self.local_vars.pop();
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                for arm in arms {
                    self.local_vars.push(HashSet::new());
                    self.rewrite_stmts(&mut arm.body);
                    self.local_vars.pop();
                }
                self.local_vars.push(HashSet::new());
                self.rewrite_stmts(fallback);
                self.local_vars.pop();
            }
            ExprKind::Forall { var, domain, body } => {
                self.rewrite_expr(domain);
                let mut scope = HashSet::new();
                scope.insert(var.clone());
                self.local_vars.push(scope);
                self.rewrite_expr(body);
                self.local_vars.pop();
            }
            ExprKind::StructUpdate { base, updates } => {
                self.rewrite_expr(base);
                for (_, e) in updates {
                    self.rewrite_expr(e);
                }
            }
            ExprKind::MapLit(pairs) => {
                for (k, v) in pairs {
                    self.rewrite_expr(k);
                    self.rewrite_expr(v);
                }
            }
        }
    }
}
