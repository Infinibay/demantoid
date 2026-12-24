use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::Ty;

use crate::config::OptStats;

use super::bindings::remove_pattern_bindings;
use super::const_eval::{common_suffix, extract_int_const, IntSuffix};
use super::resolve_param_ty;

// ==================== Pass A: Intra-Block Single-Assignment Constant Propagation ====================

pub(super) struct AssignScan {
    pub(super) assign_count: HashMap<String, usize>,
    pub(super) disqualified: HashSet<String>,
}

impl AssignScan {
    pub(super) fn scan_stmts(&mut self, stmts: &[Stmt], nested: bool) {
        for s in stmts {
            match &s.kind {
                StmtKind::TypedLet { name, value, .. } => {
                    *self.assign_count.entry(name.clone()).or_insert(0) += 1;
                    if nested {
                        self.disqualified.insert(name.clone());
                    }
                    self.scan_expr(value);
                }
                StmtKind::Assign { target, op, value } => {
                    self.scan_expr(value);
                    match target {
                        AssignTarget::Expr(lhs) => match &lhs.kind {
                            ExprKind::Ident(n) => {
                                *self.assign_count.entry(n.clone()).or_insert(0) += 1;
                                if nested || *op != AssignOp::Assign {
                                    self.disqualified.insert(n.clone());
                                }
                            }
                            _ => {
                                if let Some(root) = expr_root_name(lhs) {
                                    self.disqualified.insert(root.to_string());
                                }
                                self.scan_expr(lhs);
                            }
                        },
                        AssignTarget::Tuple(names) => {
                            for n in names {
                                *self.assign_count.entry(n.clone()).or_insert(0) += 1;
                                self.disqualified.insert(n.clone());
                            }
                        }
                        AssignTarget::Multi(targets) => {
                            for t in targets {
                                if let ExprKind::Ident(n) = &t.kind {
                                    *self.assign_count.entry(n.clone()).or_insert(0) += 1;
                                    self.disqualified.insert(n.clone());
                                } else {
                                    if let Some(root) = expr_root_name(t) {
                                        self.disqualified.insert(root.to_string());
                                    }
                                    self.scan_expr(t);
                                }
                            }
                        }
                        AssignTarget::StructFields(fields) => {
                            for (_, binding) in fields {
                                if binding != "_" {
                                    *self.assign_count.entry(binding.clone()).or_insert(0) += 1;
                                    self.disqualified.insert(binding.clone());
                                }
                            }
                        }
                    }
                }
                StmtKind::Expr(e) => self.scan_expr(e),
                StmtKind::Return { value, guard } => {
                    if let Some(g) = guard {
                        self.scan_guard(g);
                    }
                    if let Some(v) = value {
                        self.scan_expr(v);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(g) = guard {
                        self.scan_guard(g);
                    }
                }
                StmtKind::While { cond, body, .. } => {
                    self.scan_expr(cond);
                    self.scan_stmts(body, true);
                }
                StmtKind::For {
                    pattern,
                    iter,
                    body,
                } => {
                    self.scan_pattern(pattern);
                    self.scan_expr(iter);
                    self.scan_stmts(body, true);
                }
                StmtKind::Defer(body) => self.scan_stmts(body, true),
                StmtKind::Proof(_) => {}
            }
        }
    }

    fn scan_guard(&mut self, g: &PostfixGuard) {
        match g {
            PostfixGuard::If(e) | PostfixGuard::Unless(e) => self.scan_expr(e),
        }
    }

    fn scan_pattern(&mut self, pat: &Pattern) {
        match pat {
            Pattern::Ident(n) => {
                self.disqualified.insert(n.clone());
            }
            Pattern::Tuple(ps) => {
                for p in ps {
                    self.scan_pattern(p);
                }
            }
            Pattern::Variant { args, .. } => {
                for p in args {
                    self.scan_pattern(p);
                }
            }
            Pattern::Wildcard => {}
            Pattern::Literal(e) => self.scan_expr(e),
            Pattern::Range { start, end, .. } => {
                self.scan_expr(start);
                self.scan_expr(end);
            }
            Pattern::Or(ps) => {
                for p in ps {
                    self.scan_pattern(p);
                }
            }
        }
    }

    pub(super) fn scan_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Unary { op, expr } => {
                if matches!(op, UnaryOp::Mut | UnaryOp::Take) {
                    if let Some(root) = expr_root_name(expr) {
                        self.disqualified.insert(root.to_string());
                    }
                }
                self.scan_expr(expr);
            }
            ExprKind::Binary { left, right, .. } => {
                self.scan_expr(left);
                self.scan_expr(right);
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if field.ends_with('!') {
                    if let Some(root) = expr_root_name(base) {
                        self.disqualified.insert(root.to_string());
                    }
                }
                self.scan_expr(base);
            }
            ExprKind::Path { base, .. } => self.scan_expr(base),
            ExprKind::Index { base, index } => {
                self.scan_expr(base);
                self.scan_expr(index);
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                // H8: Taking the address of a variable (`Mem.addr_of(x)`) disqualifies it
                // from single-assign constant propagation so volatile writes aren't dropped!
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if matches!(&base.kind, ExprKind::Ident(b) if b == "Mem")
                        && field == "addr_of"
                    {
                        for a in args {
                            if let Some(root) = expr_root_name(&a.value) {
                                self.disqualified.insert(root.to_string());
                            }
                        }
                    }
                }
                self.scan_expr(callee);
                for a in args {
                    self.scan_expr(&a.value);
                }
                if let Some(blk) = block {
                    for p in &blk.params {
                        self.disqualified.insert(p.clone());
                    }
                    self.scan_stmts(&blk.body, true);
                }
            }
            ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
                for e in es {
                    self.scan_expr(e);
                }
            }
            ExprKind::InterpolatedString(parts) => {
                for p in parts {
                    if let StringPart::Expr(e) = p {
                        self.scan_expr(e);
                    }
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.scan_expr(s);
                }
                if let Some(e) = end {
                    self.scan_expr(e);
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                match cond.as_ref() {
                    IfCond::Expr(e) => self.scan_expr(e),
                    IfCond::Binding { pattern, value } => {
                        self.scan_pattern(pattern);
                        self.scan_expr(value);
                    }
                }
                self.scan_stmts(then_branch, true);
                for (c, b) in elsifs {
                    match c {
                        IfCond::Expr(e) => self.scan_expr(e),
                        IfCond::Binding { pattern, value } => {
                            self.scan_pattern(pattern);
                            self.scan_expr(value);
                        }
                    }
                    self.scan_stmts(b, true);
                }
                if let Some(eb) = else_branch {
                    self.scan_stmts(eb, true);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.scan_expr(scrutinee);
                for arm in arms {
                    self.scan_pattern(&arm.pattern);
                    self.scan_stmts(&arm.body, true);
                }
            }
            ExprKind::OrControl { expr, fallback } => {
                self.scan_expr(expr);
                match fallback {
                    OrFallback::Return(Some(e)) | OrFallback::Expr(e) => self.scan_expr(e),
                    OrFallback::Block(stmts) => self.scan_stmts(stmts, true),
                    OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
                }
            }
            ExprKind::Lambda {
                params,
                body,
                block_body,
                ..
            } => {
                for p in params {
                    self.disqualified.insert(p.clone());
                }
                self.scan_expr(body);
                if let Some(stmts) = block_body {
                    self.scan_stmts(stmts, true);
                }
            }
            ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
                self.scan_stmts(body, true)
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    self.scan_stmts(&arm.body, true);
                }
                self.scan_stmts(fallback, true);
            }
            ExprKind::Forall { var, domain, body } => {
                self.disqualified.insert(var.clone());
                self.scan_expr(domain);
                self.scan_expr(body);
            }
            ExprKind::StructUpdate { base, updates } => {
                self.scan_expr(base);
                for (_, v) in updates {
                    self.scan_expr(v);
                }
            }
            ExprKind::MapLit(entries) => {
                for (k, v) in entries {
                    self.scan_expr(k);
                    self.scan_expr(v);
                }
            }
            ExprKind::Yield(args) => {
                for a in args {
                    self.scan_expr(a);
                }
            }
            ExprKind::Spread(inner) => self.scan_expr(inner),
            _ => {}
        }
    }
}

