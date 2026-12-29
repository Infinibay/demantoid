use std::collections::HashSet;

use demantoid_ast::*;

use crate::{Checker, Ty};

impl Checker {
    // ==================== MVS Rule 1: Struct View Safety ====================

    pub(crate) fn check_removed_string_types_in_items(&mut self, items: &[Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Struct(st) => {
                    for f in &st.fields {
                        self.check_removed_string_type_expr(&f.ty);
                    }
                    for g in &st.generics {
                        if let GenericParam::Type { bounds, .. } = g {
                            for b in bounds {
                                self.check_removed_string_type_expr(b);
                            }
                        }
                    }
                }
                ItemKind::Enum(en) => {
                    for v in &en.variants {
                        for ft in &v.fields {
                            self.check_removed_string_type_expr(ft);
                        }
                    }
                }
                ItemKind::Trait(tr) => {
                    for m in &tr.methods {
                        self.check_removed_string_types_in_fn(m);
                    }
                }
                ItemKind::TypeAlias(ta) => {
                    self.check_removed_string_type_expr(&ta.target);
                }
                ItemKind::Const(c) => {
                    self.check_removed_string_type_expr(&c.ty);
                    self.check_removed_string_types_in_expr(&c.value);
                }
                ItemKind::Static(s) => {
                    self.check_removed_string_type_expr(&s.ty);
                    if let Some(ref val) = s.value {
                        self.check_removed_string_types_in_expr(val);
                    }
                }
                ItemKind::GlobalAsm(_) => {}
                ItemKind::Fn(f) => {
                    self.check_removed_string_types_in_fn(f);
                }
                ItemKind::Impl(im) => {
                    if let Some(tr) = &im.trait_ty {
                        self.check_removed_string_type_expr(tr);
                    }
                    self.check_removed_string_type_expr(&im.target_ty);
                    for m in &im.methods {
                        self.check_removed_string_types_in_fn(m);
                    }
                }
                ItemKind::Extend(ex) => {
                    self.check_removed_string_type_expr(&ex.target_ty);
                    for m in &ex.methods {
                        self.check_removed_string_types_in_fn(m);
                    }
                }
                ItemKind::ExternSpec(es) => {
                    for m in &es.methods {
                        self.check_removed_string_types_in_fn(m);
                    }
                }
                ItemKind::Module(mb) => {
                    self.check_removed_string_types_in_items(&mb.items);
                }
                ItemKind::Factory(_) => {}
            }
        }
    }

    pub(crate) fn check_removed_string_types_in_fn(&mut self, f: &FnDecl) {
        for g in &f.generics {
            if let GenericParam::Type { bounds, .. } = g {
                for b in bounds {
                    self.check_removed_string_type_expr(b);
                }
            }
        }
        for p in &f.params {
            if let Param::Regular { ty, default, .. } = p {
                self.check_removed_string_type_expr(ty);
                if let Some(def_e) = default {
                    self.check_removed_string_types_in_expr(def_e);
                }
            }
        }
        if let Some(ret) = &f.ret {
            self.check_removed_string_type_expr(&ret.ty);
        }
        if let Some(body) = &f.body {
            match body {
                FnBody::Expr(e) => self.check_removed_string_types_in_expr(e),
                FnBody::Block(stmts) => self.check_removed_string_types_in_stmts(stmts),
            }
        }
    }

    pub(crate) fn check_removed_string_types_in_stmts(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            match &s.kind {
                StmtKind::Expr(e) => self.check_removed_string_types_in_expr(e),
                StmtKind::TypedLet { ty, value, .. } => {
                    self.check_removed_string_type_expr(ty);
                    self.check_removed_string_types_in_expr(value);
                }
                StmtKind::Assign { target, value, .. } => {
                    match target {
                        AssignTarget::Expr(e) => self.check_removed_string_types_in_expr(e),
                        AssignTarget::Multi(es) => {
                            for e in es {
                                self.check_removed_string_types_in_expr(e);
                            }
                        }
                        AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                    }
                    self.check_removed_string_types_in_expr(value);
                }
                StmtKind::Return { value, guard } => {
                    if let Some(v) = value {
                        self.check_removed_string_types_in_expr(v);
                    }
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        self.check_removed_string_types_in_expr(c);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(PostfixGuard::If(c) | PostfixGuard::Unless(c)) = guard {
                        self.check_removed_string_types_in_expr(c);
                    }
                }
                StmtKind::While { cond, body, .. } => {
                    self.check_removed_string_types_in_expr(cond);
                    self.check_removed_string_types_in_stmts(body);
                }
                StmtKind::For { iter, body, .. } => {
                    self.check_removed_string_types_in_expr(iter);
                    self.check_removed_string_types_in_stmts(body);
                }
                StmtKind::Defer(body) | StmtKind::Proof(body) => {
                    self.check_removed_string_types_in_stmts(body);
                }
            }
        }
    }

    pub(crate) fn check_removed_string_types_in_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } => {
                self.check_removed_string_types_in_expr(callee);
                for ta in type_args {
                    match ta {
                        TypeArg::Type(t) => self.check_removed_string_type_expr(t),
                        TypeArg::ConstExpr(e) => self.check_removed_string_types_in_expr(e),
                    }
                }
                for a in args {
                    self.check_removed_string_types_in_expr(&a.value);
                }
                if let Some(b) = block {
                    self.check_removed_string_types_in_stmts(&b.body);
                }
            }
            ExprKind::FieldAccess { base, .. } | ExprKind::Path { base, .. } => {
                self.check_removed_string_types_in_expr(base);
            }
            ExprKind::Index { base, index } => {
                self.check_removed_string_types_in_expr(base);
                self.check_removed_string_types_in_expr(index);
            }
            ExprKind::Unary { expr: e, .. } | ExprKind::Spread(e) => {
                self.check_removed_string_types_in_expr(e);
            }
            ExprKind::Binary { left, right, .. } => {
                self.check_removed_string_types_in_expr(left);
                self.check_removed_string_types_in_expr(right);
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.check_removed_string_types_in_expr(s);
                }
                if let Some(e) = end {
                    self.check_removed_string_types_in_expr(e);
                }
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) | ExprKind::Yield(es) => {
                for e in es {
                    self.check_removed_string_types_in_expr(e);
                }
            }
            ExprKind::MapLit(pairs) => {
                for (k, v) in pairs {
                    self.check_removed_string_types_in_expr(k);
                    self.check_removed_string_types_in_expr(v);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.check_removed_string_types_in_expr(e);
                    }
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        self.check_removed_string_types_in_expr(e);
                    }
                }
                self.check_removed_string_types_in_stmts(then_branch);
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            self.check_removed_string_types_in_expr(e);
                        }
                    }
                    self.check_removed_string_types_in_stmts(b);
                }
                if let Some(eb) = else_branch {
                    self.check_removed_string_types_in_stmts(eb);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.check_removed_string_types_in_expr(scrutinee);
                for arm in arms {
                    self.check_removed_string_types_in_stmts(&arm.body);
                }
            }
            ExprKind::OrControl { expr: e, fallback } => {
                self.check_removed_string_types_in_expr(e);
                match fallback {
                    OrFallback::Return(Some(fe)) | OrFallback::Expr(fe) => {
                        self.check_removed_string_types_in_expr(fe);
                    }
                    OrFallback::Block(stmts) => self.check_removed_string_types_in_stmts(stmts),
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
                    self.check_removed_string_type_expr(pt);
                }
                if let Some(rt) = ret_ty {
                    self.check_removed_string_type_expr(rt);
                }
                if let Some(stmts) = block_body {
                    self.check_removed_string_types_in_stmts(stmts);
                } else {
                    self.check_removed_string_types_in_expr(body);
                }
            }
            ExprKind::InlineAsm(asm) => {
                for op in &asm.operands {
                    match op {
                        AsmOperand::In { expr, .. } => {
                            self.check_removed_string_types_in_expr(expr);
                        }
                        AsmOperand::Out { ty, .. } => {
                            self.check_removed_string_type_expr(ty);
                        }
                    }
                }
            }
            ExprKind::TrustedBlock { body, .. }
            | ExprKind::SaturatingBlock { body }
            | ExprKind::FastMathBlock { body } => {
                self.check_removed_string_types_in_stmts(body);
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    self.check_removed_string_types_in_stmts(&arm.body);
                }
                self.check_removed_string_types_in_stmts(fallback);
            }
            ExprKind::DispatchGpu { arms, fallback } => {
                for arm in arms {
                    self.check_removed_string_types_in_stmts(&arm.body);
                }
                self.check_removed_string_types_in_stmts(fallback);
            }
            ExprKind::Forall { domain, body, .. } => {
                self.check_removed_string_types_in_expr(domain);
                self.check_removed_string_types_in_expr(body);
            }
            ExprKind::StructUpdate { base, updates } => {
                self.check_removed_string_types_in_expr(base);
                for (_, e) in updates {
                    self.check_removed_string_types_in_expr(e);
                }
            }
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::Nil
            | ExprKind::StringLit(_)
            | ExprKind::Symbol(_)
            | ExprKind::Ident(_)
            | ExprKind::FieldRef(_) => {}
            ExprKind::MethodRef { receiver, .. } => {
                self.check_removed_string_types_in_expr(receiver);
            }
        }
    }

    pub(crate) fn check_removed_string_type_expr(&mut self, ty: &TypeExpr) {
        match &ty.kind {
            TypeKind::Named { path, args } => {
                if path.len() == 1 {
                    match path[0].as_str() {
                        "StringBuf"
                            if !self.structs.contains_key("StringBuf")
                                && !self.enums.contains_key("StringBuf") =>
                        {
                            self.errors.push(
                                Diagnostic::new(
                                    "StringBuf has been removed; use mutable String (`mut s = String.new` or `String.with_capacity(...)`)",
                                    ty.span,
                                )
                                .with_code("T0010")
                                .with_label("`StringBuf` no longer exists")
                                .with_help("replace `StringBuf` with `String`"),
                            );
                        }
                        "Str"
                            if !self.structs.contains_key("Str")
                                && !self.enums.contains_key("Str")
                                && !self.traits.contains_key("Str") =>
                        {
                            self.errors.push(
                                Diagnostic::new(
                                    "use `StrView` instead of `Str` for 2nd-class borrowed string views",
                                    ty.span,
                                )
                                .with_code("T0010")
                                .with_label("`Str` is spelled `StrView`")
                                .with_help("replace `Str` with `StrView` (borrowed view) or `String` (owned)"),
                            );
                        }
                        _ => {}
                    }
                }
                for a in args {
                    match a {
                        TypeArg::Type(t) => self.check_removed_string_type_expr(t),
                        TypeArg::ConstExpr(e) => self.check_removed_string_types_in_expr(e),
                    }
                }
            }
            TypeKind::Optional(inner)
            | TypeKind::Mut(inner)
            | TypeKind::Any(inner)
            | TypeKind::Indirect(inner) => {
                self.check_removed_string_type_expr(inner);
            }
            TypeKind::Tuple(elems) | TypeKind::Sum(elems) => {
                for e in elems {
                    self.check_removed_string_type_expr(e);
                }
            }
            TypeKind::Fn { params, ret } => {
                for p in params {
                    self.check_removed_string_type_expr(p);
                }
                self.check_removed_string_type_expr(ret);
            }
        }
    }

    pub(crate) fn check_struct_view_rules(&mut self, items: &[Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => self.check_struct_view_rules(&m.items),
                ItemKind::Struct(st) if !st.is_view => {
                    let prev_tp = self.push_generic_params(&st.generics);
                    for f in &st.fields {
                        let fty = self.resolve_type(&f.ty);
                        if fty.is_view() {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "persistent struct `{}` cannot store second-class view field `{}` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `{}` as `view struct`",
                                        st.name, f.name, st.name
                                    ),
                                    f.span,
                                )
                                .with_code("M0005")
                                .with_label(format!("second-class view field `{}` in persistent struct", f.name))
                                .with_help(format!(
                                    "store an owned type (`String`, `Array[UInt8]`, `Handle[T]`) or declare `view struct {}`",
                                    st.name
                                )),
                            );
                        } else if fty.contains_view() {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "persistent struct `{}` field `{}` cannot hold a container of second-class views",
                                        st.name, f.name
                                    ),
                                    f.span,
                                )
                                .with_code("M0005")
                                .with_label("container of views cannot escape into persistent struct")
                                .with_help(format!(
                                    "store owned elements (e.g. `Array[String]`) or mark `{}` as `view struct`",
                                    st.name
                                )),
                            );
                        }
                    }
                    self.restore_generic_params(prev_tp);
                }
                _ => {}
            }
        }
    }

    pub(crate) fn check_recursive_value_types(&mut self, items: &[Item]) {
        use std::collections::HashMap;

        fn collect_direct_deps(ty: &Ty, out: &mut Vec<String>) {
            match ty.base_ty() {
                Ty::Struct { name, .. } | Ty::Enum(name) => out.push(name.clone()),
                Ty::Option(inner) | Ty::FixedArray(inner, _) => collect_direct_deps(inner, out),
                Ty::Result(ok, err) => {
                    collect_direct_deps(ok, out);
                    collect_direct_deps(err, out);
                }
                Ty::Tuple(elems) => {
                    for e in elems {
                        collect_direct_deps(e, out);
                    }
                }
                // Indirection breaks infinite-size recursion:
                Ty::Box(_)
                | Ty::Array(_)
                | Ty::Map(_, _)
                | Ty::Pool(_)
                | Ty::Shared(_)
                | Ty::Handle(_)
                | Ty::RawPtr
                | Ty::GpuSlice(_)
                | Ty::Fn { .. } => {}
                _ => {}
            }
        }

        fn collect_decls(
            checker: &mut Checker,
            items: &[Item],
            edges: &mut HashMap<String, Vec<String>>,
            spans: &mut HashMap<String, Span>,
            order: &mut Vec<String>,
        ) {
            for item in items {
                match &item.kind {
                    ItemKind::Module(m) => collect_decls(checker, &m.items, edges, spans, order),
                    ItemKind::Struct(st) => {
                        let prev_tp = checker.push_generic_params(&st.generics);
                        let mut deps = Vec::new();
                        for f in &st.fields {
                            let fty = checker.resolve_type(&f.ty);
                            collect_direct_deps(&fty, &mut deps);
                        }
                        checker.restore_generic_params(prev_tp);
                        if !spans.contains_key(&st.name) {
                            order.push(st.name.clone());
                        }
                        spans.insert(st.name.clone(), item.span);
                        edges.insert(st.name.clone(), deps);
                    }
                    ItemKind::Enum(en) => {
                        let prev_tp = checker.push_generic_params(&en.generics);
                        let mut deps = Vec::new();
                        for v in &en.variants {
                            for ft in &v.fields {
                                let fty = checker.resolve_type(ft);
                                collect_direct_deps(&fty, &mut deps);
                            }
                        }
                        checker.restore_generic_params(prev_tp);
                        if !spans.contains_key(&en.name) {
                            order.push(en.name.clone());
                        }
                        spans.insert(en.name.clone(), item.span);
                        edges.insert(en.name.clone(), deps);
                    }
                    _ => {}
                }
            }
        }

        let mut edges: HashMap<String, Vec<String>> = HashMap::new();
        let mut spans: HashMap<String, Span> = HashMap::new();
        let mut order: Vec<String> = Vec::new();
        collect_decls(self, items, &mut edges, &mut spans, &mut order);

        fn find_cycle(
            start: &str,
            curr: &str,
            edges: &HashMap<String, Vec<String>>,
            visited: &mut HashSet<String>,
            path: &mut Vec<String>,
        ) -> bool {
            let Some(nexts) = edges.get(curr) else {
                return false;
            };
            for next in nexts {
                if next == start {
                    path.push(next.clone());
                    return true;
                }
                if visited.insert(next.clone()) {
                    path.push(next.clone());
                    if find_cycle(start, next, edges, visited, path) {
                        return true;
                    }
                    path.pop();
                }
            }
            false
        }

        for name in order {
            let mut visited = HashSet::new();
            let mut path = vec![name.clone()];
            if find_cycle(&name, &name, &edges, &mut visited, &mut path) {
                let cycle_desc = path.join(" -> ");
                let span = spans[&name];
                self.errors.push(
                    Diagnostic::new(
                        format!(
                            "recursive type `{name}` has infinite size ({cycle_desc})"
                        ),
                        span,
                    )
                    .with_code("T0025")
                    .with_label(format!("recursive without indirection (`{cycle_desc}`)"))
                    .with_help(
                        "add indirection with `indirect` (e.g. `indirect enum ...` or `next: indirect Node?`) or `Box[T]` for owned trees, or use `Pool[T]` + `Handle[T]` for graphs",
                    ),
                );
            }
        }
    }

    // ==================== Trait / Impl / Via / Delegate Rules ====================

    pub(crate) fn check_impl_rules(&mut self, items: &[Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Module(m) => self.check_impl_rules(&m.items),
                ItemKind::Impl(im) => {
                    let target_name = self.type_name(&im.target_ty);

                    // Check `delegate :m1, :m2 to: @field`
                    let mut seen_methods: HashSet<String> = HashSet::new();
                    for m in &im.methods {
                        seen_methods.insert(m.name.clone());
                    }
                    for d in &im.delegates {
                        if let Some(st) = self.structs.get(&target_name) {
                            if !st.field_map.contains_key(&d.target_field) {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "cannot delegate to unknown field `@{}` on struct `{}`",
                                            d.target_field, target_name
                                        ),
                                        d.span,
                                    )
                                    .with_code("T0003")
                                    .with_label(format!("no field `@{}` on `{target_name}`", d.target_field))
                                    .with_help(format!("check the field names declared in `struct {target_name}`")),
                                );
                            }
                        }
                        for mname in &d.methods {
                            if !seen_methods.insert(mname.clone()) {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "delegated method `{mname}` collides with an existing method on `{target_name}`"
                                        ),
                                        d.span,
                                    )
                                    .with_code("T0013")
                                    .with_label(format!("duplicate method `{mname}`"))
                                    .with_help(format!(
                                        "remove `:{mname}` from `delegate` or remove the explicit `def {mname}` in `impl {target_name}`"
                                    )),
                                );
                            }
                        }
                    }

                    // Check `impl Trait for Target`
                    if let Some(trait_ty) = &im.trait_ty {
                        let tr_name = self.type_name(trait_ty);
                        if let Some(via) = &im.via {
                            match via {
                                ImplVia::Field(field_name) => {
                                    if let Some(st) = self.structs.get(&target_name) {
                                        match st.field_map.get(field_name) {
                                            None => {
                                                self.errors.push(
                                                    Diagnostic::new(
                                                        format!(
                                                            "cannot delegate trait `{tr_name}` via unknown field `@{field_name}` on `{target_name}`"
                                                        ),
                                                        item.span,
                                                    )
                                                    .with_code("T0003")
                                                    .with_label(format!("no field `@{field_name}` on `{target_name}`"))
                                                    .with_help(format!("check the fields declared in `struct {target_name}`")),
                                                );
                                            }
                                            Some(Ty::Struct { name: ftype, .. }) => {
                                                let ok = self
                                                    .trait_impls
                                                    .get(ftype)
                                                    .is_some_and(|s| s.contains(&tr_name));
                                                if !ok {
                                                    self.errors.push(
                                                        Diagnostic::new(
                                                            format!(
                                                                "field `@{field_name}: {ftype}` does not implement trait `{tr_name}`"
                                                            ),
                                                            item.span,
                                                        )
                                                        .with_code("T0007")
                                                        .with_label(format!("`{ftype}` does not implement `{tr_name}`"))
                                                        .with_help(format!(
                                                            "add `impl {tr_name} for {ftype}` before delegating via `@{field_name}`"
                                                        )),
                                                    );
                                                }
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                                ImplVia::Variants => {
                                    if let Some(variants) = self.enums.get(&target_name).cloned() {
                                        for v in variants {
                                            let payload_target = self
                                                .enum_variants
                                                .get(&(target_name.clone(), v.clone()))
                                                .and_then(|ftys| {
                                                    if ftys.len() == 1 {
                                                        Self::concrete_type_name(&ftys[0])
                                                    } else {
                                                        None
                                                    }
                                                });
                                            let ok = payload_target
                                                .is_some_and(|pt| {
                                                    self.trait_impls
                                                        .get(pt)
                                                        .is_some_and(|s| s.contains(&tr_name))
                                                })
                                                || self
                                                    .trait_impls
                                                    .get(&v)
                                                    .is_some_and(|s| s.contains(&tr_name));
                                            if !ok {
                                                self.errors.push(
                                                    Diagnostic::new(
                                                        format!(
                                                            "enum variant `{v}` of `{target_name}` does not implement trait `{tr_name}` (required by `via variants`)"
                                                        ),
                                                        item.span,
                                                    )
                                                    .with_code("T0007")
                                                    .with_label(format!("variant `{v}` does not implement `{tr_name}`"))
                                                    .with_help(format!(
                                                        "implement `{tr_name}` for the payload type of `{target_name}::{v}`"
                                                    )),
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                        } else if let Some(tr_info) = self.traits.get(&tr_name).cloned() {
                            let provided: HashSet<_> =
                                im.methods.iter().map(|m| m.name.clone()).collect();
                            for req in &tr_info.required_methods {
                                if !provided.contains(req)
                                    && !self
                                        .methods
                                        .contains_key(&(target_name.clone(), req.clone()))
                                {
                                    self.errors.push(
                                        Diagnostic::new(
                                            format!(
                                                "`impl {tr_name} for {target_name}` is missing required method `{req}`"
                                            ),
                                            item.span,
                                        )
                                        .with_code("T0007")
                                        .with_label(format!("missing `{req}` required by `{tr_name}`"))
                                        .with_help(format!(
                                            "implement `def {req}(...)` inside `impl {tr_name} for {target_name}`"
                                        )),
                                    );
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
}
