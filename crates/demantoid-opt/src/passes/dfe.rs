use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::CheckedProgram;

use crate::analysis::type_expr_name;
use crate::config::{OptConfig, OptStats};

// ==================== Pass E: Dead Function Elimination (Call-Graph Reachability) ====================

pub(super) fn has_main_fn(items: &[Item]) -> bool {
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
    exported_roots: Vec<String>,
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
            exported_roots: Vec::new(),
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
                    for attr in item.attrs.iter().chain(f.attrs.iter()) {
                        if attr.name == "alias" {
                            for alias in &attr.args {
                                self.free_fns.entry(alias.clone()).or_default().push(f);
                            }
                        }
                        if matches!(
                            attr.name.as_str(),
                            "export"
                                | "export_dm"
                                | "extern_c"
                                | "entry"
                                | "interrupt"
                                | "naked"
                                | "panic_handler"
                                | "alloc"
                                | "free"
                                | "realloc"
                                | "oom_handler"
                        ) {
                            self.exported_roots.push(f.name.clone());
                        }
                    }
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
                ItemKind::Factory(_) | ItemKind::Static(_) | ItemKind::GlobalAsm(_) => {}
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
            TypeKind::Optional(inner)
            | TypeKind::Indirect(inner)
            | TypeKind::Any(inner)
            | TypeKind::Mut(inner) => {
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

pub(super) fn eliminate_dead_functions(opt: &mut CheckedProgram, cfg: &OptConfig, stats: &mut OptStats) {
    let (reachable_fns, reachable_types, reachable_methods) = {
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

        // Seed from `main`, `#[export]` / runtime-hook functions, top-level `ConstDecl`s, and `ExternSpec` contracts.
        st.reachable_fns.insert("main".to_string());
        for root in &collector.exported_roots {
            st.reachable_fns.insert(root.clone());
        }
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
                        let alias_reachable = m
                            .attrs
                            .iter()
                            .filter(|a| a.name == "alias")
                            .flat_map(|a| a.args.iter())
                            .any(|al| st.reachable_methods.contains(al));
                        if (st.reachable_methods.contains(&m.name) || alias_reachable)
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
                        let alias_reachable = m
                            .attrs
                            .iter()
                            .filter(|a| a.name == "alias")
                            .flat_map(|a| a.args.iter())
                            .any(|al| st.reachable_methods.contains(al));
                        if (st.reachable_methods.contains(&m.name) || alias_reachable)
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

        (st.reachable_fns, st.reachable_types, st.reachable_methods)
    };

    let mut eliminated_names: HashSet<String> = HashSet::new();
    for prog in &mut opt.imported_programs {
        prune_dead_free_fns(
            &mut prog.items,
            &reachable_fns,
            &reachable_types,
            &reachable_methods,
            &mut eliminated_names,
            stats,
        );
    }
    prune_dead_free_fns(
        &mut opt.program.items,
        &reachable_fns,
        &reachable_types,
        &reachable_methods,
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
    reachable_types: &HashSet<String>,
    reachable_methods: &HashSet<String>,
    eliminated_names: &mut HashSet<String>,
    stats: &mut OptStats,
) {
    items.retain_mut(|item| match &mut item.kind {
        ItemKind::Module(m) => {
            prune_dead_free_fns(
                &mut m.items,
                reachable_fns,
                reachable_types,
                reachable_methods,
                eliminated_names,
                stats,
            );
            true
        }
        ItemKind::Fn(f) => {
            let alias_reachable = item
                .attrs
                .iter()
                .chain(f.attrs.iter())
                .filter(|a| a.name == "alias")
                .flat_map(|a| a.args.iter())
                .any(|al| reachable_fns.contains(al));
            if f.name == "main" || reachable_fns.contains(&f.name) || alias_reachable {
                true
            } else {
                eliminated_names.insert(f.name.clone());
                stats.dead_fns_eliminated += 1;
                false
            }
        }
        ItemKind::Impl(im) => {
            let target_name = type_expr_name(&im.target_ty);
            let trait_name = im.trait_ty.as_ref().map(type_expr_name);
            let impl_reachable = reachable_types.contains(&target_name)
                || trait_name
                    .as_deref()
                    .is_some_and(|tn| reachable_types.contains(tn));
            if !impl_reachable {
                let before = im.methods.len();
                im.methods.retain(|m| {
                    let alias_reachable = m
                        .attrs
                        .iter()
                        .filter(|a| a.name == "alias")
                        .flat_map(|a| a.args.iter())
                        .any(|al| reachable_methods.contains(al));
                    reachable_methods.contains(&m.name) || alias_reachable
                });
                stats.dead_fns_eliminated += before - im.methods.len();
            }
            true
        }
        ItemKind::Extend(ex) => {
            let target_name = type_expr_name(&ex.target_ty);
            if !reachable_types.contains(&target_name) {
                let before = ex.methods.len();
                ex.methods.retain(|m| {
                    let alias_reachable = m
                        .attrs
                        .iter()
                        .filter(|a| a.name == "alias")
                        .flat_map(|a| a.args.iter())
                        .any(|al| reachable_methods.contains(al));
                    reachable_methods.contains(&m.name) || alias_reachable
                });
                stats.dead_fns_eliminated += before - ex.methods.len();
            }
            true
        }
        _ => true,
    });
}