fn expr_root_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Ident(n) => Some(n.as_str()),
        ExprKind::Unary {
            op: UnaryOp::Mut | UnaryOp::Take,
            expr,
        } => expr_root_name(expr),
        ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } => expr_root_name(base),
        _ => None,
    }
}

fn is_propagatable_const(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::BoolLit(_)) || extract_int_const(expr).is_some()
}

fn typed_let_matches_const(ty: &TypeExpr, expr: &Expr, aliases: &HashMap<String, Ty>) -> bool {
    let rty = resolve_param_ty(ty, aliases);
    match &expr.kind {
        ExprKind::BoolLit(_) => matches!(rty.base_ty(), Ty::Bool),
        _ => {
            if let (Some(ic), Some(expected_suf)) =
                (extract_int_const(expr), IntSuffix::from_ty(&rty))
            {
                common_suffix(ic.suffix(), expected_suf).is_some()
            } else {
                false
            }
        }
    }
}

pub(super) fn propagate_single_assign_consts(
    stmts: &mut [Stmt],
    params: &[Param],
    old_vars: &HashSet<String>,
    aliases: &HashMap<String, Ty>,
    stats: &mut OptStats,
) {
    let mut scan = AssignScan {
        assign_count: HashMap::new(),
        disqualified: old_vars.clone(),
    };
    for p in params {
        if let Param::Regular { name, .. } = p {
            scan.disqualified.insert(name.clone());
        }
    }
    scan.scan_stmts(stmts, false);

    let mut env: HashMap<String, Expr> = HashMap::new();
    for stmt in stmts.iter_mut() {
        // First propagate known constants into expressions inside this statement.
        if !env.is_empty() {
            subst_consts_in_stmt(stmt, &env, stats);
        }

        // Then record a new single-assignment constant binding if eligible.
        match &stmt.kind {
            StmtKind::TypedLet { name, ty, value } => {
                if scan.assign_count.get(name) == Some(&1)
                    && !scan.disqualified.contains(name)
                    && is_propagatable_const(value)
                    && typed_let_matches_const(ty, value, aliases)
                {
                    env.insert(name.clone(), value.clone());
                }
            }
            StmtKind::Assign {
                target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(name), .. }),
                op: AssignOp::Assign,
                value,
            } if scan.assign_count.get(name) == Some(&1)
                && !scan.disqualified.contains(name)
                && is_propagatable_const(value) =>
            {
                env.insert(name.clone(), value.clone());
            }
            _ => {}
        }
    }
}

