use std::collections::{HashMap, HashSet};

use demantoid_ast::*;

use crate::{Checker, FnCtx, Origin, Ty, VarInfo, MAX_TYPECK_DEPTH};

impl Checker {
    pub(crate) fn extract_dotted_ident(expr: &Expr) -> Option<String> {
        match &expr.kind {
            ExprKind::Ident(s) => Some(s.clone()),
            ExprKind::FieldAccess {
                base,
                field,
                safe_nav: false,
            } => Some(format!("{}.{field}", Self::extract_dotted_ident(base)?)),
            _ => None,
        }
    }

    pub(crate) fn is_const_pattern_variant(&self, path: &[String], args: &[Pattern], ty: &Ty) -> bool {
        if path.len() != 1 || !args.is_empty() {
            return false;
        }
        let name = &path[0];
        let is_ty_variant = match ty.base_ty() {
            Ty::Option(_) => name == "None",
            Ty::Result(_, _) => matches!(name.as_str(), "Ok" | "Err"),
            Ty::Enum(ename) => self
                .enums
                .get(ename)
                .is_some_and(|vs| vs.iter().any(|v| v == name)),
            _ => false,
        };
        !is_ty_variant && self.consts.contains_key(name)
    }

    pub(crate) fn collect_pattern_bound_names(&self, pat: &Pattern, out: &mut HashSet<String>) {
        match pat {
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
            Pattern::Ident(n) => {
                if n != "_" && !self.consts.contains_key(n) {
                    out.insert(n.clone());
                }
            }
            Pattern::Tuple(ps) | Pattern::Or(ps) => {
                for p in ps {
                    self.collect_pattern_bound_names(p, out);
                }
            }
            Pattern::Variant { args, .. } => {
                for p in args {
                    self.collect_pattern_bound_names(p, out);
                }
            }
        }
    }

    pub(crate) fn check_pattern(
        &mut self,
        pattern: &Pattern,
        ty: &Ty,
        span: Span,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) {
        if self.depth >= MAX_TYPECK_DEPTH {
            if !self.depth_exceeded {
                self.depth_exceeded = true;
                self.errors.push(
                    Diagnostic::new(
                        format!("maximum nesting depth ({MAX_TYPECK_DEPTH}) exceeded during type checking"),
                        span,
                    )
                    .with_code("T0012")
                    .with_label("pattern nesting is too deep")
                    .with_help("simplify or split deeply nested patterns into helper functions"),
                );
            }
            return;
        }
        self.depth += 1;
        self.check_pattern_inner(pattern, ty, span, env, ctx);
        self.depth -= 1;
    }