pub(super) fn subst_consts_in_stmt(stmt: &mut Stmt, env: &HashMap<String, Expr>, stats: &mut OptStats) {
    match &mut stmt.kind {
        StmtKind::Expr(e) => subst_consts_in_expr(e, env, stats),
        StmtKind::TypedLet { value, .. } => subst_consts_in_expr(value, env, stats),
        StmtKind::Assign { target, value, .. } => {
            subst_consts_in_expr(value, env, stats);
            match target {
                AssignTarget::Expr(lhs) => {
                    if let ExprKind::Index { index, .. } = &mut lhs.kind {
                        subst_consts_in_expr(index, env, stats);
                    }
                }
                AssignTarget::Multi(targets) => {
                    for t in targets {
                        if let ExprKind::Index { index, .. } = &mut t.kind {
                            subst_consts_in_expr(index, env, stats);
                        }
                    }
                }
                AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
            }
        }
        StmtKind::Return { value, guard } => {
            if let Some(v) = value {
                subst_consts_in_expr(v, env, stats);
            }
            if let Some(g) = guard {
                match g {
                    PostfixGuard::If(e) | PostfixGuard::Unless(e) => {
                        subst_consts_in_expr(e, env, stats)
                    }
                }
            }
        }
        StmtKind::Break { guard } | StmtKind::Next { guard } => {
            if let Some(g) = guard {
                match g {
                    PostfixGuard::If(e) | PostfixGuard::Unless(e) => {
                        subst_consts_in_expr(e, env, stats)
                    }
                }
            }
        }
        StmtKind::While { cond, body, .. } => {
            subst_consts_in_expr(cond, env, stats);
            for s in body {
                subst_consts_in_stmt(s, env, stats);
            }
        }
        StmtKind::For {
            pattern,
            iter,
            body,
        } => {
            subst_consts_in_expr(iter, env, stats);
            let mut inner_env = env.clone();
            remove_pattern_bindings(pattern, &mut inner_env);
            if !inner_env.is_empty() {
                for s in body {
                    subst_consts_in_stmt(s, &inner_env, stats);
                }
            }
        }
        StmtKind::Defer(body) => {
            for s in body {
                subst_consts_in_stmt(s, env, stats);
            }
        }
        StmtKind::Proof(_) => {}
    }
}