    pub(crate) fn check_pattern_inner(
        &mut self,
        pattern: &Pattern,
        ty: &Ty,
        span: Span,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) {
        match pattern {
            Pattern::Wildcard | Pattern::Ident(_) => {}
            Pattern::Literal(e) => {
                let (pt, _) = self.check_expr(e, env, ctx);
                if Self::is_nil_expr(e) {
                    if !matches!(ty.base_ty(), Ty::Option(_)) && !ty.is_unresolved() {
                        let ty_s = ty.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!("cannot match `nil` pattern against non-Option type `{ty_s}`"),
                                e.span,
                            )
                            .with_code("T0006")
                            .with_label(format!("`nil` only matches `Option[T]`, found `{ty_s}`"))
                            .with_help(format!("match against a `{ty_s}` pattern or wrap the value in `Option`")),
                        );
                    }
                } else if !Self::tys_comparable(&pt, ty) {
                    let ty_s = ty.display_name();
                    let pt_s = pt.display_name();
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "pattern type mismatch: scrutinee has type `{ty_s}`, literal pattern has type `{pt_s}`"
                            ),
                            e.span,
                        )
                        .with_code("T0001")
                        .with_label(format!("expected `{ty_s}`, found `{pt_s}`"))
                        .with_help(format!("use a `{ty_s}` literal in this `when` arm")),
                    );
                }
            }
            Pattern::Range { start, end, .. } => {
                let (st, _) = self.check_expr(start, env, ctx);
                let (et, _) = self.check_expr(end, env, ctx);
                if !st.is_numeric() && !matches!(st.base_ty(), Ty::Char | Ty::Unknown | Ty::TypeParam(_)) {
                    let st_s = st.display_name();
                    self.errors.push(
                        Diagnostic::new(
                            format!("range pattern start must be numeric or Char, found `{st_s}`"),
                            start.span,
                        )
                        .with_code("T0006")
                        .with_label(format!("invalid range bound `{st_s}`"))
                        .with_help("use an integer or `Char` literal as the range start (e.g. `0..=9`, `'a'..'z'`)"),
                    );
                } else if !Self::tys_comparable(&st, ty) {
                    let ty_s = ty.display_name();
                    let st_s = st.display_name();
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "range pattern type mismatch: scrutinee has type `{ty_s}`, start has type `{st_s}`"
                            ),
                            start.span,
                        )
                        .with_code("T0001")
                        .with_label(format!("expected `{ty_s}`, found `{st_s}`")),
                    );
                }
                if !et.is_numeric() && !matches!(et.base_ty(), Ty::Char | Ty::Unknown | Ty::TypeParam(_)) {
                    let et_s = et.display_name();
                    self.errors.push(
                        Diagnostic::new(
                            format!("range pattern end must be numeric or Char, found `{et_s}`"),
                            end.span,
                        )
                        .with_code("T0006")
                        .with_label(format!("invalid range bound `{et_s}`"))
                        .with_help("use an integer or `Char` literal as the range end"),
                    );
                } else if !Self::tys_comparable(&et, ty) {
                    let ty_s = ty.display_name();
                    let et_s = et.display_name();
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "range pattern type mismatch: scrutinee has type `{ty_s}`, end has type `{et_s}`"
                            ),
                            end.span,
                        )
                        .with_code("T0001")
                        .with_label(format!("expected `{ty_s}`, found `{et_s}`")),
                    );
                }
            }
            Pattern::Tuple(pats) => {
                for (i, p) in pats.iter().enumerate() {
                    let elem = match ty {
                        Ty::Tuple(ts) => ts.get(i).cloned().unwrap_or(Ty::Unknown),
                        _ => Ty::Unknown,
                    };
                    self.check_pattern(p, &elem, span, env, ctx);
                }
            }
            Pattern::Variant { path, args } => {
                if self.is_const_pattern_variant(path, args, ty) {
                    return;
                }
                let vname = path.last().map(|s| s.as_str()).unwrap_or("");
                match ty.base_ty() {
                    Ty::Option(_) => {
                        if vname == "Some" {
                            if args.len() != 1 {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "pattern `Some` expects 1 argument, found {}",
                                            args.len()
                                        ),
                                        span,
                                    )
                                    .with_code("T0006")
                                    .with_label(format!("expected 1 binding, found {}", args.len()))
                                    .with_help("use `when Some(v)` to bind the inner value"),
                                );
                            }
                        } else if vname == "None" {
                            if !args.is_empty() {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "pattern `None` expects 0 arguments, found {}",
                                            args.len()
                                        ),
                                        span,
                                    )
                                    .with_code("T0006")
                                    .with_label("`None` carries no payload")
                                    .with_help("write `when None` without parentheses"),
                                );
                            }
                        } else {
                            self.errors.push(
                                Diagnostic::new(
                                    format!("unknown variant `{vname}` for `Option`"),
                                    span,
                                )
                                .with_code("T0006")
                                .with_label(format!("`Option` has no variant `{vname}`"))
                                .with_help("`Option` variants are `Some(v)` and `None`"),
                            );
                        }
                    }
                    Ty::Result(_, _) => {
                        if matches!(vname, "Ok" | "Err") {
                            if args.len() != 1 {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "pattern `{vname}` expects 1 argument, found {}",
                                            args.len()
                                        ),
                                        span,
                                    )
                                    .with_code("T0006")
                                    .with_label(format!("expected 1 binding, found {}", args.len()))
                                    .with_help(format!("use `when {vname}(v)` to bind the payload")),
                                );
                            }
                        } else {
                            self.errors.push(
                                Diagnostic::new(
                                    format!("unknown variant `{vname}` for `Result`"),
                                    span,
                                )
                                .with_code("T0006")
                                .with_label(format!("`Result` has no variant `{vname}`"))
                                .with_help("`Result` variants are `Ok(v)` and `Err(e)`"),
                            );
                        }
                    }
                    Ty::Enum(ename) => {
                        if path.len() > 1 {
                            let prefix = &path[path.len() - 2];
                            if prefix != ename {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "enum pattern `{}` does not match scrutinee enum `{ename}`",
                                            path.join("::")
                                        ),
                                        span,
                                    )
                                    .with_code("T0006")
                                    .with_label(format!("expected a variant of `{ename}`"))
                                    .with_help(format!("use `{ename}::...` to match this value")),
                                );
                            }
                        }
                        if let Some(variants) = self.enums.get(ename) {
                            if !variants.iter().any(|v| v == vname) {
                                let mut diag = Diagnostic::new(
                                    format!("unknown variant `{vname}` for enum `{ename}`"),
                                    span,
                                )
                                .with_code("T0006")
                                .with_label(format!("no variant `{vname}` on `{ename}`"));
                                if let Some(cand) = Self::closest_match(vname, variants.iter().map(|s| s.as_str())) {
                                    diag = diag.with_help(format!("did you mean `{ename}::{cand}`?"));
                                } else {
                                    diag = diag.with_help(format!("available variants: {}", variants.join(", ")));
                                }
                                self.errors.push(diag);
                            } else if let Some(ftys) =
                                self.enum_variants.get(&(ename.clone(), vname.to_string()))
                            {
                                if !args.is_empty() && args.len() != ftys.len() {
                                    self.errors.push(
                                        Diagnostic::new(
                                            format!(
                                                "variant `{ename}::{vname}` expects {} field(s), found {}",
                                                ftys.len(),
                                                args.len()
                                            ),
                                            span,
                                        )
                                        .with_code("T0006")
                                        .with_label(format!(
                                            "expected {} field(s), found {}",
                                            ftys.len(),
                                            args.len()
                                        ))
                                        .with_help(format!(
                                            "bind all {} payload field(s) or use `when {ename}::{vname}` without parentheses",
                                            ftys.len()
                                        )),
                                    );
                                }
                            }
                        }
                    }
                    _ => {
                        if !ty.is_unresolved() {
                            let ty_s = ty.display_name();
                            if matches!(vname, "Some" | "None") {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "cannot match `Option` variant `{vname}` against non-Option type `{ty_s}`"
                                        ),
                                        span,
                                    )
                                    .with_code("T0006")
                                    .with_label(format!("expected `Option[...]`, found `{ty_s}`"))
                                    .with_help(format!(
                                        "use `{ty_s}` directly (note: `Array.pop!` returns `T` directly, not `Option[T]`) or wrap the scrutinee in `Option`"
                                    )),
                                );
                            } else if matches!(vname, "Ok" | "Err") {
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "cannot match `Result` variant `{vname}` against non-Result type `{ty_s}`"
                                        ),
                                        span,
                                    )
                                    .with_code("T0006")
                                    .with_label(format!("expected `Result[..., ...]`, found `{ty_s}`"))
                                    .with_help("match `Ok`/`Err` only against a `Result[T, E]` value"),
                                );
                            } else {
                                let pat_s = path.join("::");
                                self.errors.push(
                                    Diagnostic::new(
                                        format!(
                                            "cannot match variant `{pat_s}` against non-enum type `{ty_s}`"
                                        ),
                                        span,
                                    )
                                    .with_code("T0006")
                                    .with_label(format!("expected an enum, found `{ty_s}`"))
                                    .with_help(format!("use a pattern matching `{ty_s}`")),
                                );
                            }
                        }
                    }
                }
                for (i, p) in args.iter().enumerate() {
                    let elem = match ty.base_ty() {
                        Ty::Option(inner) if vname == "Some" && i == 0 => inner.as_ref().clone(),
                        Ty::Result(ok, _) if vname == "Ok" && i == 0 => ok.as_ref().clone(),
                        Ty::Result(_, err) if vname == "Err" && i == 0 => err.as_ref().clone(),
                        Ty::Enum(ename) => {
                            let raw = self
                                .enum_variants
                                .get(&(ename.clone(), vname.to_string()))
                                .and_then(|ftys| ftys.get(i))
                                .cloned()
                                .unwrap_or(Ty::Unknown);
                            match raw {
                                Ty::Box(inner) => *inner,
                                other => other,
                            }
                        }
                        _ => Ty::Unknown,
                    };
                    self.check_pattern(p, &elem, span, env, ctx);
                }
            }
            Pattern::Or(pats) => {
                for p in pats {
                    self.check_pattern(p, ty, span, env, ctx);
                }
                if let Some((first, rest)) = pats.split_first() {
                    let mut expected = HashSet::new();
                    self.collect_pattern_bound_names(first, &mut expected);
                    for other in rest {
                        let mut actual = HashSet::new();
                        self.collect_pattern_bound_names(other, &mut actual);
                        if actual != expected {
                            self.errors.push(
                                Diagnostic::new(
                                    "all alternatives in an `or` pattern must bind the exact same set of variables",
                                    span,
                                )
                                .with_code("T0006")
                                .with_label("mismatched bindings across `|` alternatives")
                                .with_help("bind the same variable names in every `|` branch, or split into separate `when` arms"),
                            );
                            break;
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn bind_pattern(
        &self,
        pattern: &Pattern,
        ty: &Ty,
        origin: Origin,
        env: &mut HashMap<String, VarInfo>,
        allow_const_patterns: bool,
    ) {
        match pattern {
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } => {}
            Pattern::Or(pats) => {
                for p in pats {
                    self.bind_pattern(p, ty, origin, env, allow_const_patterns);
                }
            }
            Pattern::Ident(name) => {
                if allow_const_patterns && self.consts.contains_key(name) {
                    return;
                }
                env.insert(name.clone(), VarInfo::new(ty.clone(), origin));
            }
            Pattern::Tuple(pats) => {
                for (i, p) in pats.iter().enumerate() {
                    let elem = match ty {
                        Ty::Tuple(ts) => ts.get(i).cloned().unwrap_or(Ty::Unknown),
                        _ => Ty::Unknown,
                    };
                    self.bind_pattern(p, &elem, origin, env, allow_const_patterns);
                }
            }
            Pattern::Variant { path, args } => {
                if allow_const_patterns && self.is_const_pattern_variant(path, args, ty) {
                    return;
                }
                let vname = path.last().map(|s| s.as_str()).unwrap_or("");
                match ty {
                    Ty::Option(inner) if vname == "Some" => {
                        if let Some(p0) = args.first() {
                            self.bind_pattern(p0, inner, origin, env, allow_const_patterns);
                        }
                    }
                    Ty::Result(ok, err) => {
                        if vname == "Ok" {
                            if let Some(p0) = args.first() {
                                self.bind_pattern(p0, ok, origin, env, allow_const_patterns);
                            }
                        } else if vname == "Err" {
                            if let Some(p0) = args.first() {
                                self.bind_pattern(p0, err, origin, env, allow_const_patterns);
                            }
                        }
                    }
                    Ty::Enum(ename) => {
                        let ftys = self
                            .enum_variants
                            .get(&(ename.clone(), vname.to_string()))
                            .cloned()
                            .unwrap_or_default();
                        for (i, p) in args.iter().enumerate() {
                            let fty = match ftys.get(i).cloned().unwrap_or(Ty::Unknown) {
                                Ty::Box(inner) => *inner,
                                other => other,
                            };
                            self.bind_pattern(p, &fty, origin, env, allow_const_patterns);
                        }
                    }
                    _ => {
                        for p in args {
                            self.bind_pattern(p, &Ty::Unknown, origin, env, allow_const_patterns);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn is_irrefutable_pattern(&self, pat: &Pattern) -> bool {
        match pat {
            Pattern::Wildcard => true,
            Pattern::Ident(n) => !self.consts.contains_key(n),
            Pattern::Tuple(ps) => ps.iter().all(|p| self.is_irrefutable_pattern(p)),
            Pattern::Or(ps) => ps.iter().any(|p| self.is_irrefutable_pattern(p)),
            Pattern::Literal(_) | Pattern::Range { .. } | Pattern::Variant { .. } => false,
        }
    }

    pub(crate) fn collect_covered_patterns(
        &self,
        pat: &Pattern,
        scrutinee_ty: &Ty,
        has_catchall: &mut bool,
        variants: &mut HashSet<String>,
        bools: &mut HashSet<bool>,
    ) {
        match pat {
            Pattern::Wildcard => *has_catchall = true,
            Pattern::Ident(n) => {
                if !self.consts.contains_key(n) {
                    *has_catchall = true;
                }
            }
            Pattern::Or(ps) => {
                for p in ps {
                    self.collect_covered_patterns(p, scrutinee_ty, has_catchall, variants, bools);
                }
            }
            Pattern::Variant { path, args } => {
                if self.is_const_pattern_variant(path, args, scrutinee_ty) {
                    return;
                }
                if args.iter().all(|p| self.is_irrefutable_pattern(p)) {
                    if let Some(last) = path.last() {
                        variants.insert(last.clone());
                    }
                }
            }
            Pattern::Literal(Expr {
                kind: ExprKind::BoolLit(b),
                ..
            }) => {
                bools.insert(*b);
            }
            Pattern::Literal(Expr {
                kind: ExprKind::Nil,
                ..
            }) => {
                variants.insert("None".to_string());
            }
            _ => {}
        }
    }

    pub(crate) fn check_match_exhaustiveness(&mut self, scrutinee_ty: &Ty, arms: &[MatchArm], span: Span) {
        let mut has_catchall = false;
        let mut covered_variants = HashSet::new();
        let mut covered_bools = HashSet::new();
        for arm in arms {
            self.collect_covered_patterns(
                &arm.pattern,
                scrutinee_ty,
                &mut has_catchall,
                &mut covered_variants,
                &mut covered_bools,
            );
        }
        if has_catchall {
            return;
        }
        match scrutinee_ty.base_ty() {
            Ty::Enum(ename) => {
                if let Some(all_variants) = self.enums.get(ename) {
                    let missing: Vec<&str> = all_variants
                        .iter()
                        .filter(|v| !covered_variants.contains(v.as_str()))
                        .map(|s| s.as_str())
                        .collect();
                    if !missing.is_empty() {
                        let example_arms = missing
                            .iter()
                            .take(3)
                            .map(|v| format!("when {ename}::{v} then ..."))
                            .collect::<Vec<_>>()
                            .join(" / ");
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "non-exhaustive `match` on enum `{ename}`: missing variant(s) {}",
                                    missing.join(", ")
                                ),
                                span,
                            )
                            .with_code("T0006")
                            .with_label(format!("missing: {}", missing.join(", ")))
                            .with_help(format!("add arm(s): `{example_arms}` (or a catch-all `when _ then ...`)")),
                        );
                    }
                }
            }
            Ty::Option(_) => {
                let mut missing = Vec::new();
                if !covered_variants.contains("Some") {
                    missing.push("Some(_)");
                }
                if !covered_variants.contains("None") {
                    missing.push("None");
                }
                if !missing.is_empty() {
                    let arms = missing
                        .iter()
                        .map(|v| format!("when {v} then ..."))
                        .collect::<Vec<_>>()
                        .join(" / ");
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "non-exhaustive `match` on `Option`: missing {}",
                                missing.join(", ")
                            ),
                            span,
                        )
                        .with_code("T0006")
                        .with_label(format!("missing: {}", missing.join(", ")))
                        .with_help(format!("add `{arms}` to cover all `Option` cases")),
                    );
                }
            }
            Ty::Result(_, _) => {
                let mut missing = Vec::new();
                if !covered_variants.contains("Ok") {
                    missing.push("Ok(_)");
                }
                if !covered_variants.contains("Err") {
                    missing.push("Err(_)");
                }
                if !missing.is_empty() {
                    let arms = missing
                        .iter()
                        .map(|v| format!("when {v} then ..."))
                        .collect::<Vec<_>>()
                        .join(" / ");
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "non-exhaustive `match` on `Result`: missing {}",
                                missing.join(", ")
                            ),
                            span,
                        )
                        .with_code("T0006")
                        .with_label(format!("missing: {}", missing.join(", ")))
                        .with_help(format!("add `{arms}` to handle both `Ok` and `Err`")),
                    );
                }
            }
            Ty::Bool => {
                let mut missing = Vec::new();
                if !covered_bools.contains(&true) {
                    missing.push("true");
                }
                if !covered_bools.contains(&false) {
                    missing.push("false");
                }
                if !missing.is_empty() {
                    let arms = missing
                        .iter()
                        .map(|v| format!("when {v} then ..."))
                        .collect::<Vec<_>>()
                        .join(" / ");
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "non-exhaustive `match` on `Bool`: missing {}",
                                missing.join(", ")
                            ),
                            span,
                        )
                        .with_code("T0006")
                        .with_label(format!("missing: {}", missing.join(", ")))
                        .with_help(format!("add `{arms}` (or `when _ then ...`)")),
                    );
                }
            }
            _ => {}
        }
    }
}