pub(super) fn subst_consts_in_expr(expr: &mut Expr, env: &HashMap<String, Expr>, stats: &mut OptStats) {
    match &mut expr.kind {
        ExprKind::Ident(n) => {
            if let Some(val) = env.get(n) {
                let sp = expr.span;
                *expr = val.clone();
                expr.span = sp;
                stats.consts_propagated += 1;
            }
        }
        ExprKind::Unary { op, expr: inner } => {
            if !matches!(op, UnaryOp::Mut | UnaryOp::Take) {
                subst_consts_in_expr(inner, env, stats);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            subst_consts_in_expr(left, env, stats);
            subst_consts_in_expr(right, env, stats);
        }
        ExprKind::Index { base, index } => {
            subst_consts_in_expr(base, env, stats);
            subst_consts_in_expr(index, env, stats);
        }
        ExprKind::FieldAccess { base, .. } => {
            subst_consts_in_expr(base, env, stats);
        }
        ExprKind::Call {
            callee,
            args,
            block,
            ..
        } => {
            if !matches!(callee.kind, ExprKind::Ident(_)) {
                subst_consts_in_expr(callee, env, stats);
            }
            for a in args {
                subst_consts_in_expr(&mut a.value, env, stats);
            }
            if let Some(blk) = block {
                let mut inner_env = env.clone();
                for p in &blk.params {
                    inner_env.remove(p);
                }
                for s in &mut blk.body {
                    subst_consts_in_stmt(s, &inner_env, stats);
                }
            }
        }
        ExprKind::ArrayLit(es) | ExprKind::Tuple(es) => {
            for e in es {
                subst_consts_in_expr(e, env, stats);
            }
        }
        ExprKind::InterpolatedString(parts) => {
            for p in parts {
                if let StringPart::Expr(e) = p {
                    subst_consts_in_expr(e, env, stats);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                subst_consts_in_expr(s, env, stats);
            }
            if let Some(e) = end {
                subst_consts_in_expr(e, env, stats);
            }
        }
        ExprKind::If {
            cond,
            then_branch,
            elsifs,
            else_branch,
        } => {
            let mut then_env = env.clone();
            match cond.as_mut() {
                IfCond::Expr(e) => {
                    subst_consts_in_expr(e, env, stats);
                }
                IfCond::Binding { pattern, value } => {
                    subst_consts_in_expr(value, env, stats);
                    remove_pattern_bindings(pattern, &mut then_env);
                }
            }
            for s in then_branch {
                subst_consts_in_stmt(s, &then_env, stats);
            }
            for (c, b) in elsifs {
                let mut e_env = env.clone();
                match c {
                    IfCond::Expr(e) => {
                        subst_consts_in_expr(e, env, stats);
                    }
                    IfCond::Binding { pattern, value } => {
                        subst_consts_in_expr(value, env, stats);
                        remove_pattern_bindings(pattern, &mut e_env);
                    }
                }
                for s in b {
                    subst_consts_in_stmt(s, &e_env, stats);
                }
            }
            if let Some(eb) = else_branch {
                for s in eb {
                    subst_consts_in_stmt(s, env, stats);
                }
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            subst_consts_in_expr(scrutinee, env, stats);
            for arm in arms {
                subst_consts_in_pattern(&mut arm.pattern, env, stats);
                let mut inner_env = env.clone();
                remove_pattern_bindings(&arm.pattern, &mut inner_env);
                for s in &mut arm.body {
                    subst_consts_in_stmt(s, &inner_env, stats);
                }
            }
        }
        ExprKind::OrControl { expr: inner, fallback } => {
            subst_consts_in_expr(inner, env, stats);
            match fallback {
                OrFallback::Return(Some(e)) | OrFallback::Expr(e) => {
                    subst_consts_in_expr(e, env, stats);
                }
                OrFallback::Block(stmts) => {
                    for s in stmts {
                        subst_consts_in_stmt(s, env, stats);
                    }
                }
                OrFallback::Return(None) | OrFallback::Next | OrFallback::Break => {}
            }
        }
        ExprKind::Lambda {
            params,
            body,
            block_body,
            ..
        } => {
            let mut inner_env = env.clone();
            for p in params {
                inner_env.remove(p);
            }
            subst_consts_in_expr(body, &inner_env, stats);
            if let Some(stmts) = block_body {
                for s in stmts {
                    subst_consts_in_stmt(s, &inner_env, stats);
                }
            }
        }
        ExprKind::TrustedBlock { body, .. } | ExprKind::SaturatingBlock { body } => {
            for s in body {
                subst_consts_in_stmt(s, env, stats);
            }
        }
        ExprKind::DispatchCpu { arms, fallback } => {
            for arm in arms {
                for s in &mut arm.body {
                    subst_consts_in_stmt(s, env, stats);
                }
            }
            for s in fallback {
                subst_consts_in_stmt(s, env, stats);
            }
        }
        ExprKind::Forall { var, domain, body } => {
            subst_consts_in_expr(domain, env, stats);
            let mut inner_env = env.clone();
            inner_env.remove(var);
            subst_consts_in_expr(body, &inner_env, stats);
        }
        ExprKind::StructUpdate { base, updates } => {
            subst_consts_in_expr(base, env, stats);
            for (_, v) in updates {
                subst_consts_in_expr(v, env, stats);
            }
        }
        ExprKind::MapLit(entries) => {
            for (k, v) in entries {
                subst_consts_in_expr(k, env, stats);
                subst_consts_in_expr(v, env, stats);
            }
        }
        ExprKind::Yield(args) => {
            for a in args {
                subst_consts_in_expr(a, env, stats);
            }
        }
        ExprKind::Spread(inner) => {
            subst_consts_in_expr(inner, env, stats);
        }
        _ => {}
    }
}

pub(super) fn subst_consts_in_pattern(pat: &mut Pattern, env: &HashMap<String, Expr>, stats: &mut OptStats) {
    match pat {
        Pattern::Literal(e) => subst_consts_in_expr(e, env, stats),
        Pattern::Range { start, end, .. } => {
            subst_consts_in_expr(start, env, stats);
            subst_consts_in_expr(end, env, stats);
        }
        Pattern::Or(ps) | Pattern::Tuple(ps) => {
            for p in ps {
                subst_consts_in_pattern(p, env, stats);
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                subst_consts_in_pattern(a, env, stats);
            }
        }
        Pattern::Wildcard | Pattern::Ident(_) => {}
    }
}
